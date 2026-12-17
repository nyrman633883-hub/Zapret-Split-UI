use crate::app_tracker::{
    is_elevated, relaunch_as_admin, spawn_tracker, TrackerConfig, TrackerSnapshot,
};
use crate::config::{
    ensure_user_lists, is_windows_autostart_enabled, load_check_updates, load_config,
    load_game_filter, load_ipset_mode, load_youtube_ws, save_check_updates, save_config,
    save_game_filter, save_youtube_ws, set_ipset_mode, set_windows_autostart, AppConfig,
    AppRoutingMode, AppRule, AppRuleAction, GameFilterMode, GameFilterSettings, IpsetMode,
    Language, SiteRule, SiteRuleAction, YoutubeWsMode,
};
use crate::diagnostics::{
    clear_discord_caches, parse_targets_file, probe_url, remove_conflicting_bypasses,
    run_strategy_autofinder, run_system_diagnostics, test_target, DiagItem, DiagLevel,
    StrategyBenchResult, TargetResult,
};
use crate::engine::{
    enable_tcp_timestamps, replace_active_fake, scan_fake_blobs, update_ipset_online, FakeBlobInfo,
    RuntimeStatus, ZapretEngine,
};
use crate::i18n::texts;
use crate::strategy::{discover_strategies, StrategyInfo};
use crate::tray::{TrayCommand, TrayController};
use crate::ui::theme::{apply_theme, install_fonts, palette, semi, Palette};
use crate::ui::widgets::{
    accent_btn, chrome_icon_button, err_btn, ghost_btn, hero_power_button, inner_card, nav_item,
    ok_btn, paint_icon, pill_badge, search_input, segmented_control, surface_card, toggle_row,
    toggle_switch, IconKind,
};
use eframe::egui;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Dashboard,
    AppsSplit,
    SitesSplit,
    Strategies,
    Lists,
    Diagnostics,
    Logs,
    Settings,
}

const LIST_PATHS: [&str; 7] = [
    "lists/list-general-user.txt",
    "lists/list-exclude-user.txt",
    "lists/ipset-exclude-user.txt",
    "lists/list-general.txt",
    "lists/list-google.txt",
    "lists/list-exclude.txt",
    "utils/targets.txt",
];

const SERVICE_PACKS: &[(&str, &[&str])] = &[
    (
        "Discord",
        &[
            "discord.com",
            "discord.gg",
            "discordapp.com",
            "discordapp.net",
            "discord.media",
            "discordcdn.com",
        ],
    ),
    (
        "YouTube",
        &[
            "youtube.com",
            "youtu.be",
            "googlevideo.com",
            "ytimg.com",
            "yt3.ggpht.com",
        ],
    ),
    ("Twitch", &["twitch.tv", "ttvnw.net", "jtvnw.net"]),
    (
        "Meta / IG",
        &["instagram.com", "cdninstagram.com", "facebook.com", "fbcdn.net"],
    ),
    ("X / Twitter", &["x.com", "twitter.com", "twimg.com", "t.co"]),
    ("OpenAI", &["openai.com", "chatgpt.com", "oaistatic.com", "oaiusercontent.com"]),
    ("Spotify", &["spotify.com", "scdn.co", "spotifycdn.com"]),
    ("Telegram", &["t.me", "telegram.org", "cdn-telegram.org"]),
    (
        "RU Direct",
        &[
            "gosuslugi.ru",
            "sberbank.ru",
            "tbank.ru",
            "vk.com",
            "yandex.ru",
            "ozon.ru",
            "wildberries.ru",
        ],
    ),
];

pub struct ZapretApp {
    root: PathBuf,
    elevated: bool,
    tab: Tab,
    config: AppConfig,
    applied_dark: bool,
    game_filter: GameFilterSettings,
    youtube_ws: YoutubeWsMode,
    ipset_mode: IpsetMode,
    check_updates: bool,
    windows_autostart: bool,
    strategies: Vec<StrategyInfo>,
    fakes: Vec<FakeBlobInfo>,
    active_discord_fake: String,
    active_game_fake: String,
    engine: ZapretEngine,
    status: RuntimeStatus,
    last_status_poll: Instant,
    tracker_cfg: Arc<Mutex<TrackerConfig>>,
    tracker_snap: Arc<Mutex<TrackerSnapshot>>,
    tray: TrayController,
    last_tray_active: bool,
    window_hidden: bool,
    force_exit: bool,
    banner_msg: Option<(String, bool, Instant)>,
    app_search: String,
    only_net_apps: bool,
    manual_exe_input: String,
    strat_search: String,
    selected_strat_preview: usize,
    selected_list_idx: usize,
    list_buffer: String,
    list_quick_add: String,
    list_search: String,
    list_raw_mode: bool,
    list_dirty: bool,
    diag_results: Arc<Mutex<Vec<DiagItem>>>,
    diag_running: Arc<Mutex<bool>>,
    test_results: Arc<Mutex<Vec<TargetResult>>>,
    test_running: Arc<Mutex<bool>>,
    ipset_updating: Arc<Mutex<bool>>,
    bench_results: Arc<Mutex<Vec<StrategyBenchResult>>>,
    bench_running: Arc<Mutex<bool>>,
    bench_cancel: Arc<AtomicBool>,
    bench_progress: Arc<Mutex<String>>,
    watchdog_last_probe: Instant,
    watchdog_probing: Arc<Mutex<bool>>,
    watchdog_fail_streak: Arc<Mutex<u32>>,
    watchdog_need_recover: Arc<AtomicBool>,
    log_filter: String,
    show_cmd_preview: bool,
    compiled_preview: String,
    license_text: String,
    third_party_text: String,
}

impl ZapretApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        root: PathBuf,
        start_minimized_arg: bool,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        ensure_user_lists(&root);

        let elevated = is_elevated();
        let config = load_config(&root);
        apply_theme(&cc.egui_ctx, config.dark_mode);

        let game_filter = load_game_filter(&root);
        let youtube_ws = load_youtube_ws(&root);
        let ipset_mode = load_ipset_mode(&root);
        let check_updates = load_check_updates(&root);
        let windows_autostart = is_windows_autostart_enabled();
        let strategies = discover_strategies(&root);
        let (fakes, active_discord_fake, active_game_fake) = scan_fake_blobs(&root);

        let logs = Arc::new(Mutex::new(Vec::new()));
        let mut engine = ZapretEngine::new(root.clone(), logs);
        let status = engine.query_status();

        let tracker_cfg = Arc::new(Mutex::new(TrackerConfig {
            enabled: config.app_split_enabled,
            routing_mode: config.app_routing_mode,
            rules: config.app_rules.clone(),
            interval_ms: config.app_tracker_interval_ms,
        }));
        let tracker_snap = Arc::new(Mutex::new(TrackerSnapshot::default()));
        spawn_tracker(root.clone(), tracker_cfg.clone(), tracker_snap.clone());

        let tray = TrayController::new();
        tray.set_active(status.winws_running);

        let list_buffer = fs::read_to_string(root.join(LIST_PATHS[0])).unwrap_or_default();
        let license_text = fs::read_to_string(root.join("LICENSE"))
            .unwrap_or_else(|_| "MIT License file not found.".to_string());
        let third_party_text = fs::read_to_string(root.join("THIRD_PARTY_LICENSES.md"))
            .unwrap_or_else(|_| "THIRD_PARTY_LICENSES.md not found.".to_string());

        let hide_initially = start_minimized_arg || config.start_minimized;
        if hide_initially {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        let dark_mode = config.dark_mode;
        let mut app = Self {
            root,
            elevated,
            tab: Tab::Dashboard,
            config,
            applied_dark: dark_mode,
            game_filter,
            youtube_ws,
            ipset_mode,
            check_updates,
            windows_autostart,
            strategies,
            fakes,
            active_discord_fake,
            active_game_fake,
            engine,
            status,
            last_status_poll: Instant::now(),
            tracker_cfg,
            tracker_snap,
            tray,
            last_tray_active: false,
            window_hidden: hide_initially,
            force_exit: false,
            banner_msg: None,
            app_search: String::new(),
            only_net_apps: true,
            manual_exe_input: String::new(),
            strat_search: String::new(),
            selected_strat_preview: 0,
            selected_list_idx: 0,
            list_buffer,
            list_quick_add: String::new(),
            list_search: String::new(),
            list_raw_mode: false,
            list_dirty: false,
            diag_results: Arc::new(Mutex::new(Vec::new())),
            diag_running: Arc::new(Mutex::new(false)),
            test_results: Arc::new(Mutex::new(Vec::new())),
            test_running: Arc::new(Mutex::new(false)),
            ipset_updating: Arc::new(Mutex::new(false)),
            bench_results: Arc::new(Mutex::new(Vec::new())),
            bench_running: Arc::new(Mutex::new(false)),
            bench_cancel: Arc::new(AtomicBool::new(false)),
            bench_progress: Arc::new(Mutex::new(String::new())),
            watchdog_last_probe: Instant::now(),
            watchdog_probing: Arc::new(Mutex::new(false)),
            watchdog_fail_streak: Arc::new(Mutex::new(0)),
            watchdog_need_recover: Arc::new(AtomicBool::new(false)),
            log_filter: String::new(),
            show_cmd_preview: false,
            compiled_preview: String::new(),
            license_text,
            third_party_text,
        };

        app.refresh_compiled_preview();
        app.engine.push_log(format!(
            "Loaded {} strategies from {}",
            app.strategies.len(),
            app.root.display()
        ));

        if app.config.auto_start_bypass && app.elevated && !app.status.winws_running {
            app.action_start_bypass();
        }

        app
    }

    fn pal(&self) -> Palette {
        palette(self.config.dark_mode)
    }

    fn sync_tracker_config(&self) {
        if let Ok(mut g) = self.tracker_cfg.lock() {
            g.enabled = self.config.app_split_enabled;
            g.routing_mode = self.config.app_routing_mode;
            g.rules = self.config.app_rules.clone();
            g.interval_ms = self.config.app_tracker_interval_ms;
        }
    }

    fn persist_config(&mut self) {
        self.sync_tracker_config();
        self.refresh_compiled_preview();
        if let Err(e) = save_config(&self.root, &self.config) {
            self.set_banner(format!("Config error: {e}"), true);
        }
    }

    fn refresh_compiled_preview(&mut self) {
        match self.engine.compile_launch(
            &self.config,
            &self.strategies,
            &self.game_filter,
            self.youtube_ws,
        ) {
            Ok(c) => self.compiled_preview = c.preview,
            Err(e) => self.compiled_preview = format!("Error: {e}"),
        }
    }

    fn set_banner(&mut self, msg: String, is_err: bool) {
        self.engine.push_log(msg.clone());
        self.banner_msg = Some((msg, is_err, Instant::now()));
    }

    fn action_start_bypass(&mut self) {
        let t = texts(self.config.language);
        if !self.elevated {
            self.set_banner(t.msg_need_admin.to_string(), true);
            return;
        }
        self.persist_config();
        match self.engine.start_standalone(
            &self.config,
            &self.strategies,
            &self.game_filter,
            self.youtube_ws,
        ) {
            Ok(_) => {
                self.status = self.engine.query_status();
                let name = self.config.active_strategy.trim_end_matches(".bat").to_string();
                self.set_banner(format!("{} {name}", t.msg_started), false);
            }
            Err(e) => self.set_banner(e, true),
        }
    }

    fn action_stop_bypass(&mut self) {
        let t = texts(self.config.language);
        self.engine.stop_standalone();
        self.status = self.engine.query_status();
        self.set_banner(t.msg_stopped.to_string(), false);
    }

    fn action_restart_bypass(&mut self) {
        if self.status.service_state == "RUNNING" {
            self.action_install_service();
        } else {
            self.action_start_bypass();
        }
    }

    fn action_install_service(&mut self) {
        let t = texts(self.config.language);
        if !self.elevated {
            self.set_banner(t.msg_need_admin.to_string(), true);
            return;
        }
        self.persist_config();
        match self.engine.install_service(
            &self.config,
            &self.strategies,
            &self.game_filter,
            self.youtube_ws,
        ) {
            Ok(_) => {
                self.status = self.engine.query_status();
                self.set_banner(t.msg_svc_installed.to_string(), false);
            }
            Err(e) => self.set_banner(e, true),
        }
    }

    fn action_remove_services(&mut self) {
        let t = texts(self.config.language);
        if !self.elevated {
            self.set_banner(t.msg_need_admin.to_string(), true);
            return;
        }
        match self.engine.remove_services() {
            Ok(_) => {
                self.status = self.engine.query_status();
                self.set_banner(t.msg_svc_removed.to_string(), false);
            }
            Err(e) => self.set_banner(e, true),
        }
    }

    fn trigger_diagnostics(&mut self) {
        if *self.diag_running.lock().unwrap() {
            return;
        }
        *self.diag_running.lock().unwrap() = true;
        let root = self.root.clone();
        let lang = self.config.language;
        let out = self.diag_results.clone();
        let flag = self.diag_running.clone();
        thread::spawn(move || {
            let res = run_system_diagnostics(&root, lang);
            if let Ok(mut g) = out.lock() {
                *g = res;
            }
            if let Ok(mut f) = flag.lock() {
                *f = false;
            }
        });
    }

    fn trigger_target_tests(&mut self) {
        if *self.test_running.lock().unwrap() {
            return;
        }
        *self.test_running.lock().unwrap() = true;
        let entries = parse_targets_file(&self.root);
        let out = self.test_results.clone();
        let flag = self.test_running.clone();
        if let Ok(mut g) = out.lock() {
            g.clear();
        }
        thread::spawn(move || {
            let mut handles = Vec::new();
            for entry in entries {
                handles.push(thread::spawn(move || test_target(&entry)));
            }
            let mut results = Vec::new();
            for h in handles {
                if let Ok(r) = h.join() {
                    results.push(r);
                }
            }
            if let Ok(mut g) = out.lock() {
                *g = results;
            }
            if let Ok(mut f) = flag.lock() {
                *f = false;
            }
        });
    }

    fn trigger_autofinder(&mut self, max_count: usize) {
        let t = texts(self.config.language);
        if !self.elevated {
            self.set_banner(t.msg_need_admin.to_string(), true);
            return;
        }
        if *self.bench_running.lock().unwrap() {
            return;
        }
        *self.bench_running.lock().unwrap() = true;
        self.bench_cancel.store(false, Ordering::Relaxed);
        if let Ok(mut g) = self.bench_results.lock() {
            g.clear();
        }

        let root = self.root.clone();
        let cfg = self.config.clone();
        let strats = self.strategies.clone();
        let gf = self.game_filter.clone();
        let ytws = self.youtube_ws;
        let cancel = self.bench_cancel.clone();
        let out = self.bench_results.clone();
        let prog = self.bench_progress.clone();
        let running = self.bench_running.clone();

        thread::spawn(move || {
            run_strategy_autofinder(&root, &cfg, &strats, &gf, ytws, max_count, cancel, out, prog);
            if let Ok(mut f) = running.lock() {
                *f = false;
            }
        });
    }

    fn trigger_ipset_update(&mut self) {
        if *self.ipset_updating.lock().unwrap() {
            return;
        }
        *self.ipset_updating.lock().unwrap() = true;
        let root = self.root.clone();
        let flag = self.ipset_updating.clone();
        let logs = self.engine.logs.clone();
        thread::spawn(move || {
            let msg = match update_ipset_online(&root) {
                Ok(n) => format!("IPSet updated ({n} entries)"),
                Err(e) => format!("IPSet update failed: {e}"),
            };
            if let Ok(mut g) = logs.lock() {
                let ts = chrono::Local::now().format("%H:%M:%S");
                g.push(format!("[{ts}] {msg}"));
            }
            if let Ok(mut f) = flag.lock() {
                *f = false;
            }
        });
    }

    fn poll_watchdog(&mut self) {
        if self.watchdog_need_recover.swap(false, Ordering::Relaxed) {
            if !self.config.watchdog_fallback_strategy.is_empty()
                && self.config.watchdog_fallback_strategy != self.config.active_strategy
            {
                let next = self.config.watchdog_fallback_strategy.clone();
                self.config.watchdog_fallback_strategy = self.config.active_strategy.clone();
                self.config.active_strategy = next;
                self.engine.push_log(format!(
                    "Watchdog: switched strategy to {}",
                    self.config.active_strategy
                ));
            } else {
                self.engine
                    .push_log("Watchdog: restarting active strategy".to_string());
            }
            self.action_restart_bypass();
        }

        if !self.config.watchdog_enabled
            || !self.status.winws_running
            || *self.bench_running.lock().unwrap()
        {
            return;
        }

        let interval = Duration::from_secs(self.config.watchdog_interval_secs.clamp(15, 600));
        if self.watchdog_last_probe.elapsed() < interval {
            return;
        }
        if *self.watchdog_probing.lock().unwrap() {
            return;
        }

        self.watchdog_last_probe = Instant::now();
        *self.watchdog_probing.lock().unwrap() = true;

        let url = self.config.watchdog_url.clone();
        let probing = self.watchdog_probing.clone();
        let streak = self.watchdog_fail_streak.clone();
        let recover = self.watchdog_need_recover.clone();
        let logs = self.engine.logs.clone();

        thread::spawn(move || {
            let (ok, ms) = probe_url(&url);
            if ok {
                if let Ok(mut s) = streak.lock() {
                    *s = 0;
                }
            } else {
                let fails = if let Ok(mut s) = streak.lock() {
                    *s += 1;
                    *s
                } else {
                    1
                };
                if let Ok(mut g) = logs.lock() {
                    let ts = chrono::Local::now().format("%H:%M:%S");
                    g.push(format!("[{ts}] [watchdog] probe failed ({fails}/3) {url} ({ms} ms)"));
                }
                if fails >= 3 {
                    if let Ok(mut s) = streak.lock() {
                        *s = 0;
                    }
                    recover.store(true, Ordering::Relaxed);
                }
            }
            if let Ok(mut p) = probing.lock() {
                *p = false;
            }
        });
    }

    fn add_or_update_app_rule(&mut self, exe_name: &str, action: AppRuleAction, force_all: bool) {
        let clean = exe_name.trim().to_string();
        if clean.is_empty() {
            return;
        }
        if let Some(existing) = self
            .config
            .app_rules
            .iter_mut()
            .find(|r| r.exe_name.eq_ignore_ascii_case(&clean))
        {
            existing.enabled = true;
            existing.action = action;
            existing.force_all_traffic = force_all;
        } else {
            let base_name = clean.trim_end_matches(".exe").to_string();
            let id = format!(
                "app_{}_{}",
                base_name.to_ascii_lowercase(),
                chrono::Utc::now().timestamp_millis() % 100000
            );
            self.config.app_rules.push(AppRule {
                id,
                enabled: true,
                exe_name: clean,
                display_name: base_name,
                action,
                strategy_name: self.config.active_strategy.clone(),
                force_all_traffic: force_all,
                custom_tcp_ports: "80,443".to_string(),
                custom_udp_ports: "443".to_string(),
            });
        }
        self.persist_config();
    }

    fn add_site_preset(&mut self, name: &str, domains: &str, action: SiteRuleAction) {
        let id = format!(
            "site_{}_{}",
            name.to_ascii_lowercase().replace(' ', "_"),
            chrono::Utc::now().timestamp_millis() % 100000
        );
        self.config.site_rules.push(SiteRule {
            id,
            enabled: true,
            name: name.to_string(),
            domains: domains.to_string(),
            ips: String::new(),
            tcp_ports: "80,443".to_string(),
            udp_ports: "443".to_string(),
            l7_filter: String::new(),
            action,
            strategy_name: self.config.active_strategy.clone(),
            custom_desync_tcp: String::new(),
            custom_desync_udp: String::new(),
        });
        self.persist_config();
    }

    fn load_selected_list(&mut self, idx: usize) {
        self.selected_list_idx = idx;
        let rel = LIST_PATHS[idx];
        self.list_buffer = fs::read_to_string(self.root.join(rel)).unwrap_or_default();
        self.list_dirty = false;
    }

    fn save_selected_list(&mut self) {
        let t = texts(self.config.language);
        let rel = LIST_PATHS[self.selected_list_idx];
        match fs::write(self.root.join(rel), &self.list_buffer) {
            Ok(_) => {
                self.list_dirty = false;
                self.set_banner(format!("{} {rel}", t.msg_saved), false);
            }
            Err(e) => self.set_banner(format!("{rel}: {e}"), true),
        }
    }

    fn add_entries_to_list(&mut self, raw_items: &[&str]) {
        let is_targets = self.selected_list_idx == 6;
        let mut existing: BTreeSet<String> = self
            .list_buffer
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        let mut added = 0;
        for raw in raw_items {
            let item = if is_targets {
                raw.trim().to_string()
            } else {
                normalize_domain_or_ip(raw)
            };
            if !item.is_empty() && !existing.contains(&item) {
                if !self.list_buffer.is_empty() && !self.list_buffer.ends_with('\n') {
                    self.list_buffer.push('\n');
                }
                self.list_buffer.push_str(&item);
                self.list_buffer.push('\n');
                existing.insert(item);
                added += 1;
            }
        }
        if added > 0 {
            self.list_dirty = true;
        }
    }

    fn handle_tray_events(&mut self, ctx: &egui::Context) {
        while let Some(cmd) = self.tray.poll() {
            match cmd {
                TrayCommand::Show => {
                    self.window_hidden = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::ToggleBypass => {
                    if self.status.winws_running {
                        self.action_stop_bypass();
                    } else {
                        self.action_start_bypass();
                    }
                }
                TrayCommand::Quit => {
                    self.force_exit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn handle_window_resize_edges(&self, ctx: &egui::Context) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_max {
            return;
        }
        let rect = ctx.screen_rect();
        let margin = 6.0_f32;
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            let left = pos.x <= rect.left() + margin;
            let right = pos.x >= rect.right() - margin;
            let top = pos.y <= rect.top() + margin;
            let bottom = pos.y >= rect.bottom() - margin;

            let dir = match (left, right, top, bottom) {
                (true, _, true, _) => Some(egui::ResizeDirection::NorthWest),
                (_, true, true, _) => Some(egui::ResizeDirection::NorthEast),
                (true, _, _, true) => Some(egui::ResizeDirection::SouthWest),
                (_, true, _, true) => Some(egui::ResizeDirection::SouthEast),
                (true, _, _, _) => Some(egui::ResizeDirection::West),
                (_, true, _, _) => Some(egui::ResizeDirection::East),
                (_, _, true, _) => Some(egui::ResizeDirection::North),
                (_, _, _, true) => Some(egui::ResizeDirection::South),
                _ => None,
            };

            if let Some(d) = dir {
                let cursor = match d {
                    egui::ResizeDirection::North | egui::ResizeDirection::South => {
                        egui::CursorIcon::ResizeVertical
                    }
                    egui::ResizeDirection::East | egui::ResizeDirection::West => {
                        egui::CursorIcon::ResizeHorizontal
                    }
                    egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                        egui::CursorIcon::ResizeNwSe
                    }
                    egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
                        egui::CursorIcon::ResizeNeSw
                    }
                };
                ctx.set_cursor_icon(cursor);
                if ctx.input(|i| i.pointer.primary_pressed()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
                }
            }
        }
    }

    fn render_title_bar(&mut self, ctx: &egui::Context) {
        let p = self.pal();
        let t = texts(self.config.language);
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        egui::TopBottomPanel::top("custom_title_bar")
            .exact_height(46.0)
            .frame(
                egui::Frame::new()
                    .fill(p.chrome)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .inner_margin(egui::Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                let title_rect = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    let brand_col = if self.status.winws_running { p.ok } else { p.accent };
                    let (logo_rect, _) =
                        ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(logo_rect, egui::CornerRadius::same(7), brand_col);
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(logo_rect.center(), egui::vec2(16.0, 16.0)),
                        IconKind::Shield,
                        egui::Color32::WHITE,
                    );

                    ui.add_space(2.0);
                    ui.label(semi("Zapret Split", 14.5).color(p.text));
                    ui.label(egui::RichText::new("2.0").size(12.0).color(p.text_muted));

                    if let Some((msg, is_err, ts)) = self.banner_msg.clone() {
                        if ts.elapsed() > Duration::from_secs(7) {
                            self.banner_msg = None;
                        } else {
                            ui.add_space(10.0);
                            let (c, bg) = if is_err {
                                (p.err, p.err_bg)
                            } else {
                                (p.ok, p.ok_bg)
                            };
                            pill_badge(ui, &msg, c, bg);
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chrome_icon_button(ui, p, IconKind::Close, true).clicked() {
                            if self.config.minimize_to_tray {
                                self.window_hidden = true;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                            } else {
                                self.force_exit = true;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        if chrome_icon_button(ui, p, IconKind::Maximize, false).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        if chrome_icon_button(ui, p, IconKind::Minimize, false).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        ui.add_space(6.0);

                        let theme_ic = if self.config.dark_mode {
                            IconKind::Sun
                        } else {
                            IconKind::Moon
                        };
                        if chrome_icon_button(ui, p, theme_ic, false).clicked() {
                            self.config.dark_mode = !self.config.dark_mode;
                            self.persist_config();
                        }

                        ui.add_space(4.0);

                        let mut lang = self.config.language;
                        if segmented_control(ui, p, &mut lang, &[(Language::Ru, "RU"), (Language::En, "EN")]) {
                            self.config.language = lang;
                            self.persist_config();
                        }

                        if !self.elevated {
                            ui.add_space(6.0);
                            let admin_btn = egui::Button::new(
                                semi(t.btn_relaunch_admin, 12.0).color(p.warn),
                            )
                            .fill(p.warn_bg)
                            .stroke(egui::Stroke::new(1.0_f32, p.warn))
                            .corner_radius(egui::CornerRadius::same(7))
                            .min_size(egui::vec2(0.0, 28.0));
                            if ui.add(admin_btn).clicked() {
                                match relaunch_as_admin() {
                                    Ok(_) => {
                                        self.force_exit = true;
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                    Err(e) => self.set_banner(e, true),
                                }
                            }
                        }
                    });
                });

                let drag_rect = egui::Rect::from_min_max(
                    egui::pos2(title_rect.left() + 8.0, title_rect.top() + 4.0),
                    egui::pos2(title_rect.right() - 480.0, title_rect.bottom()),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    ui.id().with("titlebar_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                }
            });
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = self.pal();
        let t = texts(self.config.language);
        let snap = self.tracker_snap.lock().map(|g| g.clone()).unwrap_or_default();
        let app_cnt = self.config.app_rules.iter().filter(|r| r.enabled).count();
        let site_cnt = self.config.site_rules.iter().filter(|r| r.enabled).count();

        egui::SidePanel::left("nav_panel")
            .exact_width(226.0)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.label(semi(t.sec_control, 10.5).color(p.text_muted));
                ui.add_space(2.0);
                if nav_item(ui, p, IconKind::Home, t.nav_dashboard, self.tab == Tab::Dashboard, None) {
                    self.tab = Tab::Dashboard;
                }

                ui.add_space(10.0);
                ui.label(semi(t.sec_split, 10.5).color(p.text_muted));
                ui.add_space(2.0);
                if nav_item(
                    ui,
                    p,
                    IconKind::Apps,
                    t.nav_apps,
                    self.tab == Tab::AppsSplit,
                    Some(app_cnt),
                ) {
                    self.tab = Tab::AppsSplit;
                }
                if nav_item(
                    ui,
                    p,
                    IconKind::Globe,
                    t.nav_sites,
                    self.tab == Tab::SitesSplit,
                    Some(site_cnt),
                ) {
                    self.tab = Tab::SitesSplit;
                }

                ui.add_space(10.0);
                ui.label(semi(t.sec_tools, 10.5).color(p.text_muted));
                ui.add_space(2.0);
                if nav_item(
                    ui,
                    p,
                    IconKind::Bolt,
                    t.nav_strategies,
                    self.tab == Tab::Strategies,
                    None,
                ) {
                    self.tab = Tab::Strategies;
                }
                if nav_item(ui, p, IconKind::List, t.nav_lists, self.tab == Tab::Lists, None) {
                    self.tab = Tab::Lists;
                }
                if nav_item(
                    ui,
                    p,
                    IconKind::Pulse,
                    t.nav_diag,
                    self.tab == Tab::Diagnostics,
                    None,
                ) {
                    self.tab = Tab::Diagnostics;
                }
                if nav_item(ui, p, IconKind::Terminal, t.nav_logs, self.tab == Tab::Logs, None) {
                    self.tab = Tab::Logs;
                }
                if nav_item(
                    ui,
                    p,
                    IconKind::Settings,
                    t.nav_settings,
                    self.tab == Tab::Settings,
                    None,
                ) {
                    self.tab = Tab::Settings;
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    inner_card(ui, p, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.horizontal(|ui| {
                                let dot_col =
                                    if self.status.winws_running { p.ok } else { p.text_muted };
                                let (dr, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dr.center(), 4.0, dot_col);
                                ui.label(
                                    semi(
                                        if self.status.winws_running {
                                            t.status_running
                                        } else {
                                            t.status_stopped
                                        },
                                        12.5,
                                    )
                                    .color(p.text),
                                );
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "WinDivert: {}",
                                    localize_svc_state(
                                        &self.status.windivert_state,
                                        self.config.language
                                    )
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} {}T / {}U ({})",
                                    t.sidebar_sockets,
                                    snap.active_mapped_tcp,
                                    snap.active_mapped_udp,
                                    snap.total_sockets
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                        });
                    });
                });
            });
    }

    fn render_dashboard(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);
        let snap = self.tracker_snap.lock().map(|g| g.clone()).unwrap_or_default();

        egui::ScrollArea::vertical().show(ui, |ui| {
            surface_card(ui, p, |ui| {
                ui.columns(2, |cols| {
                    cols[0].horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.add_space(8.0);
                            if hero_power_button(ui, p, self.status.winws_running).clicked() {
                                if self.status.winws_running {
                                    self.action_stop_bypass();
                                } else {
                                    self.action_start_bypass();
                                }
                            }
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            let title = if self.status.winws_running {
                                if self.config.language == Language::Ru {
                                    "Обход DPI активен"
                                } else {
                                    "DPI Bypass Active"
                                }
                            } else if self.config.language == Language::Ru {
                                "Обход DPI отключён"
                            } else {
                                "DPI Bypass Inactive"
                            };
                            ui.label(semi(title, 19.0).color(if self.status.winws_running {
                                p.ok
                            } else {
                                p.text
                            }));
                            ui.add_space(2.0);
                            let strat_clean = self.config.active_strategy.trim_end_matches(".bat");
                            let pid_txt = self
                                .status
                                .winws_pid
                                .map(|id| format!("PID {id}"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                egui::RichText::new(format!("{strat_clean}  ·  {pid_txt}"))
                                    .size(13.0)
                                    .color(p.text_sec),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if self.status.winws_running {
                                    if ui.add(err_btn(t.btn_stop, p)).clicked() {
                                        self.action_stop_bypass();
                                    }
                                    if ui.add(ghost_btn(t.btn_restart, p)).clicked() {
                                        self.action_restart_bypass();
                                    }
                                } else if ui.add(ok_btn(t.btn_start, p)).clicked() {
                                    self.action_start_bypass();
                                }
                            });
                        });
                    });

                    cols[1].vertical(|ui| {
                        ui.label(semi(t.active_strategy, 13.5).color(p.text_sec));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let cur_display =
                                self.config.active_strategy.trim_end_matches(".bat").to_string();
                            egui::ComboBox::from_id_salt("base_strategy_combo")
                                .width(230.0)
                                .selected_text(cur_display)
                                .show_ui(ui, |ui| {
                                    for s in &self.strategies {
                                        if ui
                                            .selectable_value(
                                                &mut self.config.active_strategy,
                                                s.file_name.clone(),
                                                &s.display_name,
                                            )
                                            .clicked()
                                        {
                                            let _ = save_config(&self.root, &self.config);
                                        }
                                    }
                                });
                            if ui.add(accent_btn(t.btn_install_svc, p)).clicked() {
                                self.action_install_service();
                            }
                            if ui.add(ghost_btn(t.btn_remove_svc, p)).clicked() {
                                self.action_remove_services();
                            }
                        });
                        ui.add_space(10.0);
                        let mut changed = false;
                        ui.horizontal_wrapped(|ui| {
                            changed |= toggle_row(
                                ui,
                                p,
                                t.nav_apps,
                                &mut self.config.app_split_enabled,
                            );
                            ui.add_space(12.0);
                            changed |= toggle_row(
                                ui,
                                p,
                                t.nav_sites,
                                &mut self.config.site_split_enabled,
                            );
                        });
                        if changed {
                            self.persist_config();
                        }
                    });
                });
            });

            ui.add_space(14.0);

            ui.columns(2, |cols| {
                surface_card(&mut cols[0], p, |ui| {
                    ui.label(semi(t.quick_switches, 15.5));
                    ui.add_space(12.0);

                    ui.label(semi(t.game_filter, 12.5).color(p.text_sec));
                    ui.add_space(4.0);
                    let mut gf_changed = segmented_control(
                        ui,
                        p,
                        &mut self.game_filter.mode,
                        &[
                            (GameFilterMode::Disabled, t.disabled),
                            (GameFilterMode::All, "TCP+UDP"),
                            (GameFilterMode::Tcp, "TCP"),
                            (GameFilterMode::Udp, "UDP"),
                        ],
                    );
                    if self.game_filter.mode != GameFilterMode::Disabled {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("TCP:").color(p.text_muted));
                            gf_changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.game_filter.tcp_range)
                                        .desired_width(110.0),
                                )
                                .changed();
                            ui.label(egui::RichText::new("UDP:").color(p.text_muted));
                            gf_changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.game_filter.udp_range)
                                        .desired_width(110.0),
                                )
                                .changed();
                        });
                    }
                    if gf_changed {
                        let _ = save_game_filter(&self.root, &self.game_filter);
                        self.refresh_compiled_preview();
                    }

                    ui.add_space(12.0);
                    ui.label(semi(t.ipset_filter, 12.5).color(p.text_sec));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut mode_cur = self.ipset_mode;
                        if segmented_control(
                            ui,
                            p,
                            &mut mode_cur,
                            &[
                                (IpsetMode::Loaded, t.loaded),
                                (IpsetMode::None, t.none),
                                (IpsetMode::Any, t.any),
                            ],
                        ) {
                            match set_ipset_mode(&self.root, mode_cur) {
                                Ok(_) => {
                                    self.ipset_mode = load_ipset_mode(&self.root);
                                    self.set_banner(
                                        format!("IPSet: {}", self.ipset_mode.as_str()),
                                        false,
                                    );
                                }
                                Err(e) => self.set_banner(e, true),
                            }
                        }
                        let updating = *self.ipset_updating.lock().unwrap();
                        if ui
                            .add_enabled(!updating, ghost_btn(t.update_ipset, p))
                            .clicked()
                        {
                            self.trigger_ipset_update();
                        }
                    });

                    ui.add_space(12.0);
                    ui.label(semi(t.youtube_ws, 12.5).color(p.text_sec));
                    ui.add_space(4.0);
                    if segmented_control(
                        ui,
                        p,
                        &mut self.youtube_ws,
                        &[
                            (YoutubeWsMode::Disabled, t.disabled),
                            (YoutubeWsMode::WsFake, "Fake"),
                            (YoutubeWsMode::WsDisorder, "Disorder"),
                            (YoutubeWsMode::WsDisorder2, "Disorder 2"),
                        ],
                    ) {
                        let _ = save_youtube_ws(&self.root, self.youtube_ws);
                        self.refresh_compiled_preview();
                    }

                    ui.add_space(12.0);
                    ui.label(semi(t.active_fakes, 12.5).color(p.text_sec));
                    ui.add_space(6.0);
                    egui::Grid::new("fakes_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Discord UDP").color(p.text_muted));
                            egui::ComboBox::from_id_salt("fake_discord_combo")
                                .width(275.0)
                                .selected_text(&self.active_discord_fake)
                                .show_ui(ui, |ui| {
                                    for fb in self.fakes.clone() {
                                        if ui
                                            .selectable_label(
                                                self.active_discord_fake == fb.name,
                                                format!("{} ({} B)", fb.name, fb.size_bytes),
                                            )
                                            .clicked()
                                        {
                                            if replace_active_fake(&self.root, true, &fb.file_name)
                                                .is_ok()
                                            {
                                                self.active_discord_fake = fb.name;
                                                self.set_banner(
                                                    "ACTIVE_DISCORD_UDP.bin updated".to_string(),
                                                    false,
                                                );
                                            }
                                        }
                                    }
                                });
                            ui.end_row();

                            ui.label(egui::RichText::new("Game UDP").color(p.text_muted));
                            egui::ComboBox::from_id_salt("fake_game_combo")
                                .width(275.0)
                                .selected_text(&self.active_game_fake)
                                .show_ui(ui, |ui| {
                                    for fb in self.fakes.clone() {
                                        if ui
                                            .selectable_label(
                                                self.active_game_fake == fb.name,
                                                format!("{} ({} B)", fb.name, fb.size_bytes),
                                            )
                                            .clicked()
                                        {
                                            if replace_active_fake(&self.root, false, &fb.file_name)
                                                .is_ok()
                                            {
                                                self.active_game_fake = fb.name;
                                                self.set_banner(
                                                    "ACTIVE_GAME_UDP.bin updated".to_string(),
                                                    false,
                                                );
                                            }
                                        }
                                    }
                                });
                            ui.end_row();
                        });
                });

                cols[1].vertical(|ui| {
                    surface_card(ui, p, |ui| {
                        ui.label(semi(
                            if self.config.language == Language::Ru {
                                "Состояние системы"
                            } else {
                                "System Telemetry"
                            },
                            15.5,
                        ));
                        ui.add_space(10.0);
                        ui.columns(2, |mc| {
                            inner_card(&mut mc[0], p, |ui| {
                                ui.label(semi(t.card_service, 11.5).color(p.text_muted));
                                ui.add_space(4.0);
                                let svc_lbl =
                                    localize_svc_state(&self.status.service_state, self.config.language);
                                let svc_col = if self.status.service_state == "RUNNING" {
                                    p.ok
                                } else {
                                    p.text
                                };
                                ui.label(semi(svc_lbl, 16.0).color(svc_col));
                                let st_name = if self.status.service_strategy.is_empty() {
                                    "—"
                                } else {
                                    &self.status.service_strategy
                                };
                                ui.label(egui::RichText::new(st_name).size(12.0).color(p.text_muted));
                            });
                            inner_card(&mut mc[1], p, |ui| {
                                ui.label(semi(t.card_tracker, 11.5).color(p.text_muted));
                                ui.add_space(4.0);
                                ui.label(
                                    semi(
                                        format!(
                                            "{} / {}",
                                            snap.active_mapped_tcp + snap.active_mapped_udp,
                                            snap.total_sockets
                                        ),
                                        16.0,
                                    )
                                    .color(p.accent),
                                );
                                let m = match self.config.app_routing_mode {
                                    AppRoutingMode::Blacklist => "Blacklist",
                                    AppRoutingMode::Whitelist => "Whitelist",
                                };
                                ui.label(egui::RichText::new(m).size(12.0).color(p.text_muted));
                            });
                        });
                    });

                    ui.add_space(14.0);

                    surface_card(ui, p, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(semi(t.watchdog_title, 15.5));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if toggle_switch(ui, p, &mut self.config.watchdog_enabled)
                                        .changed()
                                    {
                                        self.persist_config();
                                    }
                                },
                            );
                        });
                        ui.label(
                            egui::RichText::new(t.watchdog_enable)
                                .size(12.0)
                                .color(p.text_muted),
                        );

                        ui.add_space(10.0);
                        let mut changed = false;
                        egui::Grid::new("wd_grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.watchdog_url).color(p.text_sec));
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut self.config.watchdog_url)
                                            .desired_width(235.0),
                                    )
                                    .changed();
                                ui.end_row();

                                ui.label(egui::RichText::new(t.watchdog_interval).color(p.text_sec));
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut self.config.watchdog_interval_secs)
                                            .range(15..=600)
                                            .suffix(" s"),
                                    )
                                    .changed();
                                ui.end_row();

                                ui.label(egui::RichText::new(t.watchdog_fallback).color(p.text_sec));
                                let fb_disp = self
                                    .config
                                    .watchdog_fallback_strategy
                                    .trim_end_matches(".bat")
                                    .to_string();
                                egui::ComboBox::from_id_salt("wd_fallback_combo")
                                    .width(235.0)
                                    .selected_text(fb_disp)
                                    .show_ui(ui, |ui| {
                                        for s in &self.strategies {
                                            changed |= ui
                                                .selectable_value(
                                                    &mut self.config.watchdog_fallback_strategy,
                                                    s.file_name.clone(),
                                                    &s.display_name,
                                                )
                                                .changed();
                                        }
                                    });
                                ui.end_row();
                            });
                        if changed {
                            self.persist_config();
                        }
                    });
                });
            });
        });
    }

    fn render_apps_split(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);
        let snap = self.tracker_snap.lock().map(|g| g.clone()).unwrap_or_default();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(semi(t.app_split_title, 20.0));
                ui.label(egui::RichText::new(t.app_split_desc).size(12.5).color(p.text_muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(accent_btn(t.save_and_apply, p)).clicked() {
                    self.persist_config();
                    if self.status.winws_running {
                        self.action_restart_bypass();
                    } else {
                        self.set_banner(t.msg_saved.to_string(), false);
                    }
                }
            });
        });
        ui.add_space(10.0);

        surface_card(ui, p, |ui| {
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= toggle_row(ui, p, t.enable_app_split, &mut self.config.app_split_enabled);
                ui.add_space(14.0);
                changed |= segmented_control(
                    ui,
                    p,
                    &mut self.config.app_routing_mode,
                    &[
                        (AppRoutingMode::Blacklist, t.mode_blacklist),
                        (AppRoutingMode::Whitelist, t.mode_whitelist),
                    ],
                );
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                let enter = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.manual_exe_input)
                            .hint_text(t.exe_hint)
                            .desired_width(220.0),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.add(ghost_btn(t.add_rule, p)).clicked() || enter)
                    && !self.manual_exe_input.trim().is_empty()
                {
                    let exe = self.manual_exe_input.clone();
                    self.manual_exe_input.clear();
                    self.add_or_update_app_rule(&exe, AppRuleAction::UseActiveStrategy, false);
                }
                if ui.add(ghost_btn(t.browse_exe, p)).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Executables", &["exe"])
                        .pick_file()
                    {
                        if let Some(fname) = path.file_name() {
                            let exe = fname.to_string_lossy().to_string();
                            self.add_or_update_app_rule(&exe, AppRuleAction::CustomStrategy, true);
                        }
                    }
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new(t.quick_add_popular).size(12.0).color(p.text_muted));
                for (exe, act) in [
                    ("Discord.exe", AppRuleAction::UseActiveStrategy),
                    ("chrome.exe", AppRuleAction::UseActiveStrategy),
                    ("Telegram.exe", AppRuleAction::CustomStrategy),
                    ("steam.exe", AppRuleAction::Exclude),
                ] {
                    if ui.small_button(format!("+ {exe}")).clicked() {
                        self.add_or_update_app_rule(exe, act, act == AppRuleAction::CustomStrategy);
                    }
                }
            });
            if changed {
                self.persist_config();
            }
        });

        ui.add_space(12.0);

        ui.columns(2, |cols| {
            surface_card(&mut cols[0], p, |ui| {
                ui.label(semi(
                    format!("{} ({})", t.configured_app_rules, self.config.app_rules.len()),
                    15.0,
                ));
                ui.add_space(8.0);

                let mut remove_idx: Option<usize> = None;
                let mut modified = false;
                let strat_names: Vec<String> =
                    self.strategies.iter().map(|s| s.file_name.clone()).collect();

                egui::ScrollArea::vertical()
                    .id_salt("app_rules_scroll")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        for (idx, rule) in self.config.app_rules.iter_mut().enumerate() {
                            inner_card(ui, p, |ui| {
                                ui.horizontal(|ui| {
                                    modified |= toggle_switch(ui, p, &mut rule.enabled).changed();
                                    ui.label(semi(&rule.exe_name, 14.0));
                                    let (b_txt, b_col, b_bg) = match rule.action {
                                        AppRuleAction::Exclude => (t.btn_exclude_short, p.warn, p.warn_bg),
                                        AppRuleAction::UseActiveStrategy => (t.btn_dpi_short, p.ok, p.ok_bg),
                                        AppRuleAction::CustomStrategy => (t.btn_custom_short, p.accent, p.accent_bg),
                                    };
                                    pill_badge(ui, b_txt, b_col, b_bg);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if chrome_icon_button(ui, p, IconKind::Trash, true)
                                                .clicked()
                                            {
                                                remove_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    egui::ComboBox::from_id_salt(format!("app_act_{idx}"))
                                        .width(175.0)
                                        .selected_text(match rule.action {
                                            AppRuleAction::Exclude => t.act_exclude,
                                            AppRuleAction::UseActiveStrategy => t.act_base,
                                            AppRuleAction::CustomStrategy => t.act_custom,
                                        })
                                        .show_ui(ui, |ui| {
                                            modified |= ui
                                                .selectable_value(
                                                    &mut rule.action,
                                                    AppRuleAction::Exclude,
                                                    t.act_exclude,
                                                )
                                                .changed();
                                            modified |= ui
                                                .selectable_value(
                                                    &mut rule.action,
                                                    AppRuleAction::UseActiveStrategy,
                                                    t.act_base,
                                                )
                                                .changed();
                                            modified |= ui
                                                .selectable_value(
                                                    &mut rule.action,
                                                    AppRuleAction::CustomStrategy,
                                                    t.act_custom,
                                                )
                                                .changed();
                                        });

                                    if rule.action == AppRuleAction::CustomStrategy {
                                        egui::ComboBox::from_id_salt(format!("app_st_{idx}"))
                                            .width(195.0)
                                            .selected_text(rule.strategy_name.trim_end_matches(".bat"))
                                            .show_ui(ui, |ui| {
                                                for sn in &strat_names {
                                                    modified |= ui
                                                        .selectable_value(
                                                            &mut rule.strategy_name,
                                                            sn.clone(),
                                                            sn.trim_end_matches(".bat"),
                                                        )
                                                        .changed();
                                                }
                                            });
                                    }
                                });

                                if rule.action != AppRuleAction::Exclude {
                                    ui.add_space(6.0);
                                    modified |= toggle_row(
                                        ui,
                                        p,
                                        t.force_all_traffic,
                                        &mut rule.force_all_traffic,
                                    );
                                    if rule.force_all_traffic {
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new(t.tcp_ports).color(p.text_muted));
                                            modified |= ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut rule.custom_tcp_ports,
                                                    )
                                                    .desired_width(115.0),
                                                )
                                                .changed();
                                            ui.label(egui::RichText::new(t.udp_ports).color(p.text_muted));
                                            modified |= ui
                                                .add(
                                                    egui::TextEdit::singleline(
                                                        &mut rule.custom_udp_ports,
                                                    )
                                                    .desired_width(115.0),
                                                )
                                                .changed();
                                        });
                                    }
                                }
                            });
                            ui.add_space(8.0);
                        }
                    });

                if let Some(i) = remove_idx {
                    self.config.app_rules.remove(i);
                    modified = true;
                }
                if modified {
                    self.persist_config();
                }
            });

            surface_card(&mut cols[1], p, |ui| {
                ui.horizontal(|ui| {
                    ui.label(semi(t.live_processes, 15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        toggle_row(ui, p, t.active_sockets_only, &mut self.only_net_apps);
                    });
                });
                ui.add_space(8.0);
                let aw = ui.available_width();
                search_input(ui, p, &mut self.app_search, t.search_process, aw);
                ui.add_space(8.0);

                let needle = self.app_search.to_ascii_lowercase();
                let mut to_add: Option<(String, AppRuleAction, bool)> = None;

                egui::ScrollArea::vertical()
                    .id_salt("live_procs_scroll")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        for app in &snap.apps {
                            if self.only_net_apps && app.tcp_sockets == 0 && app.udp_sockets == 0 {
                                continue;
                            }
                            if !needle.is_empty()
                                && !app.exe_name.to_ascii_lowercase().contains(&needle)
                            {
                                continue;
                            }
                            egui::Frame::new()
                                .fill(p.recessed)
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            let lbl = ui.label(semi(&app.exe_name, 13.5));
                                            if !app.full_path.is_empty() {
                                                lbl.on_hover_text(&app.full_path);
                                            }
                                            let detail = if app.remote_samples.is_empty() {
                                                format!(
                                                    "TCP {} · UDP {}",
                                                    app.tcp_sockets, app.udp_sockets
                                                )
                                            } else {
                                                format!(
                                                    "TCP {} · UDP {} · {}",
                                                    app.tcp_sockets,
                                                    app.udp_sockets,
                                                    app.remote_samples.join(", ")
                                                )
                                            };
                                            ui.label(
                                                egui::RichText::new(detail)
                                                    .size(11.5)
                                                    .color(p.text_muted),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button(t.btn_exclude_short).clicked() {
                                                    to_add = Some((
                                                        app.exe_name.clone(),
                                                        AppRuleAction::Exclude,
                                                        false,
                                                    ));
                                                }
                                                if ui.small_button(t.btn_custom_short).clicked() {
                                                    to_add = Some((
                                                        app.exe_name.clone(),
                                                        AppRuleAction::CustomStrategy,
                                                        true,
                                                    ));
                                                }
                                                if ui.small_button(t.btn_dpi_short).clicked() {
                                                    to_add = Some((
                                                        app.exe_name.clone(),
                                                        AppRuleAction::UseActiveStrategy,
                                                        false,
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(5.0);
                        }
                    });

                if let Some((exe, act, force)) = to_add {
                    self.add_or_update_app_rule(&exe, act, force);
                }
            });
        });
    }

    fn render_sites_split(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(semi(t.site_split_title, 20.0));
                ui.label(egui::RichText::new(t.site_split_desc).size(12.5).color(p.text_muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(accent_btn(t.save_and_apply, p)).clicked() {
                    self.persist_config();
                    if self.status.winws_running {
                        self.action_restart_bypass();
                    } else {
                        self.set_banner(t.msg_saved.to_string(), false);
                    }
                }
                ui.toggle_value(&mut self.show_cmd_preview, t.cmd_preview);
            });
        });
        ui.add_space(10.0);

        surface_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                if toggle_row(ui, p, t.enable_site_split, &mut self.config.site_split_enabled) {
                    self.persist_config();
                }
                ui.add_space(10.0);
                if ui.add(ghost_btn(t.add_rule, p)).clicked() {
                    self.add_site_preset("Custom", "example.com", SiteRuleAction::CustomStrategy);
                }
                if ui.small_button("+ YouTube").clicked() {
                    self.add_site_preset(
                        "YouTube",
                        "youtube.com\nyoutu.be\ngooglevideo.com\nytimg.com",
                        SiteRuleAction::CustomStrategy,
                    );
                }
                if ui.small_button("+ Discord").clicked() {
                    self.add_site_preset(
                        "Discord",
                        "discord.com\ndiscord.gg\ndiscordapp.com\ndiscord.media",
                        SiteRuleAction::CustomStrategy,
                    );
                }
                if ui.small_button("+ Twitch").clicked() {
                    self.add_site_preset(
                        "Twitch",
                        "twitch.tv\nttvnw.net\njtvnw.net",
                        SiteRuleAction::CustomStrategy,
                    );
                }
                if ui.small_button("+ X / Meta").clicked() {
                    self.add_site_preset(
                        "Social",
                        "x.com\ntwitter.com\ninstagram.com\nfbcdn.net",
                        SiteRuleAction::CustomStrategy,
                    );
                }
                if ui.small_button("+ RU Direct").clicked() {
                    self.add_site_preset(
                        "RU Direct",
                        "gosuslugi.ru\nvk.com\nyandex.ru\nsberbank.ru",
                        SiteRuleAction::Exclude,
                    );
                }
            });
        });

        if self.show_cmd_preview {
            ui.add_space(8.0);
            surface_card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    ui.label(semi(t.compiled_cmd_title, 13.5));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(t.copy).clicked() {
                            ui.ctx().copy_text(self.compiled_preview.clone());
                            self.set_banner(t.msg_copied.to_string(), false);
                        }
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(88.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.compiled_preview.clone())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(ui.available_width()),
                    );
                });
            });
        }

        ui.add_space(10.0);

        let strat_names: Vec<String> = self.strategies.iter().map(|s| s.file_name.clone()).collect();
        let mut modified = false;
        let mut remove_idx: Option<usize> = None;
        let mut swap_pair: Option<(usize, usize)> = None;
        let total = self.config.site_rules.len();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, rule) in self.config.site_rules.iter_mut().enumerate() {
                surface_card(ui, p, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        modified |= toggle_switch(ui, p, &mut rule.enabled).changed();
                        modified |= ui
                            .add(egui::TextEdit::singleline(&mut rule.name).desired_width(175.0))
                            .changed();

                        egui::ComboBox::from_id_salt(format!("site_act_{idx}"))
                            .width(190.0)
                            .selected_text(match rule.action {
                                SiteRuleAction::CustomStrategy => t.act_custom,
                                SiteRuleAction::Exclude => t.act_exclude,
                                SiteRuleAction::AutoHostlist => t.act_auto_hostlist,
                            })
                            .show_ui(ui, |ui| {
                                modified |= ui
                                    .selectable_value(
                                        &mut rule.action,
                                        SiteRuleAction::CustomStrategy,
                                        t.act_custom,
                                    )
                                    .changed();
                                modified |= ui
                                    .selectable_value(
                                        &mut rule.action,
                                        SiteRuleAction::Exclude,
                                        t.act_exclude,
                                    )
                                    .changed();
                                modified |= ui
                                    .selectable_value(
                                        &mut rule.action,
                                        SiteRuleAction::AutoHostlist,
                                        t.act_auto_hostlist,
                                    )
                                    .changed();
                            });

                        if rule.action != SiteRuleAction::Exclude {
                            egui::ComboBox::from_id_salt(format!("site_st_{idx}"))
                                .width(220.0)
                                .selected_text(rule.strategy_name.trim_end_matches(".bat"))
                                .show_ui(ui, |ui| {
                                    for sn in &strat_names {
                                        modified |= ui
                                            .selectable_value(
                                                &mut rule.strategy_name,
                                                sn.clone(),
                                                sn.trim_end_matches(".bat"),
                                            )
                                            .changed();
                                    }
                                });
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if chrome_icon_button(ui, p, IconKind::Trash, true).clicked() {
                                remove_idx = Some(idx);
                            }
                            if idx + 1 < total && ui.small_button("↓").clicked() {
                                swap_pair = Some((idx, idx + 1));
                            }
                            if idx > 0 && ui.small_button("↑").clicked() {
                                swap_pair = Some((idx - 1, idx));
                            }
                        });
                    });

                    ui.add_space(10.0);
                    ui.columns(2, |c| {
                        c[0].label(egui::RichText::new(t.domains_label).size(12.0).color(p.text_muted));
                        modified |= c[0]
                            .add(
                                egui::TextEdit::multiline(&mut rule.domains)
                                    .desired_rows(3)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(c[0].available_width()),
                            )
                            .changed();

                        c[1].label(egui::RichText::new(t.ips_label).size(12.0).color(p.text_muted));
                        modified |= c[1]
                            .add(
                                egui::TextEdit::multiline(&mut rule.ips)
                                    .desired_rows(3)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(c[1].available_width()),
                            )
                            .changed();
                    });

                    if rule.action != SiteRuleAction::Exclude {
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(t.tcp_ports).color(p.text_muted));
                            modified |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut rule.tcp_ports)
                                        .desired_width(110.0),
                                )
                                .changed();
                            ui.label(egui::RichText::new(t.udp_ports).color(p.text_muted));
                            modified |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut rule.udp_ports)
                                        .desired_width(110.0),
                                )
                                .changed();
                            ui.label(egui::RichText::new(t.l7_filter).color(p.text_muted));
                            modified |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut rule.l7_filter)
                                        .hint_text("discord,stun")
                                        .desired_width(120.0),
                                )
                                .changed();
                        });
                        ui.collapsing(t.custom_desync_title, |ui| {
                            ui.label(egui::RichText::new("TCP --lua-desync:").size(12.0).color(p.text_muted));
                            modified |= ui
                                .add(
                                    egui::TextEdit::multiline(&mut rule.custom_desync_tcp)
                                        .desired_rows(2)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(ui.available_width()),
                                )
                                .changed();
                            ui.label(egui::RichText::new("UDP --lua-desync:").size(12.0).color(p.text_muted));
                            modified |= ui
                                .add(
                                    egui::TextEdit::multiline(&mut rule.custom_desync_udp)
                                        .desired_rows(2)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(ui.available_width()),
                                )
                                .changed();
                        });
                    }
                });
                ui.add_space(10.0);
            }
        });

        if let Some((a, b)) = swap_pair {
            self.config.site_rules.swap(a, b);
            modified = true;
        }
        if let Some(i) = remove_idx {
            self.config.site_rules.remove(i);
            modified = true;
        }
        if modified {
            self.persist_config();
        }
    }

    fn render_strategies(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);
        let bench_busy = *self.bench_running.lock().unwrap();
        let bench_prog = self.bench_progress.lock().map(|g| g.clone()).unwrap_or_default();
        let bench_list = self.bench_results.lock().map(|g| g.clone()).unwrap_or_default();
        let mut activate_strat: Option<String> = None;

        ui.label(semi(
            format!("{} ({})", t.strategies_title, self.strategies.len()),
            20.0,
        ));
        ui.add_space(10.0);

        surface_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(semi(t.autofinder_title, 15.0));
                if bench_busy {
                    ui.spinner();
                    ui.label(egui::RichText::new(&bench_prog).color(p.accent));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if bench_busy {
                        if ui.add(err_btn(t.autofinder_stop, p)).clicked() {
                            self.bench_cancel.store(true, Ordering::Relaxed);
                        }
                    } else {
                        if ui.add(ghost_btn(t.autofinder_all, p)).clicked() {
                            let n = self.strategies.len();
                            self.trigger_autofinder(n);
                        }
                        if ui.add(accent_btn(t.autofinder_quick, p)).clicked() {
                            self.trigger_autofinder(6);
                        }
                    }
                    if !bench_list.is_empty() && !bench_busy {
                        if ui.add(ok_btn(t.autofinder_apply_best, p)).clicked() {
                            activate_strat = Some(bench_list[0].file_name.clone());
                        }
                    }
                });
            });
            ui.label(egui::RichText::new(t.autofinder_hint).size(12.5).color(p.text_muted));

            if !bench_list.is_empty() {
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .id_salt("bench_scroll")
                    .max_height(130.0)
                    .show(ui, |ui| {
                        for (rank, r) in bench_list.iter().enumerate() {
                            egui::Frame::new()
                                .fill(p.recessed)
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(semi(format!("#{}", rank + 1), 13.0).color(p.text_muted));
                                        let (col, bg) = if r.passed == r.total {
                                            (p.ok, p.ok_bg)
                                        } else if r.passed > 0 {
                                            (p.warn, p.warn_bg)
                                        } else {
                                            (p.err, p.err_bg)
                                        };
                                        pill_badge(ui, &format!("{}/{}", r.passed, r.total), col, bg);
                                        ui.label(semi(&r.display_name, 13.5));
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button(t.btn_use).clicked() {
                                                    activate_strat = Some(r.file_name.clone());
                                                }
                                                let ms_s = if r.avg_ms >= 9999 {
                                                    "—".to_string()
                                                } else {
                                                    format!("{} ms", r.avg_ms)
                                                };
                                                ui.label(
                                                    egui::RichText::new(ms_s)
                                                        .monospace()
                                                        .color(p.text_sec),
                                                );
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
            }
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            search_input(ui, p, &mut self.strat_search, t.filter_strategies, 260.0);
            if ui.add(ghost_btn(t.reload_bat, p)).clicked() {
                self.strategies = discover_strategies(&self.root);
            }
        });
        ui.add_space(8.0);

        let needle = self.strat_search.to_ascii_lowercase();

        ui.columns(2, |cols| {
            surface_card(&mut cols[0], p, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("strats_list")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        for (idx, s) in self.strategies.iter().enumerate() {
                            if !needle.is_empty()
                                && !s.display_name.to_ascii_lowercase().contains(&needle)
                            {
                                continue;
                            }
                            let is_active =
                                s.file_name.eq_ignore_ascii_case(&self.config.active_strategy);
                            let selected = self.selected_strat_preview == idx;
                            egui::Frame::new()
                                .fill(if selected { p.hover } else { p.recessed })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if selected { p.accent } else { egui::Color32::TRANSPARENT },
                                ))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if is_active {
                                            let (dr, _) = ui.allocate_exact_size(
                                                egui::vec2(8.0, 8.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(dr.center(), 4.0, p.ok);
                                        }
                                        if ui
                                            .add(
                                                egui::Label::new(semi(&s.display_name, 13.5))
                                                    .sense(egui::Sense::click()),
                                            )
                                            .clicked()
                                        {
                                            self.selected_strat_preview = idx;
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button(t.btn_use).clicked() {
                                                    activate_strat = Some(s.file_name.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
            });

            surface_card(&mut cols[1], p, |ui| {
                if let Some(s) = self.strategies.get(self.selected_strat_preview) {
                    ui.label(semi(&s.display_name, 16.0));
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} {}",
                            s.file_name,
                            s.profiles.len(),
                            t.profiles_label
                        ))
                        .size(12.0)
                        .color(p.text_muted),
                    );
                    ui.add_space(10.0);
                    egui::ScrollArea::vertical()
                        .id_salt("strat_detail")
                        .max_height(ui.available_height())
                        .show(ui, |ui| {
                            ui.label(semi(t.tcp_recipe, 12.5).color(p.text_sec));
                            for r in &s.tcp_desync_recipe {
                                ui.label(egui::RichText::new(r).monospace().size(12.0));
                            }
                            ui.add_space(8.0);
                            ui.label(semi(t.udp_recipe, 12.5).color(p.text_sec));
                            for r in &s.udp_desync_recipe {
                                ui.label(egui::RichText::new(r).monospace().size(12.0));
                            }
                            ui.add_space(8.0);
                            ui.label(semi(t.profiles_label, 12.5).color(p.text_sec));
                            for pr in &s.profiles {
                                ui.collapsing(&pr.name, |ui| {
                                    for a in &pr.raw_args {
                                        ui.label(egui::RichText::new(a).monospace().size(11.5));
                                    }
                                });
                            }
                        });
                }
            });
        });

        if let Some(fname) = activate_strat {
            self.config.active_strategy = fname;
            self.persist_config();
            if self.status.winws_running || self.elevated {
                self.action_restart_bypass();
            } else {
                self.set_banner(self.config.active_strategy.clone(), false);
            }
        }
    }

    fn render_lists(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);

        ui.label(semi(t.lists_title, 20.0));
        ui.label(egui::RichText::new(t.lists_desc).size(12.5).color(p.text_muted));
        ui.add_space(10.0);

        let list_opts: Vec<(usize, &str)> = (0..LIST_PATHS.len())
            .map(|i| (i, t.list_names[i]))
            .collect();
        let mut sel = self.selected_list_idx;
        if segmented_control(ui, p, &mut sel, &list_opts) {
            self.load_selected_list(sel);
        }

        ui.add_space(10.0);

        surface_card(ui, p, |ui| {
            let mut entries: Vec<String> = self
                .list_buffer
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();

            ui.horizontal_wrapped(|ui| {
                ui.label(semi(LIST_PATHS[self.selected_list_idx], 14.0));
                pill_badge(
                    ui,
                    &format!("{} {}", entries.len(), t.entries_count),
                    p.accent,
                    p.accent_bg,
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save_lbl = if self.list_dirty {
                        format!("{} *", t.save)
                    } else {
                        t.save.to_string()
                    };
                    if ui.add(accent_btn(&save_lbl, p)).clicked() {
                        self.save_selected_list();
                    }
                    let updating = *self.ipset_updating.lock().unwrap();
                    if ui
                        .add_enabled(!updating, ghost_btn(t.update_ipset, p))
                        .clicked()
                    {
                        self.trigger_ipset_update();
                    }
                    if ui.add(ghost_btn(t.export_txt, p)).clicked() {
                        if let Some(fp) = rfd::FileDialog::new()
                            .add_filter("Text", &["txt"])
                            .set_file_name("list-export.txt")
                            .save_file()
                        {
                            let _ = fs::write(fp, &self.list_buffer);
                        }
                    }
                    if ui.add(ghost_btn(t.import_txt, p)).clicked() {
                        if let Some(fp) = rfd::FileDialog::new()
                            .add_filter("Text", &["txt"])
                            .pick_file()
                        {
                            if let Ok(content) = fs::read_to_string(fp) {
                                let lines: Vec<&str> = content.lines().collect();
                                self.add_entries_to_list(&lines);
                            }
                        }
                    }
                    if ui.add(ghost_btn(t.dedup_sort, p)).clicked() {
                        let set: BTreeSet<String> = self
                            .list_buffer
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect();
                        self.list_buffer = set.into_iter().collect::<Vec<_>>().join("\n") + "\n";
                        self.list_dirty = true;
                        entries = self
                            .list_buffer
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect();
                    }
                });
            });

            ui.add_space(10.0);

            ui.horizontal_wrapped(|ui| {
                let enter_add = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.list_quick_add)
                            .hint_text(t.list_add_hint)
                            .desired_width(290.0),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));

                if (ui.add(ok_btn(t.add_rule, p)).clicked() || enter_add)
                    && !self.list_quick_add.trim().is_empty()
                {
                    let raw = self.list_quick_add.clone();
                    self.list_quick_add.clear();
                    let parts: Vec<&str> = raw.split(|c| c == ',' || c == ';' || c == ' ').collect();
                    self.add_entries_to_list(&parts);
                    entries = self
                        .list_buffer
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                }

                search_input(ui, p, &mut self.list_search, t.list_search_hint, 210.0);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    segmented_control(
                        ui,
                        p,
                        &mut self.list_raw_mode,
                        &[(false, t.list_view_cards), (true, t.list_view_raw)],
                    );
                });
            });

            if self.selected_list_idx != 2 && self.selected_list_idx != 6 {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(t.list_packs_label).size(12.0).color(p.text_muted));
                    for &(pack_name, domains) in SERVICE_PACKS {
                        if ui.small_button(format!("+ {pack_name}")).clicked() {
                            self.add_entries_to_list(domains);
                            entries = self
                                .list_buffer
                                .lines()
                                .map(|l| l.trim().to_string())
                                .filter(|l| !l.is_empty())
                                .collect();
                        }
                    }
                });
            }

            ui.add_space(10.0);

            if self.list_raw_mode {
                egui::ScrollArea::vertical()
                    .id_salt("list_raw_scroll")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut self.list_buffer)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(ui.available_width())
                                    .desired_rows(22),
                            )
                            .changed()
                        {
                            self.list_dirty = true;
                        }
                    });
            } else {
                let filter = self.list_search.to_ascii_lowercase();
                let mut remove_item: Option<usize> = None;

                egui::ScrollArea::vertical()
                    .id_salt("list_structured_scroll")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        let mut shown = 0usize;
                        for (idx, item) in entries.iter().enumerate() {
                            if !filter.is_empty() && !item.to_ascii_lowercase().contains(&filter) {
                                continue;
                            }
                            shown += 1;
                            let is_comment = item.starts_with('#');
                            egui::Frame::new()
                                .fill(if shown % 2 == 0 { p.recessed } else { p.card })
                                .stroke(egui::Stroke::new(1.0_f32, p.border))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{:>3}", idx + 1))
                                                .monospace()
                                                .size(11.5)
                                                .color(p.text_muted),
                                        );
                                        ui.label(
                                            egui::RichText::new(item)
                                                .monospace()
                                                .size(13.0)
                                                .color(if is_comment {
                                                    p.text_muted
                                                } else {
                                                    p.text
                                                }),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if chrome_icon_button(ui, p, IconKind::Trash, true)
                                                    .clicked()
                                                {
                                                    remove_item = Some(idx);
                                                }
                                                if chrome_icon_button(ui, p, IconKind::Copy, false)
                                                    .clicked()
                                                {
                                                    ui.ctx().copy_text(item.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                        if shown == 0 {
                            ui.add_space(16.0);
                            ui.label(egui::RichText::new(t.empty_list_hint).color(p.text_muted));
                        }
                    });

                if let Some(rm_idx) = remove_item {
                    entries.remove(rm_idx);
                    self.list_buffer = if entries.is_empty() {
                        String::new()
                    } else {
                        entries.join("\n") + "\n"
                    };
                    self.list_dirty = true;
                }
            }
        });
    }

    fn render_diagnostics(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);
        let diag_busy = *self.diag_running.lock().unwrap();
        let test_busy = *self.test_running.lock().unwrap();

        ui.label(semi(t.diag_title, 20.0));
        ui.add_space(10.0);

        surface_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!diag_busy, accent_btn(t.run_diagnostics, p))
                    .clicked()
                {
                    self.trigger_diagnostics();
                }
                if ui
                    .add_enabled(!test_busy, ok_btn(t.run_target_tests, p))
                    .clicked()
                {
                    self.trigger_target_tests();
                }
                if ui.add(ghost_btn(t.enable_tcp_ts, p)).clicked() {
                    match enable_tcp_timestamps() {
                        Ok(_) => self.set_banner("TCP timestamps enabled".to_string(), false),
                        Err(e) => self.set_banner(e, true),
                    }
                }
                if ui.add(ghost_btn(t.clear_discord_cache, p)).clicked() {
                    let res = clear_discord_caches();
                    for line in res {
                        self.engine.push_log(line);
                    }
                    self.set_banner(t.clear_discord_cache.to_string(), false);
                }
                if ui.add(ghost_btn(t.remove_conflicts, p)).clicked() {
                    let res = remove_conflicting_bypasses();
                    for line in res {
                        self.engine.push_log(line);
                    }
                    self.set_banner(t.remove_conflicts.to_string(), false);
                }
            });
        });

        ui.add_space(12.0);

        ui.columns(2, |cols| {
            surface_card(&mut cols[0], p, |ui| {
                ui.horizontal(|ui| {
                    ui.label(semi(t.diag_sys_title, 15.0));
                    if diag_busy {
                        ui.spinner();
                    }
                });
                ui.add_space(8.0);
                let items = self.diag_results.lock().map(|g| g.clone()).unwrap_or_default();
                egui::ScrollArea::vertical()
                    .id_salt("diag_scroll")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        for item in &items {
                            let (badge, col, bg) = match item.level {
                                DiagLevel::Ok => ("OK", p.ok, p.ok_bg),
                                DiagLevel::Warn => ("WARN", p.warn, p.warn_bg),
                                DiagLevel::Error => ("ERR", p.err, p.err_bg),
                            };
                            egui::Frame::new()
                                .fill(p.recessed)
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        pill_badge(ui, badge, col, bg);
                                        ui.vertical(|ui| {
                                            ui.label(semi(&item.title, 13.5));
                                            ui.label(
                                                egui::RichText::new(&item.detail)
                                                    .size(12.0)
                                                    .color(p.text_muted),
                                            );
                                        });
                                    });
                                });
                            ui.add_space(5.0);
                        }
                    });
            });

            surface_card(&mut cols[1], p, |ui| {
                ui.horizontal(|ui| {
                    ui.label(semi(t.diag_targets_title, 15.0));
                    if test_busy {
                        ui.spinner();
                    }
                });
                ui.add_space(8.0);
                let results = self.test_results.lock().map(|g| g.clone()).unwrap_or_default();
                egui::ScrollArea::vertical()
                    .id_salt("test_scroll")
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        for r in &results {
                            let (col, bg) = if r.ok {
                                (p.ok, p.ok_bg)
                            } else {
                                (p.err, p.err_bg)
                            };
                            egui::Frame::new()
                                .fill(p.recessed)
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        pill_badge(ui, &r.status_text, col, bg);
                                        ui.label(semi(&r.name, 13.5)).on_hover_text(&r.target);
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("{} ms", r.latency_ms))
                                                        .monospace()
                                                        .color(p.text_sec),
                                                );
                                            },
                                        );
                                    });
                                });
                            ui.add_space(5.0);
                        }
                    });
            });
        });
    }

    fn render_logs(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);

        ui.horizontal(|ui| {
            ui.label(semi(t.logs_title, 20.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(ghost_btn(t.clear, p)).clicked() {
                    if let Ok(mut g) = self.engine.logs.lock() {
                        g.clear();
                    }
                }
                if ui.add(ghost_btn(t.copy_all, p)).clicked() {
                    let joined = self.engine.logs.lock().map(|g| g.join("\n")).ok();
                    if let Some(txt) = joined {
                        ui.ctx().copy_text(txt);
                        self.set_banner(t.msg_copied.to_string(), false);
                    }
                }
                search_input(ui, p, &mut self.log_filter, t.filter_logs, 230.0);
            });
        });
        ui.add_space(10.0);

        surface_card(ui, p, |ui| {
            let filter = self.log_filter.to_ascii_lowercase();
            let lines = self.engine.logs.lock().map(|g| g.clone()).unwrap_or_default();
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(ui.available_height())
                .show(ui, |ui| {
                    for line in &lines {
                        if !filter.is_empty() && !line.to_ascii_lowercase().contains(&filter) {
                            continue;
                        }
                        ui.label(egui::RichText::new(line).monospace().size(12.5).color(p.text_sec));
                    }
                });
        });
    }

    fn render_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let t = texts(self.config.language);

        egui::ScrollArea::vertical().show(ui, |ui| {
            surface_card(ui, p, |ui| {
                ui.label(semi(t.settings_title, 16.0));
                ui.add_space(12.0);
                let mut changed = false;
                changed |= toggle_row(ui, p, t.minimize_to_tray, &mut self.config.minimize_to_tray);
                ui.add_space(6.0);
                changed |= toggle_row(ui, p, t.start_minimized, &mut self.config.start_minimized);
                ui.add_space(6.0);
                changed |= toggle_row(ui, p, t.auto_start_bypass, &mut self.config.auto_start_bypass);
                ui.add_space(6.0);
                if toggle_row(ui, p, t.autostart_windows, &mut self.windows_autostart) {
                    if let Err(e) =
                        set_windows_autostart(self.windows_autostart, self.config.start_minimized)
                    {
                        self.set_banner(e, true);
                    }
                }
                ui.add_space(6.0);
                if toggle_row(ui, p, t.check_updates_flag, &mut self.check_updates) {
                    let _ = save_check_updates(&self.root, self.check_updates);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(t.tracker_interval);
                    changed |= ui
                        .add(egui::Slider::new(
                            &mut self.config.app_tracker_interval_ms,
                            200..=2000,
                        ))
                        .changed();
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("{} {}", t.zapret_dir, self.root.display()))
                        .size(12.5)
                        .color(p.text_muted),
                );
                if changed {
                    self.persist_config();
                    if self.windows_autostart {
                        let _ = set_windows_autostart(true, self.config.start_minimized);
                    }
                }
            });

            ui.add_space(12.0);

            surface_card(ui, p, |ui| {
                ui.label(semi(t.backup_title, 16.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(ghost_btn(t.export_profile, p)).clicked() {
                        if let Some(fp) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .set_file_name("zapret-profile.json")
                            .save_file()
                        {
                            if let Ok(json) = serde_json::to_string_pretty(&self.config) {
                                if fs::write(fp, json).is_ok() {
                                    self.set_banner(t.msg_saved.to_string(), false);
                                }
                            }
                        }
                    }
                    if ui.add(ghost_btn(t.import_profile, p)).clicked() {
                        if let Some(fp) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .pick_file()
                        {
                            if let Ok(raw) = fs::read_to_string(fp) {
                                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                                    self.config = cfg;
                                    self.persist_config();
                                    self.set_banner(t.msg_saved.to_string(), false);
                                }
                            }
                        }
                    }
                });
            });

            ui.add_space(12.0);

            surface_card(ui, p, |ui| {
                ui.label(semi(t.license_title, 16.0));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&self.license_text).monospace().size(12.0).color(p.text_sec));
            });

            ui.add_space(12.0);

            surface_card(ui, p, |ui| {
                ui.label(semi(t.third_party_title, 16.0));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&self.third_party_text).monospace().size(12.0).color(p.text_sec));
            });
        });
    }
}

fn localize_svc_state(raw: &str, lang: Language) -> &'static str {
    match (raw, lang) {
        ("RUNNING", Language::Ru) => "Работает",
        ("RUNNING", Language::En) => "Running",
        ("STOPPED", Language::Ru) => "Остановлена",
        ("STOPPED", Language::En) => "Stopped",
        ("STOP_PENDING", Language::Ru) => "Остановка...",
        ("STOP_PENDING", Language::En) => "Stopping...",
        ("START_PENDING", Language::Ru) => "Запуск...",
        ("START_PENDING", Language::En) => "Starting...",
        (_, Language::Ru) => "Не установлена",
        (_, Language::En) => "Not installed",
    }
}

fn normalize_domain_or_ip(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() || s.starts_with('#') {
        return s;
    }
    if let Some(rest) = s.strip_prefix("https://") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("http://") {
        s = rest.to_string();
    }
    if let Some((host, _)) = s.split_once('/') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once('?') {
        s = host.to_string();
    }
    if let Some((host, _)) = s.split_once('#') {
        s = host.to_string();
    }
    if let Some(rest) = s.strip_prefix("www.") {
        s = rest.to_string();
    }
    s.trim().to_ascii_lowercase()
}

impl eframe::App for ZapretApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_dark != self.config.dark_mode {
            apply_theme(ctx, self.config.dark_mode);
            self.applied_dark = self.config.dark_mode;
        }

        self.handle_tray_events(ctx);
        self.handle_window_resize_edges(ctx);
        self.poll_watchdog();

        if ctx.input(|i| i.viewport().close_requested())
            && self.config.minimize_to_tray
            && !self.force_exit
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.window_hidden = true;
        }

        if self.last_status_poll.elapsed() >= Duration::from_secs(2) {
            self.status = self.engine.query_status();
            self.last_status_poll = Instant::now();
            if self.status.winws_running != self.last_tray_active {
                self.tray.set_active(self.status.winws_running);
                self.last_tray_active = self.status.winws_running;
            }
        }

        let p = self.pal();
        self.render_title_bar(ctx);
        self.render_sidebar(ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.canvas)
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| match self.tab {
                Tab::Dashboard => self.render_dashboard(ui),
                Tab::AppsSplit => self.render_apps_split(ui),
                Tab::SitesSplit => self.render_sites_split(ui),
                Tab::Strategies => self.render_strategies(ui),
                Tab::Lists => self.render_lists(ui),
                Tab::Diagnostics => self.render_diagnostics(ui),
                Tab::Logs => self.render_logs(ui),
                Tab::Settings => self.render_settings(ui),
            });

        let border_painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("window_outline"),
        ));
        border_painter.rect_stroke(
            ctx.screen_rect(),
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.0_f32, p.border_strong),
            egui::StrokeKind::Inside,
        );

        ctx.request_repaint_after(Duration::from_millis(500));
    }
}
