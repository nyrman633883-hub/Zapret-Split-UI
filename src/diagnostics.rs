use crate::app_tracker::is_elevated;
use crate::config::{AppConfig, GameFilterSettings, Language, YoutubeWsMode};
use crate::engine::{query_sc_state, run_hidden, ZapretEngine};
use crate::strategy::StrategyInfo;
use std::fs;
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagLevel {
    Ok,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct DiagItem {
    pub title: String,
    pub level: DiagLevel,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct TargetEntry {
    pub name: String,
    pub value: String,
    pub is_ping_only: bool,
}

#[derive(Debug, Clone)]
pub struct TargetResult {
    pub name: String,
    pub target: String,
    pub ok: bool,
    pub status_text: String,
    pub latency_ms: u64,
}

#[derive(Debug, Clone)]
pub struct StrategyBenchResult {
    pub file_name: String,
    pub display_name: String,
    pub passed: usize,
    pub total: usize,
    pub avg_ms: u64,
}

pub fn probe_url(url: &str) -> (bool, u64) {
    let start = Instant::now();
    match run_hidden(
        "curl.exe",
        &[
            "-sS",
            "-o",
            "NUL",
            "--connect-timeout",
            "3",
            "--max-time",
            "5",
            "-w",
            "%{http_code}",
            url,
        ],
    ) {
        Ok(out) => {
            let code: u16 = out.trim().parse().unwrap_or(0);
            (code > 0, start.elapsed().as_millis() as u64)
        }
        Err(_) => (false, start.elapsed().as_millis() as u64),
    }
}

pub fn run_strategy_autofinder(
    root: &Path,
    base_cfg: &AppConfig,
    strategies: &[StrategyInfo],
    game_filter: &GameFilterSettings,
    youtube_ws: YoutubeWsMode,
    max_count: usize,
    cancel: Arc<AtomicBool>,
    out: Arc<Mutex<Vec<StrategyBenchResult>>>,
    progress: Arc<Mutex<String>>,
) {
    let probe_urls = [
        "https://discord.com",
        "https://www.youtube.com",
        "https://redirector.googlevideo.com",
        "https://www.cloudflare.com",
    ];

    let dummy_logs = Arc::new(Mutex::new(Vec::new()));
    let engine = ZapretEngine::new(root.to_path_buf(), dummy_logs);

    let list: Vec<StrategyInfo> = strategies.iter().take(max_count).cloned().collect();
    let total_strats = list.len();
    let bin_dir = root.join("bin");
    let exe = bin_dir.join("winws2.exe");

    for (idx, strat) in list.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(mut p) = progress.lock() {
            *p = format!("{}/{} · {}", idx + 1, total_strats, strat.display_name);
        }

        let _ = run_hidden("taskkill", &["/IM", "winws2.exe", "/F"]);
        thread::sleep(Duration::from_millis(250));

        let mut test_cfg = base_cfg.clone();
        test_cfg.active_strategy = strat.file_name.clone();

        let Ok(compiled) = engine.compile_launch(&test_cfg, strategies, game_filter, youtube_ws)
        else {
            continue;
        };

        let child = Command::new(&exe)
            .current_dir(&bin_dir)
            .args(&compiled.args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        let mut child_proc = match child {
            Ok(c) => c,
            Err(_) => continue,
        };

        thread::sleep(Duration::from_millis(900));

        let mut handles = Vec::new();
        for url in probe_urls {
            let u = url.to_string();
            handles.push(thread::spawn(move || probe_url(&u)));
        }

        let mut passed = 0usize;
        let mut lat_sum = 0u64;
        for h in handles {
            if let Ok((ok, ms)) = h.join() {
                if ok {
                    passed += 1;
                    lat_sum += ms;
                }
            }
        }

        let _ = child_proc.kill();
        let _ = child_proc.wait();
        let _ = run_hidden("taskkill", &["/IM", "winws2.exe", "/F"]);

        let avg_ms = if passed > 0 {
            lat_sum / passed as u64
        } else {
            9999
        };

        if let Ok(mut g) = out.lock() {
            g.push(StrategyBenchResult {
                file_name: strat.file_name.clone(),
                display_name: strat.display_name.clone(),
                passed,
                total: probe_urls.len(),
                avg_ms,
            });
            g.sort_by(|a, b| b.passed.cmp(&a.passed).then_with(|| a.avg_ms.cmp(&b.avg_ms)));
        }
    }

    if let Ok(mut p) = progress.lock() {
        p.clear();
    }
}

pub fn run_system_diagnostics(root: &Path, lang: Language) -> Vec<DiagItem> {
    let ru = lang == Language::Ru;
    let mut items = Vec::new();

    if is_elevated() {
        items.push(DiagItem {
            title: if ru { "Права администратора" } else { "Administrator Privileges" }.to_string(),
            level: DiagLevel::Ok,
            detail: if ru {
                "Запущено с правами администратора (WinDivert и службы доступны)"
            } else {
                "Running elevated (WinDivert & Service control ready)"
            }
            .to_string(),
        });
    } else {
        items.push(DiagItem {
            title: if ru { "Права администратора" } else { "Administrator Privileges" }.to_string(),
            level: DiagLevel::Error,
            detail: if ru {
                "Нет прав администратора — перезапустите GUI от имени администратора"
            } else {
                "Not elevated — relaunch as Administrator to start winws2 / services"
            }
            .to_string(),
        });
    }

    let bfe = query_sc_state("BFE");
    items.push(DiagItem {
        title: if ru {
            "Служба фильтрации (BFE)"
        } else {
            "Base Filtering Engine (BFE)"
        }
        .to_string(),
        level: if bfe == "RUNNING" {
            DiagLevel::Ok
        } else {
            DiagLevel::Error
        },
        detail: if ru {
            format!("Состояние: {bfe}")
        } else {
            format!("State: {bfe}")
        },
    });

    let tcp_out = run_hidden("netsh", &["interface", "tcp", "show", "global"]).unwrap_or_default();
    let ts_ok = tcp_out.lines().any(|l| {
        let low = l.to_ascii_lowercase();
        low.contains("timestamp") && low.contains("enabled")
    });
    items.push(DiagItem {
        title: "TCP Timestamps".to_string(),
        level: if ts_ok { DiagLevel::Ok } else { DiagLevel::Warn },
        detail: if ts_ok {
            if ru { "Включены" } else { "Enabled" }.to_string()
        } else if ru {
            "Отключены (нужны для многих стратегий Zapret)".to_string()
        } else {
            "Disabled (required for many Zapret fooling strategies)".to_string()
        },
    });

    let proxy_out = run_hidden(
        "reg",
        &[
            "query",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings",
            "/v",
            "ProxyEnable",
        ],
    )
    .unwrap_or_default();
    let proxy_enabled = proxy_out.contains("0x1");
    items.push(DiagItem {
        title: if ru {
            "Системный прокси Windows"
        } else {
            "Windows System Proxy"
        }
        .to_string(),
        level: if proxy_enabled {
            DiagLevel::Warn
        } else {
            DiagLevel::Ok
        },
        detail: if proxy_enabled {
            if ru {
                "Включён системный прокси — убедитесь, что он не мешает обходу"
            } else {
                "System proxy is enabled — ensure it does not conflict"
            }
            .to_string()
        } else if ru {
            "Системный прокси не активен".to_string()
        } else {
            "No system proxy active".to_string()
        },
    });

    let winws_exists = root.join("bin").join("winws2.exe").exists();
    let driver_exists = root.join("bin").join("WinDivert64.sys").exists();
    items.push(DiagItem {
        title: if ru {
            "Файлы ядра (winws2.exe и WinDivert64.sys)"
        } else {
            "Core Binaries (winws2.exe & WinDivert64.sys)"
        }
        .to_string(),
        level: if winws_exists && driver_exists {
            DiagLevel::Ok
        } else {
            DiagLevel::Error
        },
        detail: format!("winws2.exe={winws_exists}, WinDivert64.sys={driver_exists}"),
    });

    let path_str = root.to_string_lossy().to_string();
    let has_cyrillic = path_str.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    items.push(DiagItem {
        title: if ru {
            "Кодировка пути установки"
        } else {
            "Install Path Encoding"
        }
        .to_string(),
        level: if has_cyrillic {
            DiagLevel::Warn
        } else {
            DiagLevel::Ok
        },
        detail: if has_cyrillic {
            if ru {
                format!("Путь содержит кириллицу: {path_str}")
            } else {
                format!("Contains Cyrillic characters: {path_str}")
            }
        } else {
            path_str.clone()
        },
    });

    let onedrive = std::env::var("OneDrive").unwrap_or_default();
    let in_onedrive = !onedrive.is_empty()
        && path_str
            .to_ascii_lowercase()
            .starts_with(&onedrive.to_ascii_lowercase());
    items.push(DiagItem {
        title: if ru {
            "Проверка папки OneDrive"
        } else {
            "OneDrive Folder Check"
        }
        .to_string(),
        level: if in_onedrive {
            DiagLevel::Error
        } else {
            DiagLevel::Ok
        },
        detail: if in_onedrive {
            if ru {
                "Папка внутри OneDrive — лучше перенести в C:\\zapret"
            } else {
                "Inside OneDrive folder — move to C:\\zapret if WinDivert fails"
            }
            .to_string()
        } else if ru {
            "Не находится в OneDrive".to_string()
        } else {
            "Not in OneDrive".to_string()
        },
    });

    let task_out = run_hidden("tasklist", &["/NH"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let adguard = task_out.contains("adguardsvc.exe");
    items.push(DiagItem {
        title: if ru { "Конфликт AdGuard" } else { "AdGuard Conflict" }.to_string(),
        level: if adguard { DiagLevel::Warn } else { DiagLevel::Ok },
        detail: if adguard {
            if ru {
                "Обнаружен AdguardSvc.exe (может мешать Discord)"
            } else {
                "AdguardSvc.exe detected (may interfere with Discord)"
            }
            .to_string()
        } else if ru {
            "Не обнаружен".to_string()
        } else {
            "Not detected".to_string()
        },
    });

    let sc_all = run_hidden("sc", &["query", "state=", "all"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut bad_svcs = Vec::new();
    for needle in [
        "killer",
        "tracsrvwrapper",
        "epwd",
        "smartbyte",
        "goodbyedpi",
        "discordfix_zapret",
        "winws1",
    ] {
        if sc_all.contains(needle) {
            bad_svcs.push(needle);
        }
    }
    items.push(DiagItem {
        title: if ru {
            "Конфликтные службы обхода / сети"
        } else {
            "Conflicting Network / Bypass Services"
        }
        .to_string(),
        level: if bad_svcs.is_empty() {
            DiagLevel::Ok
        } else {
            DiagLevel::Warn
        },
        detail: if bad_svcs.is_empty() {
            if ru {
                "Конфликтных служб не найдено"
            } else {
                "No conflicting services found"
            }
            .to_string()
        } else if ru {
            format!("Найдены: {}", bad_svcs.join(", "))
        } else {
            format!("Found: {}", bad_svcs.join(", "))
        },
    });

    let vpn_found = sc_all.contains("vpn") || sc_all.contains("happservice");
    items.push(DiagItem {
        title: if ru { "VPN-службы" } else { "VPN Services" }.to_string(),
        level: if vpn_found {
            DiagLevel::Warn
        } else {
            DiagLevel::Ok
        },
        detail: if vpn_found {
            if ru {
                "Найдены VPN-службы — убедитесь, что TUN не конфликтует с WinDivert"
            } else {
                "VPN service present — ensure TUN does not collide with WinDivert"
            }
            .to_string()
        } else if ru {
            "Конфликтных VPN-служб не обнаружено".to_string()
        } else {
            "No conflicting VPN service detected".to_string()
        },
    });

    let hosts_path = Path::new("C:\\Windows\\System32\\drivers\\etc\\hosts");
    let hosts_yt = fs::read_to_string(hosts_path)
        .map(|s| {
            s.lines().any(|l| {
                let t = l.trim().to_ascii_lowercase();
                !t.starts_with('#') && (t.contains("youtube.com") || t.contains("youtu.be"))
            })
        })
        .unwrap_or(false);
    items.push(DiagItem {
        title: if ru { "Файл hosts" } else { "System Hosts File" }.to_string(),
        level: if hosts_yt { DiagLevel::Warn } else { DiagLevel::Ok },
        detail: if hosts_yt {
            if ru {
                "Содержит активные записи youtube.com / youtu.be"
            } else {
                "Contains active youtube.com / youtu.be entries"
            }
            .to_string()
        } else if ru {
            "Конфликтных записей YouTube нет".to_string()
        } else {
            "No conflicting YouTube entries".to_string()
        },
    });

    items
}

pub fn clear_discord_caches() -> Vec<String> {
    let mut log = Vec::new();
    let Ok(appdata) = std::env::var("APPDATA") else {
        return vec!["APPDATA env not set".to_string()];
    };
    let variants = [
        ("Discord.exe", "discord"),
        ("DiscordPTB.exe", "discordptb"),
        ("DiscordCanary.exe", "discordcanary"),
        ("DiscordDevelopment.exe", "discorddevelopment"),
    ];

    for (proc_name, folder) in variants {
        let base = Path::new(&appdata).join(folder);
        if !base.exists() {
            continue;
        }
        let _ = run_hidden("taskkill", &["/IM", proc_name, "/F"]);
        for sub in ["Cache", "Code Cache", "GPUCache"] {
            let p = base.join(sub);
            if p.exists() {
                match fs::remove_dir_all(&p) {
                    Ok(_) => log.push(format!("Removed {}", p.display())),
                    Err(e) => log.push(format!("Failed {}: {e}", p.display())),
                }
            }
        }
    }
    if log.is_empty() {
        log.push("No Discord installations found in %APPDATA%".to_string());
    }
    log
}

pub fn remove_conflicting_bypasses() -> Vec<String> {
    let mut log = Vec::new();
    for svc in ["GoodbyeDPI", "discordfix_zapret", "winws1", "winws2"] {
        let st = query_sc_state(svc);
        if st != "NOT_INSTALLED" {
            let _ = run_hidden("net", &["stop", svc]);
            let _ = run_hidden("sc", &["delete", svc]);
            log.push(format!("Stopped & deleted service: {svc}"));
        }
    }
    if log.is_empty() {
        log.push("No conflicting bypass services were installed".to_string());
    }
    log
}

pub fn parse_targets_file(root: &Path) -> Vec<TargetEntry> {
    let path = root.join("utils").join("targets.txt");
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in content.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            let val = v.trim().trim_matches('"').to_string();
            let is_ping = val.starts_with("PING:");
            out.push(TargetEntry {
                name: k.trim().to_string(),
                value: val,
                is_ping_only: is_ping,
            });
        }
    }
    out
}

pub fn test_target(entry: &TargetEntry) -> TargetResult {
    let start = Instant::now();
    if entry.is_ping_only {
        let host = entry.value.trim_start_matches("PING:").trim();
        let addr = format!("{host}:53");
        match addr
            .parse()
            .ok()
            .and_then(|sa| TcpStream::connect_timeout(&sa, Duration::from_secs(3)).ok())
        {
            Some(_) => TargetResult {
                name: entry.name.clone(),
                target: host.to_string(),
                ok: true,
                status_text: "TCP/53 OK".to_string(),
                latency_ms: start.elapsed().as_millis() as u64,
            },
            None => TargetResult {
                name: entry.name.clone(),
                target: host.to_string(),
                ok: false,
                status_text: "TIMEOUT".to_string(),
                latency_ms: start.elapsed().as_millis() as u64,
            },
        }
    } else {
        match run_hidden(
            "curl.exe",
            &[
                "-sS",
                "-o",
                "NUL",
                "--connect-timeout",
                "4",
                "--max-time",
                "6",
                "-w",
                "%{http_code}",
                &entry.value,
            ],
        ) {
            Ok(out) => {
                let code: u16 = out.trim().parse().unwrap_or(0);
                if code > 0 {
                    TargetResult {
                        name: entry.name.clone(),
                        target: entry.value.clone(),
                        ok: true,
                        status_text: format!("HTTP {code}"),
                        latency_ms: start.elapsed().as_millis() as u64,
                    }
                } else {
                    TargetResult {
                        name: entry.name.clone(),
                        target: entry.value.clone(),
                        ok: false,
                        status_text: "TLS / NET FAIL".to_string(),
                        latency_ms: start.elapsed().as_millis() as u64,
                    }
                }
            }
            Err(_) => TargetResult {
                name: entry.name.clone(),
                target: entry.value.clone(),
                ok: false,
                status_text: "CURL ERR".to_string(),
                latency_ms: start.elapsed().as_millis() as u64,
            },
        }
    }
}
