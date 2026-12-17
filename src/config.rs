use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    Ru,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppRoutingMode {
    Blacklist,
    Whitelist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppRuleAction {
    Exclude,
    UseActiveStrategy,
    CustomStrategy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRule {
    pub id: String,
    pub enabled: bool,
    pub exe_name: String,
    pub display_name: String,
    pub action: AppRuleAction,
    pub strategy_name: String,
    pub force_all_traffic: bool,
    pub custom_tcp_ports: String,
    pub custom_udp_ports: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteRuleAction {
    CustomStrategy,
    Exclude,
    AutoHostlist,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteRule {
    pub id: String,
    pub enabled: bool,
    pub name: String,
    pub domains: String,
    pub ips: String,
    pub tcp_ports: String,
    pub udp_ports: String,
    pub l7_filter: String,
    pub action: SiteRuleAction,
    pub strategy_name: String,
    pub custom_desync_tcp: String,
    pub custom_desync_udp: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameFilterMode {
    Disabled,
    All,
    Tcp,
    Udp,
}

impl GameFilterMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::All => "all",
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "all" => Self::All,
            "tcp" => Self::Tcp,
            "udp" => Self::Udp,
            _ => Self::Disabled,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameFilterSettings {
    pub mode: GameFilterMode,
    pub tcp_range: String,
    pub udp_range: String,
}

impl Default for GameFilterSettings {
    fn default() -> Self {
        Self {
            mode: GameFilterMode::Disabled,
            tcp_range: "1024-65535".to_string(),
            udp_range: "1024-65535".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum YoutubeWsMode {
    Disabled,
    WsFake,
    WsDisorder,
    WsDisorder2,
}

impl YoutubeWsMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::WsFake => "ws-fake",
            Self::WsDisorder => "ws-disorder",
            Self::WsDisorder2 => "ws-disorder2",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ws-fake" => Self::WsFake,
            "ws-disorder" => Self::WsDisorder,
            "ws-disorder2" => Self::WsDisorder2,
            _ => Self::Disabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpsetMode {
    Loaded,
    None,
    Any,
}

impl IpsetMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Loaded => "loaded",
            Self::None => "none",
            Self::Any => "any",
        }
    }
}

fn default_watchdog_url() -> String {
    "https://www.youtube.com".to_string()
}

fn default_fallback_strategy() -> String {
    "general (FAKE TLS AUTO).bat".to_string()
}

fn default_dark_mode() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub language: Language,
    #[serde(default = "default_dark_mode")]
    pub dark_mode: bool,
    pub active_strategy: String,
    pub app_split_enabled: bool,
    pub app_routing_mode: AppRoutingMode,
    pub app_rules: Vec<AppRule>,
    pub site_split_enabled: bool,
    pub site_rules: Vec<SiteRule>,
    pub minimize_to_tray: bool,
    pub start_minimized: bool,
    pub auto_start_bypass: bool,
    pub watchdog_enabled: bool,
    pub watchdog_interval_secs: u64,
    #[serde(default = "default_watchdog_url")]
    pub watchdog_url: String,
    #[serde(default = "default_fallback_strategy")]
    pub watchdog_fallback_strategy: String,
    pub app_tracker_interval_ms: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::Ru,
            dark_mode: true,
            active_strategy: "general (ALT).bat".to_string(),
            app_split_enabled: true,
            app_routing_mode: AppRoutingMode::Blacklist,
            app_rules: vec![
                AppRule {
                    id: "app_discord".to_string(),
                    enabled: false,
                    exe_name: "Discord.exe".to_string(),
                    display_name: "Discord".to_string(),
                    action: AppRuleAction::UseActiveStrategy,
                    strategy_name: "general (ALT).bat".to_string(),
                    force_all_traffic: false,
                    custom_tcp_ports: "80,443,2053,2083,2087,2096,8443".to_string(),
                    custom_udp_ports: "443,19294-19344,50000-50100".to_string(),
                },
                AppRule {
                    id: "app_steam".to_string(),
                    enabled: false,
                    exe_name: "steam.exe".to_string(),
                    display_name: "Steam".to_string(),
                    action: AppRuleAction::Exclude,
                    strategy_name: "general.bat".to_string(),
                    force_all_traffic: false,
                    custom_tcp_ports: String::new(),
                    custom_udp_ports: String::new(),
                },
            ],
            site_split_enabled: true,
            site_rules: vec![
                SiteRule {
                    id: "site_youtube".to_string(),
                    enabled: false,
                    name: "YouTube".to_string(),
                    domains: "youtube.com\nyoutu.be\ngooglevideo.com\nytimg.com".to_string(),
                    ips: String::new(),
                    tcp_ports: "443".to_string(),
                    udp_ports: "443".to_string(),
                    l7_filter: String::new(),
                    action: SiteRuleAction::CustomStrategy,
                    strategy_name: "general (FAKE TLS AUTO).bat".to_string(),
                    custom_desync_tcp: String::new(),
                    custom_desync_udp: String::new(),
                },
                SiteRule {
                    id: "site_ru_direct".to_string(),
                    enabled: false,
                    name: "RU Direct".to_string(),
                    domains: "gosuslugi.ru\nsberbank.ru\ntbank.ru\nvk.com\nyandex.ru".to_string(),
                    ips: String::new(),
                    tcp_ports: "80,443".to_string(),
                    udp_ports: "443".to_string(),
                    l7_filter: String::new(),
                    action: SiteRuleAction::Exclude,
                    strategy_name: String::new(),
                    custom_desync_tcp: String::new(),
                    custom_desync_udp: String::new(),
                },
            ],
            minimize_to_tray: false,
            start_minimized: false,
            auto_start_bypass: false,
            watchdog_enabled: false,
            watchdog_interval_secs: 45,
            watchdog_url: default_watchdog_url(),
            watchdog_fallback_strategy: default_fallback_strategy(),
            app_tracker_interval_ms: 400,
        }
    }
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join("utils").join("zapret-gui-config.json")
}

pub fn load_config(root: &Path) -> AppConfig {
    let path = config_path(root);
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(root: &Path, cfg: &AppConfig) -> Result<(), String> {
    let path = config_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn load_game_filter(root: &Path) -> GameFilterSettings {
    let path = root.join("utils").join("game_filter.enabled");
    let mut settings = GameFilterSettings::default();
    let Ok(content) = fs::read_to_string(&path) else {
        return settings;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            match k.trim().to_ascii_lowercase().as_str() {
                "mode" => settings.mode = GameFilterMode::from_str(v),
                "tcp" if !v.trim().is_empty() => settings.tcp_range = v.trim().to_string(),
                "udp" if !v.trim().is_empty() => settings.udp_range = v.trim().to_string(),
                _ => {}
            }
        } else {
            match trimmed.to_ascii_lowercase().as_str() {
                "all" => settings.mode = GameFilterMode::All,
                "tcp" => settings.mode = GameFilterMode::Tcp,
                "udp" => settings.mode = GameFilterMode::Udp,
                _ => {}
            }
        }
    }
    settings
}

pub fn save_game_filter(root: &Path, settings: &GameFilterSettings) -> Result<(), String> {
    let path = root.join("utils").join("game_filter.enabled");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = format!(
        "mode={}\ntcp={}\nudp={}\n",
        settings.mode.as_str(),
        settings.tcp_range.trim(),
        settings.udp_range.trim()
    );
    fs::write(&path, body).map_err(|e| e.to_string())
}

pub fn load_youtube_ws(root: &Path) -> YoutubeWsMode {
    let path = root.join("utils").join("youtube_ws.enabled");
    let Ok(content) = fs::read_to_string(&path) else {
        return YoutubeWsMode::WsDisorder;
    };
    for line in content.lines() {
        if let Some((k, v)) = line.trim().split_once('=') {
            if k.trim().eq_ignore_ascii_case("mode") {
                return YoutubeWsMode::from_str(v);
            }
        }
    }
    YoutubeWsMode::Disabled
}

pub fn save_youtube_ws(root: &Path, mode: YoutubeWsMode) -> Result<(), String> {
    let path = root.join("utils").join("youtube_ws.enabled");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&path, format!("mode={}\n", mode.as_str())).map_err(|e| e.to_string())
}

pub fn load_check_updates(root: &Path) -> bool {
    root.join("utils").join("check_updates.enabled").exists()
}

pub fn save_check_updates(root: &Path, enabled: bool) -> Result<(), String> {
    let path = root.join("utils").join("check_updates.enabled");
    if enabled {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&path, "ENABLED\n").map_err(|e| e.to_string())
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

pub fn load_ipset_mode(root: &Path) -> IpsetMode {
    let path = root.join("lists").join("ipset-all.txt");
    let Ok(content) = fs::read_to_string(&path) else {
        return IpsetMode::None;
    };
    let non_empty: Vec<&str> = content
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if non_empty.is_empty() {
        IpsetMode::Any
    } else if non_empty.iter().any(|l| l.contains("203.0.113.113/32")) {
        IpsetMode::None
    } else {
        IpsetMode::Loaded
    }
}

pub fn set_ipset_mode(root: &Path, target: IpsetMode) -> Result<(), String> {
    let list_file = root.join("lists").join("ipset-all.txt");
    let backup_file = root.join("lists").join("ipset-all.txt.backup");
    let current = load_ipset_mode(root);
    if current == target {
        return Ok(());
    }
    if current == IpsetMode::Loaded && list_file.exists() {
        fs::copy(&list_file, &backup_file).map_err(|e| e.to_string())?;
    }
    match target {
        IpsetMode::None => fs::write(&list_file, "203.0.113.113/32\n").map_err(|e| e.to_string()),
        IpsetMode::Any => fs::write(&list_file, "").map_err(|e| e.to_string()),
        IpsetMode::Loaded => {
            if backup_file.exists() {
                fs::copy(&backup_file, &list_file).map_err(|e| e.to_string())?;
                Ok(())
            } else {
                Err("No ipset-all.txt.backup found".to_string())
            }
        }
    }
}

pub fn ensure_user_lists(root: &Path) {
    let lists = root.join("lists");
    let _ = fs::create_dir_all(&lists);
    let ipset_ex = lists.join("ipset-exclude-user.txt");
    if !ipset_ex.exists() {
        let _ = fs::write(&ipset_ex, "203.0.113.113/32\n");
    }
    let gen_user = lists.join("list-general-user.txt");
    if !gen_user.exists() {
        let _ = fs::write(&gen_user, "domain.example.abc\n");
    }
    let ex_user = lists.join("list-exclude-user.txt");
    if !ex_user.exists() {
        let _ = fs::write(&ex_user, "domain.example.abc\n");
    }
}

pub fn is_windows_autostart_enabled() -> bool {
    crate::engine::run_hidden(
        "reg",
        &[
            "query",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "/v",
            "ZapretSplitGUI",
        ],
    )
    .map(|s| s.contains("ZapretSplitGUI"))
    .unwrap_or(false)
}

pub fn set_windows_autostart(enabled: bool, minimized: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let val = if minimized {
            format!("\"{}\" --minimized", exe.display())
        } else {
            format!("\"{}\"", exe.display())
        };
        crate::engine::run_hidden(
            "reg",
            &[
                "add",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "/v",
                "ZapretSplitGUI",
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ],
        )?;
    } else {
        let _ = crate::engine::run_hidden(
            "reg",
            &[
                "delete",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "/v",
                "ZapretSplitGUI",
                "/f",
            ],
        );
    }
    Ok(())
}
