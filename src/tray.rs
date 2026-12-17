use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayCommand {
    Show,
    ToggleBypass,
    Quit,
}

pub struct TrayController {
    _tray: Option<TrayIcon>,
    id_show: MenuId,
    id_toggle: MenuId,
    id_quit: MenuId,
}

impl TrayController {
    pub fn new() -> Self {
        let menu = Menu::new();
        let show_item = MenuItem::new("Open / Открыть Zapret Split", true, None);
        let toggle_item = MenuItem::new("Start / Stop Bypass", true, None);
        let quit_item = MenuItem::new("Exit / Выход", true, None);

        let id_show = show_item.id().clone();
        let id_toggle = toggle_item.id().clone();
        let id_quit = quit_item.id().clone();

        let _ = menu.append(&show_item);
        let _ = menu.append(&toggle_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);

        let icon = build_tray_icon(false);
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Zapret Split GUI")
            .with_icon(icon)
            .build()
            .ok();

        Self {
            _tray: tray,
            id_show,
            id_toggle,
            id_quit,
        }
    }

    pub fn set_active(&self, active: bool) {
        if let Some(tray) = &self._tray {
            let _ = tray.set_icon(Some(build_tray_icon(active)));
            let tip = if active {
                "Zapret Split GUI — Active"
            } else {
                "Zapret Split GUI — Stopped"
            };
            let _ = tray.set_tooltip(Some(tip));
        }
    }

    pub fn poll(&self) -> Option<TrayCommand> {
        if let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.id_show {
                return Some(TrayCommand::Show);
            }
            if event.id == self.id_toggle {
                return Some(TrayCommand::ToggleBypass);
            }
            if event.id == self.id_quit {
                return Some(TrayCommand::Quit);
            }
        }
        if let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                event,
                TrayIconEvent::DoubleClick { .. } | TrayIconEvent::Click { .. }
            ) {
                return Some(TrayCommand::Show);
            }
        }
        None
    }
}

pub fn generate_icon_rgba(size: u32, active: bool) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let samples = 4;
    let inv_total = 1.0_f32 / (samples * samples) as f32;

    let (bg_r, bg_g, bg_b) = if active {
        (16.0_f32, 185.0_f32, 129.0_f32)
    } else {
        (59.0_f32, 130.0_f32, 246.0_f32)
    };

    for y in 0..size {
        for x in 0..size {
            let mut r_acc = 0.0_f32;
            let mut g_acc = 0.0_f32;
            let mut b_acc = 0.0_f32;
            let mut a_acc = 0.0_f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let fx = (x as f32 + (sx as f32 + 0.5) / samples as f32) / size as f32 * 2.0 - 1.0;
                    let fy = (y as f32 + (sy as f32 + 0.5) / samples as f32) / size as f32 * 2.0 - 1.0;

                    let qx = fx.abs() - 0.58;
                    let qy = fy.abs() - 0.58;
                    let rounded_box = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 0.30;

                    if rounded_box <= 0.0 {
                        let top_bar = fy >= -0.44 && fy <= -0.25 && fx >= -0.40 && fx <= 0.40;
                        let bot_bar = fy >= 0.25 && fy <= 0.44 && fx >= -0.40 && fx <= 0.40;
                        let diag = (fx + fy * 0.96).abs() <= 0.145 && fy >= -0.34 && fy <= 0.34;
                        if top_bar || bot_bar || diag {
                            r_acc += 250.0;
                            g_acc += 252.0;
                            b_acc += 255.0;
                            a_acc += 255.0;
                        } else {
                            let grad = (1.0 - (fy + 1.0) * 0.12).clamp(0.82, 1.08);
                            r_acc += (bg_r * grad).min(255.0);
                            g_acc += (bg_g * grad).min(255.0);
                            b_acc += (bg_b * grad).min(255.0);
                            a_acc += 255.0;
                        }
                    }
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            data[idx] = (r_acc * inv_total).round() as u8;
            data[idx + 1] = (g_acc * inv_total).round() as u8;
            data[idx + 2] = (b_acc * inv_total).round() as u8;
            data[idx + 3] = (a_acc * inv_total).round() as u8;
        }
    }
    data
}

fn build_tray_icon(active: bool) -> Icon {
    let rgba = generate_icon_rgba(32, active);
    Icon::from_rgba(rgba, 32, 32).expect("valid icon rgba")
}
