#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_tracker;
mod config;
mod diagnostics;
mod engine;
mod i18n;
mod strategy;
mod tray;
mod ui;

use eframe::egui;
use std::path::PathBuf;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

fn enable_crisp_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn resolve_zapret_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("bin").join("winws2.exe").exists() {
                return dir.to_path_buf();
            }
            if let Some(parent) = dir.parent() {
                if parent.join("bin").join("winws2.exe").exists() {
                    return parent.to_path_buf();
                }
                if let Some(grand) = parent.parent() {
                    if grand.join("bin").join("winws2.exe").exists() {
                        return grand.to_path_buf();
                    }
                }
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn main() -> eframe::Result<()> {
    enable_crisp_dpi();

    let start_minimized_arg = std::env::args().any(|a| a == "--minimized");
    let root = resolve_zapret_root();
    let icon_rgba = tray::generate_icon_rgba(64, false);
    let icon = egui::IconData {
        rgba: icon_rgba,
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        multisampling: 0,
        viewport: egui::ViewportBuilder::default()
            .with_title("Zapret Split GUI")
            .with_decorations(false)
            .with_transparent(false)
            .with_resizable(true)
            .with_inner_size([1220.0, 780.0])
            .with_min_inner_size([960.0, 620.0])
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "Zapret Split GUI",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::app::ZapretApp::new(
                cc,
                root,
                start_minimized_arg,
            )))
        }),
    )
}
