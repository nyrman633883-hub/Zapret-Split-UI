use crate::config::{
    AppConfig, AppRuleAction, GameFilterMode, GameFilterSettings, SiteRuleAction, YoutubeWsMode,
};
use crate::strategy::{split_cmd_tokens, StrategyInfo};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct FakeBlobInfo {
    pub name: String,
    pub file_name: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeStatus {
    pub winws_running: bool,
    pub winws_pid: Option<u32>,
    pub service_state: String,
    pub service_strategy: String,
    pub windivert_state: String,
}

#[derive(Debug, Clone)]
pub struct CompiledLaunch {
    pub args: Vec<String>,
    pub preview: String,
}

pub struct ZapretEngine {
    pub root: PathBuf,
    child: Option<Child>,
    pub logs: Arc<Mutex<Vec<String>>>,
}

impl ZapretEngine {
    pub fn new(root: PathBuf, logs: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            root,
            child: None,
            logs,
        }
    }

    pub fn push_log(&self, line: String) {
        if let Ok(mut guard) = self.logs.lock() {
            let ts = chrono::Local::now().format("%H:%M:%S");
            guard.push(format!("[{ts}] {line}"));
            if guard.len() > 1500 {
                let drain = guard.len() - 1200;
                guard.drain(0..drain);
            }
        }
    }

    pub fn compile_launch(
        &self,
        cfg: &AppConfig,
        strategies: &[StrategyInfo],
        game_filter: &GameFilterSettings,
        youtube_ws: YoutubeWsMode,
    ) -> Result<CompiledLaunch, String> {
        let base = strategies
            .iter()
            .find(|s| s.file_name.eq_ignore_ascii_case(&cfg.active_strategy))
            .or_else(|| strategies.first())
            .ok_or_else(|| "No strategy .bat files found in Zapret directory".to_string())?;

        let split_dir = self.root.join("lists").join("split");
        fs::create_dir_all(&split_dir).map_err(|e| e.to_string())?;

        let mut extra_tcp_ports: Vec<String> = Vec::new();
        let mut extra_udp_ports: Vec<String> = Vec::new();

        let mut site_exclude_domains: BTreeSet<String> = BTreeSet::new();
        let mut site_exclude_ips: BTreeSet<String> = BTreeSet::new();
        let mut site_custom_domains: BTreeSet<String> = BTreeSet::new();
        let mut site_custom_ips: BTreeSet<String> = BTreeSet::new();

        if cfg.site_split_enabled {
            for rule in &cfg.site_rules {
                if !rule.enabled {
                    continue;
                }
                if !rule.tcp_ports.trim().is_empty() {
                    extra_tcp_ports.push(rule.tcp_ports.trim().to_string());
                }
                if !rule.udp_ports.trim().is_empty() {
                    extra_udp_ports.push(rule.udp_ports.trim().to_string());
                }
                let doms = parse_entries(&rule.domains);
                let ips = parse_entries(&rule.ips);
                match rule.action {
                    SiteRuleAction::Exclude => {
                        site_exclude_domains.extend(doms);
                        site_exclude_ips.extend(ips);
                    }
                    SiteRuleAction::CustomStrategy | SiteRuleAction::AutoHostlist => {
                        site_custom_domains.extend(doms);
                        site_custom_ips.extend(ips);
                    }
                }
            }
        }

        if cfg.app_split_enabled {
            for rule in &cfg.app_rules {
                if !rule.enabled || !rule.force_all_traffic || rule.action == AppRuleAction::Exclude {
                    continue;
                }
                if !rule.custom_tcp_ports.trim().is_empty() {
                    extra_tcp_ports.push(rule.custom_tcp_ports.trim().to_string());
                }
                if !rule.custom_udp_ports.trim().is_empty() {
                    extra_udp_ports.push(rule.custom_udp_ports.trim().to_string());
                }
            }
        }

        self.write_custom_app_lua(cfg, strategies)?;

        let site_ex_dom_file = split_dir.join("site-exclude-domains.txt");
        let site_ex_ip_file = split_dir.join("site-exclude-ips.txt");
        let mut all_ex_domains = site_exclude_domains.clone();
        all_ex_domains.extend(site_custom_domains.iter().cloned());
        if all_ex_domains.is_empty() {
            all_ex_domains.insert("split-placeholder.invalid".to_string());
        }
        fs::write(
            &site_ex_dom_file,
            all_ex_domains.into_iter().collect::<Vec<_>>().join("\n") + "\n",
        )
        .map_err(|e| e.to_string())?;

        let mut all_ex_ips = site_exclude_ips.clone();
        all_ex_ips.extend(site_custom_ips.iter().cloned());
        if all_ex_ips.is_empty() {
            all_ex_ips.insert("203.0.113.114/32".to_string());
        }
        fs::write(
            &site_ex_ip_file,
            all_ex_ips.into_iter().collect::<Vec<_>>().join("\n") + "\n",
        )
        .map_err(|e| e.to_string())?;

        let (gf_tcp, gf_udp, gf_any) = match game_filter.mode {
            GameFilterMode::Disabled => ("12".to_string(), "12".to_string(), "12".to_string()),
            GameFilterMode::All => (
                game_filter.tcp_range.clone(),
                game_filter.udp_range.clone(),
                game_filter.tcp_range.clone(),
            ),
            GameFilterMode::Tcp => (
                game_filter.tcp_range.clone(),
                "12".to_string(),
                game_filter.tcp_range.clone(),
            ),
            GameFilterMode::Udp => (
                "12".to_string(),
                game_filter.udp_range.clone(),
                game_filter.udp_range.clone(),
            ),
        };

        let (yt_opts, yt_profile) = youtube_ws_fragments(youtube_ws);

        let mut args: Vec<String> = vec!["--chdir".to_string()];

        for raw in &base.global_args {
            if raw == "%YoutubeWSOptions%" {
                for t in split_cmd_tokens(&yt_opts) {
                    args.push(strip_outer_quotes(&t));
                }
                continue;
            }
            let mut expanded = expand_vars(raw, &gf_any, &gf_tcp, &gf_udp);
            if expanded.starts_with("--wf-tcp-out=") && !extra_tcp_ports.is_empty() {
                expanded.push(',');
                expanded.push_str(&extra_tcp_ports.join(","));
            }
            if expanded.starts_with("--wf-udp-out=") && !extra_udp_ports.is_empty() {
                expanded.push(',');
                expanded.push_str(&extra_udp_ports.join(","));
            }
            args.push(strip_outer_quotes(&expanded));
        }

        if cfg.app_split_enabled {
            args.push("--lua-init=@..\\lua\\zapret-app-split-rules.lua".to_string());
            args.push("--lua-init=@..\\lua\\zapret-app-split.lua".to_string());
        }

        let mut site_profiles_emitted = false;
        let has_active_app_rules = cfg.app_split_enabled
            && (cfg.app_routing_mode == crate::config::AppRoutingMode::Whitelist
                || cfg.app_rules.iter().any(|r| r.enabled));

        for (idx, profile) in base.profiles.iter().enumerate() {
            if idx > 0 {
                args.push("--new".to_string());
            }

            if profile.is_template {
                for raw in &profile.raw_args {
                    let expanded = expand_vars(raw, &gf_any, &gf_tcp, &gf_udp);
                    args.push(strip_outer_quotes(&expanded));
                }
                if profile.name == "template:i" && cfg.site_split_enabled {
                    args.push("--ipset-exclude=..\\lists\\split\\site-exclude-ips.txt".to_string());
                }
                if profile.name == "template:h" && cfg.site_split_enabled {
                    args.push(
                        "--hostlist-exclude=..\\lists\\split\\site-exclude-domains.txt".to_string(),
                    );
                }
                continue;
            }

            if !site_profiles_emitted && cfg.site_split_enabled {
                let mut emitted_any = false;
                for rule in &cfg.site_rules {
                    if !rule.enabled || rule.action == SiteRuleAction::Exclude {
                        continue;
                    }
                    let doms = parse_entries(&rule.domains);
                    let ips = parse_entries(&rule.ips);
                    if doms.is_empty() && ips.is_empty() {
                        continue;
                    }

                    let rule_slug = sanitize_slug(&rule.id);
                    let dom_path = split_dir.join(format!("site-{rule_slug}-domains.txt"));
                    let ip_path = split_dir.join(format!("site-{rule_slug}-ips.txt"));
                    if !doms.is_empty() {
                        fs::write(&dom_path, doms.join("\n") + "\n").map_err(|e| e.to_string())?;
                    }
                    if !ips.is_empty() {
                        fs::write(&ip_path, ips.join("\n") + "\n").map_err(|e| e.to_string())?;
                    }

                    let target_strat = strategies
                        .iter()
                        .find(|s| s.file_name.eq_ignore_ascii_case(&rule.strategy_name))
                        .unwrap_or(base);

                    let tcp_ports = if rule.tcp_ports.trim().is_empty() {
                        "80,443".to_string()
                    } else {
                        rule.tcp_ports.trim().to_string()
                    };

                    if emitted_any {
                        args.push("--new".to_string());
                    }
                    emitted_any = true;

                    args.push(format!("--name=SiteTCP:{}", rule.name));
                    args.push(format!("--filter-tcp={tcp_ports}"));
                    if !rule.l7_filter.trim().is_empty() {
                        args.push(format!("--filter-l7={}", rule.l7_filter.trim()));
                    }
                    if !doms.is_empty() {
                        if rule.action == SiteRuleAction::AutoHostlist {
                            args.push(format!(
                                "--hostlist-auto=..\\lists\\split\\site-{rule_slug}-domains.txt"
                            ));
                        } else {
                            args.push(format!(
                                "--hostlist=..\\lists\\split\\site-{rule_slug}-domains.txt"
                            ));
                        }
                    }
                    if !ips.is_empty() {
                        args.push(format!("--ipset=..\\lists\\split\\site-{rule_slug}-ips.txt"));
                    }
                    args.push("--payload=tls_client_hello,http_req".to_string());
                    if has_active_app_rules {
                        args.push("--lua-desync=app_split_guard".to_string());
                    }
                    let tcp_steps = if !rule.custom_desync_tcp.trim().is_empty() {
                        rule.custom_desync_tcp
                            .lines()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                    } else {
                        target_strat.tcp_desync_recipe.clone()
                    };
                    for step in tcp_steps {
                        args.push(format!("--lua-desync={step}"));
                    }

                    if !rule.udp_ports.trim().is_empty() {
                        args.push("--new".to_string());
                        args.push(format!("--name=SiteUDP:{}", rule.name));
                        args.push(format!("--filter-udp={}", rule.udp_ports.trim()));
                        if !doms.is_empty() {
                            args.push(format!(
                                "--hostlist=..\\lists\\split\\site-{rule_slug}-domains.txt"
                            ));
                        }
                        if !ips.is_empty() {
                            args.push(format!("--ipset=..\\lists\\split\\site-{rule_slug}-ips.txt"));
                        }
                        args.push("--payload=quic_initial".to_string());
                        if has_active_app_rules {
                            args.push("--lua-desync=app_split_guard".to_string());
                        }
                        let udp_steps = if !rule.custom_desync_udp.trim().is_empty() {
                            rule.custom_desync_udp
                                .lines()
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                        } else {
                            target_strat.udp_desync_recipe.clone()
                        };
                        for step in udp_steps {
                            args.push(format!("--lua-desync={step}"));
                        }
                    }
                }
                if emitted_any {
                    args.push("--new".to_string());
                }
                site_profiles_emitted = true;
            }

            let mut guard_injected = false;
            for raw in &profile.raw_args {
                if raw == "%YoutubeWSProfile%" {
                    if !yt_profile.is_empty() {
                        let mut yt_guard_done = false;
                        for t in split_cmd_tokens(&yt_profile) {
                            let clean = strip_outer_quotes(&t);
                            if has_active_app_rules
                                && !yt_guard_done
                                && clean.starts_with("--lua-desync=")
                            {
                                args.push("--lua-desync=app_split_guard".to_string());
                                yt_guard_done = true;
                            }
                            args.push(clean);
                        }
                    }
                    continue;
                }
                let expanded = expand_vars(raw, &gf_any, &gf_tcp, &gf_udp);
                let clean = strip_outer_quotes(&expanded);
                if has_active_app_rules
                    && !guard_injected
                    && (clean.starts_with("--payload=") || clean.starts_with("--lua-desync="))
                {
                    args.push("--payload=all".to_string());
                    args.push("--lua-desync=app_split_guard".to_string());
                    guard_injected = true;
                }
                args.push(clean);
            }
        }

        if cfg.app_split_enabled {
            for rule in &cfg.app_rules {
                if !rule.enabled || !rule.force_all_traffic || rule.action == AppRuleAction::Exclude {
                    continue;
                }
                let tag = match rule.action {
                    AppRuleAction::CustomStrategy => format!("custom:{}", sanitize_slug(&rule.id)),
                    AppRuleAction::UseActiveStrategy => format!("force:{}", sanitize_slug(&rule.id)),
                    AppRuleAction::Exclude => continue,
                };
                let target_strat = match rule.action {
                    AppRuleAction::CustomStrategy => strategies
                        .iter()
                        .find(|s| s.file_name.eq_ignore_ascii_case(&rule.strategy_name))
                        .unwrap_or(base),
                    _ => base,
                };

                let tcp_ports = if rule.custom_tcp_ports.trim().is_empty() {
                    "80,443".to_string()
                } else {
                    rule.custom_tcp_ports.trim().to_string()
                };
                args.push("--new".to_string());
                args.push(format!("--name=AppForceTCP:{}", rule.exe_name));
                args.push(format!("--filter-tcp={tcp_ports}"));
                args.push("--payload=tls_client_hello,http_req".to_string());
                args.push(format!("--lua-desync=app_only_guard:tag={tag}"));
                for step in &target_strat.tcp_desync_recipe {
                    args.push(format!("--lua-desync={step}"));
                }

                let udp_ports = if rule.custom_udp_ports.trim().is_empty() {
                    "443".to_string()
                } else {
                    rule.custom_udp_ports.trim().to_string()
                };
                args.push("--new".to_string());
                args.push(format!("--name=AppForceUDP:{}", rule.exe_name));
                args.push(format!("--filter-udp={udp_ports}"));
                args.push("--payload=quic_initial".to_string());
                args.push(format!("--lua-desync=app_only_guard:tag={tag}"));
                for step in &target_strat.udp_desync_recipe {
                    args.push(format!("--lua-desync={step}"));
                }
            }
        }

        let preview = format!(
            "\"bin\\winws2.exe\" {}",
            args.iter()
                .map(|a| {
                    if a.contains(' ') {
                        format!("\"{a}\"")
                    } else {
                        a.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        );

        Ok(CompiledLaunch { args, preview })
    }

    fn write_custom_app_lua(
        &self,
        cfg: &AppConfig,
        strategies: &[StrategyInfo],
    ) -> Result<(), String> {
        let mut out = String::from("ZGUI_APP_STRATEGIES = {\n");
        let fallback = strategies.first();

        for rule in &cfg.app_rules {
            if !rule.enabled || rule.action != AppRuleAction::CustomStrategy {
                continue;
            }
            let Some(strat) = strategies
                .iter()
                .find(|s| s.file_name.eq_ignore_ascii_case(&rule.strategy_name))
                .or(fallback)
            else {
                continue;
            };
            let slug = sanitize_slug(&rule.id);
            out.push_str(&format!("    [\"custom:{slug}:tcp\"] = {{\n"));
            for step in &strat.tcp_desync_recipe {
                out.push_str(&lua_step_literal(step, "tls_client_hello,http_req"));
            }
            out.push_str("    },\n");
            out.push_str(&format!("    [\"custom:{slug}:udp\"] = {{\n"));
            for step in &strat.udp_desync_recipe {
                out.push_str(&lua_step_literal(step, "quic_initial"));
            }
            out.push_str("    },\n");
        }
        out.push_str("}\n");
        fs::write(self.root.join("lua").join("zapret-app-split-rules.lua"), out)
            .map_err(|e| e.to_string())
    }

    pub fn start_standalone(
        &mut self,
        cfg: &AppConfig,
        strategies: &[StrategyInfo],
        game_filter: &GameFilterSettings,
        youtube_ws: YoutubeWsMode,
    ) -> Result<(), String> {
        self.stop_standalone();
        let _ = enable_tcp_timestamps();
        let compiled = self.compile_launch(cfg, strategies, game_filter, youtube_ws)?;
        let bin_dir = self.root.join("bin");
        let exe = bin_dir.join("winws2.exe");
        if !exe.exists() {
            return Err("bin/winws2.exe not found".to_string());
        }

        self.push_log(format!("Starting winws2.exe ({})", cfg.active_strategy));

        let mut cmd = Command::new(&exe);
        cmd.current_dir(&bin_dir)
            .args(&compiled.args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to start winws2.exe (Admin rights required): {e}"))?;

        if let Some(stdout) = child.stdout.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut g) = logs.lock() {
                        let ts = chrono::Local::now().format("%H:%M:%S");
                        g.push(format!("[{ts}] [winws2] {line}"));
                    }
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = self.logs.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut g) = logs.lock() {
                        let ts = chrono::Local::now().format("%H:%M:%S");
                        g.push(format!("[{ts}] [winws2:err] {line}"));
                    }
                }
            });
        }

        self.child = Some(child);
        Ok(())
    }

    pub fn stop_standalone(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = run_hidden("taskkill", &["/IM", "winws2.exe", "/F"]);
        self.push_log("Stopped standalone winws2.exe".to_string());
    }

    pub fn install_service(
        &mut self,
        cfg: &AppConfig,
        strategies: &[StrategyInfo],
        game_filter: &GameFilterSettings,
        youtube_ws: YoutubeWsMode,
    ) -> Result<String, String> {
        self.stop_standalone();
        let _ = enable_tcp_timestamps();
        let compiled = self.compile_launch(cfg, strategies, game_filter, youtube_ws)?;
        let exe = self.root.join("bin").join("winws2.exe");
        let mut bin_path = format!("\"{}\"", exe.display());
        for a in &compiled.args {
            if a.contains(' ') {
                if let Some((k, v)) = a.split_once('=') {
                    bin_path.push_str(&format!(" {k}=\"{v}\""));
                } else {
                    bin_path.push_str(&format!(" \"{a}\""));
                }
            } else {
                bin_path.push(' ');
                bin_path.push_str(a);
            }
        }

        let _ = run_hidden("net", &["stop", "zapret"]);
        let _ = run_hidden("sc", &["delete", "zapret"]);

        let create_out = run_hidden(
            "sc",
            &[
                "create",
                "zapret",
                "binPath=",
                &bin_path,
                "DisplayName=",
                "zapret",
                "start=",
                "auto",
            ],
        )?;
        let _ = run_hidden(
            "sc",
            &["description", "zapret", "Zapret DPI bypass software (Rust Split GUI)"],
        );
        let start_out = run_hidden("sc", &["start", "zapret"])?;

        let label = cfg.active_strategy.trim_end_matches(".bat");
        let _ = run_hidden(
            "reg",
            &[
                "add",
                "HKLM\\System\\CurrentControlSet\\Services\\zapret",
                "/v",
                "zapret-discord-youtube",
                "/t",
                "REG_SZ",
                "/d",
                label,
                "/f",
            ],
        );

        let msg = format!("{create_out}\n{start_out}");
        self.push_log(format!("Service installed & started ({label})"));
        Ok(msg)
    }

    pub fn remove_services(&mut self) -> Result<String, String> {
        self.stop_standalone();
        let mut out = String::new();
        for (cmd, args) in [
            ("net", vec!["stop", "zapret"]),
            ("sc", vec!["delete", "zapret"]),
            ("taskkill", vec!["/IM", "winws.exe", "/IM", "winws2.exe", "/F"]),
            ("net", vec!["stop", "WinDivert"]),
            ("sc", vec!["delete", "WinDivert"]),
            ("net", vec!["stop", "WinDivert14"]),
            ("sc", vec!["delete", "WinDivert14"]),
        ] {
            if let Ok(s) = run_hidden(cmd, &args) {
                if !s.trim().is_empty() {
                    out.push_str(&s);
                    out.push('\n');
                }
            }
        }
        self.push_log("Removed zapret & WinDivert services".to_string());
        Ok(out)
    }

    pub fn query_status(&mut self) -> RuntimeStatus {
        if let Some(c) = &mut self.child {
            if let Ok(Some(_)) = c.try_wait() {
                self.child = None;
            }
        }
        let mut st = RuntimeStatus::default();

        if let Ok(tl) = run_hidden("tasklist", &["/FI", "IMAGENAME eq winws2.exe", "/FO", "CSV", "/NH"]) {
            for line in tl.lines() {
                if line.to_ascii_lowercase().contains("winws2.exe") {
                    st.winws_running = true;
                    let cols: Vec<&str> = line.split(',').collect();
                    if cols.len() >= 2 {
                        st.winws_pid = cols[1].trim().trim_matches('"').parse::<u32>().ok();
                    }
                    break;
                }
            }
        }

        st.service_state = query_sc_state("zapret");
        st.windivert_state = query_sc_state("WinDivert");

        if let Ok(reg) = run_hidden(
            "reg",
            &[
                "query",
                "HKLM\\System\\CurrentControlSet\\Services\\zapret",
                "/v",
                "zapret-discord-youtube",
            ],
        ) {
            for line in reg.lines() {
                if line.contains("zapret-discord-youtube") {
                    if let Some(pos) = line.find("REG_SZ") {
                        st.service_strategy = line[pos + 6..].trim().to_string();
                    }
                }
            }
        }

        st
    }
}

pub fn query_sc_state(service_name: &str) -> String {
    let Ok(out) = run_hidden("sc", &["query", service_name]) else {
        return "NOT_INSTALLED".to_string();
    };
    for line in out.lines() {
        let up = line.to_ascii_uppercase();
        if up.contains("STATE") {
            if let Some(word) = line.split_whitespace().last() {
                return word.to_string();
            }
        }
    }
    if out.contains("1060") {
        "NOT_INSTALLED".to_string()
    } else {
        "STOPPED".to_string()
    }
}

pub fn enable_tcp_timestamps() -> Result<String, String> {
    run_hidden("netsh", &["interface", "tcp", "set", "global", "timestamps=enabled"])
}

pub fn run_hidden(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    let err = String::from_utf8_lossy(&output.stderr);
    if !err.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&err);
    }
    Ok(text)
}

pub fn scan_fake_blobs(root: &Path) -> (Vec<FakeBlobInfo>, String, String) {
    let bin = root.join("bin");
    let mut list = Vec::new();
    let discord_hash = file_sha256(&bin.join("ACTIVE_DISCORD_UDP.bin")).unwrap_or_default();
    let game_hash = file_sha256(&bin.join("ACTIVE_GAME_UDP.bin")).unwrap_or_default();

    if let Ok(entries) = fs::read_dir(&bin) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            let lower = fname.to_ascii_lowercase();
            if !lower.ends_with(".bin") || lower.starts_with("active_") {
                continue;
            }
            let path = entry.path();
            if let Ok(meta) = entry.metadata() {
                if let Some(hash) = file_sha256(&path) {
                    list.push(FakeBlobInfo {
                        name: fname.trim_end_matches(".bin").to_string(),
                        file_name: fname,
                        sha256: hash,
                        size_bytes: meta.len(),
                    });
                }
            }
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));

    let cur_discord = list
        .iter()
        .find(|b| !discord_hash.is_empty() && b.sha256 == discord_hash)
        .map(|b| b.name.clone())
        .unwrap_or_else(|| "Custom / Unknown".to_string());
    let cur_game = list
        .iter()
        .find(|b| !game_hash.is_empty() && b.sha256 == game_hash)
        .map(|b| b.name.clone())
        .unwrap_or_else(|| "Custom / Unknown".to_string());

    (list, cur_discord, cur_game)
}

pub fn replace_active_fake(root: &Path, is_discord: bool, source_file_name: &str) -> Result<(), String> {
    let bin = root.join("bin");
    let target = if is_discord {
        bin.join("ACTIVE_DISCORD_UDP.bin")
    } else {
        bin.join("ACTIVE_GAME_UDP.bin")
    };
    let src = bin.join(source_file_name);
    fs::copy(&src, &target).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn update_ipset_online(root: &Path) -> Result<usize, String> {
    let url = "https://raw.githubusercontent.com/Flowseal/zapret-discord-youtube/refs/heads/main/.service/ipset-service.txt";
    let list_file = root.join("lists").join("ipset-all.txt");
    let list_str = list_file.to_string_lossy().to_string();
    let output = Command::new("curl.exe")
        .args([
            "--ssl-revoke-best-effort",
            "-L",
            "-sS",
            "-f",
            "--max-time",
            "15",
            "-o",
            &list_str,
            url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe failed: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("curl failed: {}", err.trim()));
    }
    let body = fs::read_to_string(&list_file).map_err(|e| e.to_string())?;
    let lines = body.lines().filter(|l| !l.trim().is_empty()).count();
    let _ = fs::write(root.join("lists").join("ipset-all.txt.backup"), &body);
    Ok(lines)
}

fn file_sha256(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn expand_vars(input: &str, gf_any: &str, gf_tcp: &str, gf_udp: &str) -> String {
    input
        .replace("%BIN%", ".\\")
        .replace("%LISTS%", "..\\lists\\")
        .replace("%LUA%", "..\\lua\\")
        .replace("%GameFilterTCP%", gf_tcp)
        .replace("%GameFilterUDP%", gf_udp)
        .replace("%GameFilter%", gf_any)
}

fn youtube_ws_fragments(mode: YoutubeWsMode) -> (String, String) {
    let (actions, extra) = match mode {
        YoutubeWsMode::Disabled => return (String::new(), String::new()),
        YoutubeWsMode::WsFake => (
            "--lua-desync=fake:blob=gz:tcp_seq=-10000:tcp_ack=-66000:ip_id=zero:repeats=5 --lua-desync=multidisorder:pos=1,midsld:ip_id=zero",
            " --blob=gz:0x00000000",
        ),
        YoutubeWsMode::WsDisorder => (
            "--lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero",
            "",
        ),
        YoutubeWsMode::WsDisorder2 => (
            "--lua-desync=multidisorder:pos=1,sld+2,midsld+2,endhost-3:ip_id=zero",
            "",
        ),
    };
    let opts = format!(
        "--wf-tcp-empty=1 --ipcache-hostname=1 --lua-init=@\"..\\lua\\wssize-compensate.lua\" --lua-init=@\"..\\lua\\wssize-retry.lua\"{extra}"
    );
    let profile = format!(
        "--name=GooglevideoWS --filter-tcp=443 --hostlist-domains=googlevideo.com --payload=all --in-range=-s1 --lua-desync=wssize_first_retry --lua-desync=wssize_compensate --in-range=x --lua-desync=wssize:wsize=1:scale=1 --payload=tls_client_hello {actions} --new"
    );
    (opts, profile)
}

fn strip_outer_quotes(s: &str) -> String {
    if let Some((k, v)) = s.split_once('=') {
        if v.starts_with('"') && v.ends_with('"') && v.len() >= 2 {
            return format!("{k}={}", &v[1..v.len() - 1]);
        }
        if let Some(rest) = v.strip_prefix("@\"") {
            if let Some(inner) = rest.strip_suffix('"') {
                return format!("{k}=@{inner}");
            }
        }
    }
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        return s[1..s.len() - 1].to_string();
    }
    s.to_string()
}

pub fn parse_entries(raw: &str) -> Vec<String> {
    raw.split(|c| c == '\n' || c == ',' || c == ';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect()
}

pub fn sanitize_slug(id: &str) -> String {
    let mut s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        s = "rule".to_string();
    }
    s
}

fn lua_step_literal(step: &str, default_payload: &str) -> String {
    let parts: Vec<&str> = step.split(':').collect();
    if parts.is_empty() {
        return String::new();
    }
    let func = parts[0].trim();
    let mut args_kv = Vec::new();
    let mut payload_filter = default_payload.to_string();

    for p in &parts[1..] {
        if let Some((k, v)) = p.split_once('=') {
            if k == "payload" {
                payload_filter = v.to_string();
            }
            args_kv.push(format!("[\"{}\"] = \"{}\"", lua_escape(k), lua_escape(v)));
        } else if !p.is_empty() {
            args_kv.push(format!("[\"{}\"] = \"\"", lua_escape(p)));
        }
    }

    format!(
        "        {{ func = \"{}\", payload_filter = \"{}\", arg = {{ {} }} }},\n",
        lua_escape(func),
        lua_escape(&payload_filter),
        args_kv.join(", ")
    )
}

fn lua_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
