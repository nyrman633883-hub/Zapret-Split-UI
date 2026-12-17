use crate::config::{AppRoutingMode, AppRule, AppRuleAction};
use crate::engine::sanitize_slug;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDP6TABLE_OWNER_PID,
    MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Debug, Clone)]
pub struct LiveAppInfo {
    pub exe_name: String,
    pub full_path: String,
    pub pids: Vec<u32>,
    pub tcp_sockets: usize,
    pub udp_sockets: usize,
    pub remote_samples: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TrackerSnapshot {
    pub apps: Vec<LiveAppInfo>,
    pub active_mapped_tcp: usize,
    pub active_mapped_udp: usize,
    pub total_sockets: usize,
}

#[derive(Debug, Clone)]
pub struct TrackerConfig {
    pub enabled: bool,
    pub routing_mode: AppRoutingMode,
    pub rules: Vec<AppRule>,
    pub interval_ms: u64,
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_w: Vec<u16> = exe
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let verb_w: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_w.as_ptr(),
            exe_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) > 32 {
        Ok(())
    } else {
        Err(format!("UAC elevation declined or failed (code {})", res as isize))
    }
}

pub fn spawn_tracker(
    root: std::path::PathBuf,
    shared_cfg: Arc<Mutex<TrackerConfig>>,
    shared_snap: Arc<Mutex<TrackerSnapshot>>,
) {
    thread::spawn(move || {
        let mut last_written = String::new();
        let mut path_cache: HashMap<u32, (String, String)> = HashMap::new();

        loop {
            let cfg = shared_cfg.lock().map(|g| g.clone()).unwrap_or(TrackerConfig {
                enabled: false,
                routing_mode: AppRoutingMode::Blacklist,
                rules: Vec::new(),
                interval_ms: 500,
            });

            let snap = collect_snapshot_and_write(
                &root,
                &cfg,
                &mut path_cache,
                &mut last_written,
            );

            if let Ok(mut guard) = shared_snap.lock() {
                *guard = snap;
            }

            let sleep_ms = cfg.interval_ms.clamp(200, 3000);
            thread::sleep(Duration::from_millis(sleep_ms));
        }
    });
}

fn collect_snapshot_and_write(
    root: &Path,
    cfg: &TrackerConfig,
    path_cache: &mut HashMap<u32, (String, String)>,
    last_written: &mut String,
) -> TrackerSnapshot {
    let pid_names = snapshot_process_names();
    let tcp_rows = collect_tcp_sockets();
    let udp_rows = collect_udp_sockets();

    let mut alive_pids: HashSet<u32> = HashSet::new();
    for (pid, _) in &pid_names {
        alive_pids.insert(*pid);
    }
    path_cache.retain(|pid, _| alive_pids.contains(pid));

    let mut rule_by_exe: HashMap<String, &AppRule> = HashMap::new();
    for r in &cfg.rules {
        if r.enabled && !r.exe_name.trim().is_empty() {
            rule_by_exe.insert(r.exe_name.trim().to_ascii_lowercase(), r);
        }
    }

    let mut app_map: BTreeMap<String, LiveAppInfo> = BTreeMap::new();
    let mut tcp_routes: BTreeMap<u16, String> = BTreeMap::new();
    let mut udp_routes: BTreeMap<u16, String> = BTreeMap::new();

    for (pid, local_port, remote_str) in &tcp_rows {
        let (exe_name, full_path) = resolve_pid(*pid, &pid_names, path_cache);
        if exe_name.is_empty() {
            continue;
        }
        let key = exe_name.to_ascii_lowercase();
        let entry = app_map.entry(key.clone()).or_insert_with(|| LiveAppInfo {
            exe_name: exe_name.clone(),
            full_path: full_path.clone(),
            pids: Vec::new(),
            tcp_sockets: 0,
            udp_sockets: 0,
            remote_samples: Vec::new(),
        });
        if !entry.pids.contains(pid) {
            entry.pids.push(*pid);
        }
        entry.tcp_sockets += 1;
        if !remote_str.is_empty()
            && entry.remote_samples.len() < 4
            && !entry.remote_samples.contains(remote_str)
        {
            entry.remote_samples.push(remote_str.clone());
        }

        if cfg.enabled {
            if let Some(rule) = rule_by_exe.get(&key) {
                if let Some(tag) = rule_tag(rule) {
                    tcp_routes.insert(*local_port, tag);
                }
            }
        }
    }

    for (pid, local_port) in &udp_rows {
        let (exe_name, full_path) = resolve_pid(*pid, &pid_names, path_cache);
        if exe_name.is_empty() {
            continue;
        }
        let key = exe_name.to_ascii_lowercase();
        let entry = app_map.entry(key.clone()).or_insert_with(|| LiveAppInfo {
            exe_name: exe_name.clone(),
            full_path: full_path.clone(),
            pids: Vec::new(),
            tcp_sockets: 0,
            udp_sockets: 0,
            remote_samples: Vec::new(),
        });
        if !entry.pids.contains(pid) {
            entry.pids.push(*pid);
        }
        entry.udp_sockets += 1;

        if cfg.enabled {
            if let Some(rule) = rule_by_exe.get(&key) {
                if let Some(tag) = rule_tag(rule) {
                    udp_routes.insert(*local_port, tag);
                }
            }
        }
    }

    for (pid, name) in &pid_names {
        let key = name.to_ascii_lowercase();
        if !app_map.contains_key(&key) {
            let full_path = query_full_path(*pid).unwrap_or_default();
            app_map.insert(
                key,
                LiveAppInfo {
                    exe_name: name.clone(),
                    full_path,
                    pids: vec![*pid],
                    tcp_sockets: 0,
                    udp_sockets: 0,
                    remote_samples: Vec::new(),
                },
            );
        }
    }

    let mut map_body = String::new();
    let mode_str = match (cfg.enabled, cfg.routing_mode) {
        (false, _) => "blacklist",
        (true, AppRoutingMode::Blacklist) => "blacklist",
        (true, AppRoutingMode::Whitelist) => "whitelist",
    };
    map_body.push_str(&format!("MODE={mode_str}\n"));
    for (p, tag) in &tcp_routes {
        map_body.push_str(&format!("T:{p}={tag}\n"));
    }
    for (p, tag) in &udp_routes {
        map_body.push_str(&format!("U:{p}={tag}\n"));
    }

    if map_body != *last_written {
        let utils_dir = root.join("utils");
        let _ = fs::create_dir_all(&utils_dir);
        let tmp = utils_dir.join("app_routes.map.tmp");
        let dst = utils_dir.join("app_routes.map");
        if fs::write(&tmp, &map_body).is_ok() {
            if fs::rename(&tmp, &dst).is_err() {
                let _ = fs::write(&dst, &map_body);
                let _ = fs::remove_file(&tmp);
            }
            *last_written = map_body;
        }
    }

    let mut apps: Vec<LiveAppInfo> = app_map.into_values().collect();
    apps.sort_by(|a, b| {
        let ac = a.tcp_sockets + a.udp_sockets;
        let bc = b.tcp_sockets + b.udp_sockets;
        bc.cmp(&ac)
            .then_with(|| a.exe_name.to_ascii_lowercase().cmp(&b.exe_name.to_ascii_lowercase()))
    });

    TrackerSnapshot {
        apps,
        active_mapped_tcp: tcp_routes.len(),
        active_mapped_udp: udp_routes.len(),
        total_sockets: tcp_rows.len() + udp_rows.len(),
    }
}

fn rule_tag(rule: &AppRule) -> Option<String> {
    match rule.action {
        AppRuleAction::Exclude => Some("exclude".to_string()),
        AppRuleAction::UseActiveStrategy => {
            if rule.force_all_traffic {
                Some(format!("force:{}", sanitize_slug(&rule.id)))
            } else {
                Some("default".to_string())
            }
        }
        AppRuleAction::CustomStrategy => Some(format!("custom:{}", sanitize_slug(&rule.id))),
    }
}

fn resolve_pid(
    pid: u32,
    pid_names: &HashMap<u32, String>,
    cache: &mut HashMap<u32, (String, String)>,
) -> (String, String) {
    if pid == 0 {
        return (String::new(), String::new());
    }
    if let Some(cached) = cache.get(&pid) {
        return cached.clone();
    }
    let full = query_full_path(pid).unwrap_or_default();
    let name = if let Some(n) = pid_names.get(&pid) {
        n.clone()
    } else if !full.is_empty() {
        Path::new(&full)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let pair = (name, full);
    cache.insert(pid, pair.clone());
    pair
}

fn query_full_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok != 0 && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

fn snapshot_process_names() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return map;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if !name.is_empty() {
                    map.insert(entry.th32ProcessID, name);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    map
}

fn collect_tcp_sockets() -> Vec<(u32, u16, String)> {
    let mut out = Vec::new();
    unsafe {
        let mut size: u32 = 0;
        let _ = GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize + 4096];
            let mut buf_size = buf.len() as u32;
            let res = GetExtendedTcpTable(
                buf.as_mut_ptr() as *mut _,
                &mut buf_size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if res == 0 {
                let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let count = table.dwNumEntries as usize;
                let rows_ptr = table.table.as_ptr();
                let max_fit = (buf.len().saturating_sub(4)) / std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
                for i in 0..count.min(max_fit) {
                    let row = &*rows_ptr.add(i);
                    let lport = u16::from_be(row.dwLocalPort as u16);
                    let rport = u16::from_be(row.dwRemotePort as u16);
                    let rip = Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes());
                    let remote = if rport > 0 && !rip.is_unspecified() && !rip.is_loopback() {
                        format!("{rip}:{rport}")
                    } else {
                        String::new()
                    };
                    if lport > 0 {
                        out.push((row.dwOwningPid, lport, remote));
                    }
                }
            }
        }

        let mut size6: u32 = 0;
        let r6 = GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size6,
            0,
            AF_INET6 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if (r6 == ERROR_INSUFFICIENT_BUFFER || r6 == 0) && size6 > 0 {
            let mut buf = vec![0u8; size6 as usize + 4096];
            let mut buf_size = buf.len() as u32;
            let res = GetExtendedTcpTable(
                buf.as_mut_ptr() as *mut _,
                &mut buf_size,
                0,
                AF_INET6 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if res == 0 {
                let table = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                let count = table.dwNumEntries as usize;
                let rows_ptr = table.table.as_ptr();
                let max_fit = (buf.len().saturating_sub(4)) / std::mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
                for i in 0..count.min(max_fit) {
                    let row = &*rows_ptr.add(i);
                    let lport = u16::from_be(row.dwLocalPort as u16);
                    let rport = u16::from_be(row.dwRemotePort as u16);
                    let rip = Ipv6Addr::from(row.ucRemoteAddr);
                    let remote = if rport > 0 && !rip.is_unspecified() && !rip.is_loopback() {
                        format!("[{rip}]:{rport}")
                    } else {
                        String::new()
                    };
                    if lport > 0 {
                        out.push((row.dwOwningPid, lport, remote));
                    }
                }
            }
        }
    }
    out
}

fn collect_udp_sockets() -> Vec<(u32, u16)> {
    let mut out = Vec::new();
    unsafe {
        let mut size: u32 = 0;
        let _ = GetExtendedUdpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize + 4096];
            let mut buf_size = buf.len() as u32;
            let res = GetExtendedUdpTable(
                buf.as_mut_ptr() as *mut _,
                &mut buf_size,
                0,
                AF_INET as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
            if res == 0 {
                let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
                let count = table.dwNumEntries as usize;
                let rows_ptr = table.table.as_ptr();
                let max_fit = (buf.len().saturating_sub(4)) / std::mem::size_of::<MIB_UDPROW_OWNER_PID>();
                for i in 0..count.min(max_fit) {
                    let row = &*rows_ptr.add(i);
                    let lport = u16::from_be(row.dwLocalPort as u16);
                    if lport > 0 {
                        out.push((row.dwOwningPid, lport));
                    }
                }
            }
        }

        let mut size6: u32 = 0;
        let r6 = GetExtendedUdpTable(
            std::ptr::null_mut(),
            &mut size6,
            0,
            AF_INET6 as u32,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if (r6 == ERROR_INSUFFICIENT_BUFFER || r6 == 0) && size6 > 0 {
            let mut buf = vec![0u8; size6 as usize + 4096];
            let mut buf_size = buf.len() as u32;
            let res = GetExtendedUdpTable(
                buf.as_mut_ptr() as *mut _,
                &mut buf_size,
                0,
                AF_INET6 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
            if res == 0 {
                let table = &*(buf.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID);
                let count = table.dwNumEntries as usize;
                let rows_ptr = table.table.as_ptr();
                let max_fit = (buf.len().saturating_sub(4)) / std::mem::size_of::<MIB_UDP6ROW_OWNER_PID>();
                for i in 0..count.min(max_fit) {
                    let row = &*rows_ptr.add(i);
                    let lport = u16::from_be(row.dwLocalPort as u16);
                    if lport > 0 {
                        out.push((row.dwOwningPid, lport));
                    }
                }
            }
        }
    }
    out
}
