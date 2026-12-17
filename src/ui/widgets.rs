use crate::ui::theme::{semi, Palette};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Home,
    Apps,
    Globe,
    Bolt,
    List,
    Pulse,
    Terminal,
    Settings,
    Power,
    Shield,
    Sun,
    Moon,
    Minimize,
    Maximize,
    Close,
    Search,
    Trash,
    Copy,
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let st = Stroke::new(1.6_f32, color);
    let thin = Stroke::new(1.4_f32, color);

    match kind {
        IconKind::Home => {
            let roof = [
                Pos2::new(c.x - s * 0.78, c.y - s * 0.05),
                Pos2::new(c.x, c.y - s * 0.75),
                Pos2::new(c.x + s * 0.78, c.y - s * 0.05),
            ];
            painter.line_segment([roof[0], roof[1]], st);
            painter.line_segment([roof[1], roof[2]], st);
            let body = Rect::from_min_max(
                Pos2::new(c.x - s * 0.54, c.y - s * 0.12),
                Pos2::new(c.x + s * 0.54, c.y + s * 0.72),
            );
            painter.line_segment([body.left_top(), body.left_bottom()], st);
            painter.line_segment([body.left_bottom(), body.right_bottom()], st);
            painter.line_segment([body.right_bottom(), body.right_top()], st);
        }
        IconKind::Apps => {
            let g = s * 0.14;
            let b = s * 0.56;
            for (dx, dy) in [(-b - g, -b - g), (g, -b - g), (-b - g, g), (g, g)] {
                let r = Rect::from_min_size(Pos2::new(c.x + dx, c.y + dy), Vec2::splat(b));
                painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            }
        }
        IconKind::Globe => {
            let r = s * 0.74;
            painter.circle_stroke(c, r, thin);
            painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)], thin);
            painter.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)], thin);
            let inner = Rect::from_center_size(c, Vec2::new(r * 0.85, r * 2.0));
            painter.rect_stroke(inner, CornerRadius::same((r * 0.42) as u8), thin, egui::StrokeKind::Inside);
        }
        IconKind::Bolt => {
            let pts = [
                Pos2::new(c.x + s * 0.1, c.y - s * 0.78),
                Pos2::new(c.x - s * 0.52, c.y + s * 0.08),
                Pos2::new(c.x + s * 0.04, c.y + s * 0.08),
                Pos2::new(c.x - s * 0.12, c.y + s * 0.78),
                Pos2::new(c.x + s * 0.52, c.y - s * 0.08),
                Pos2::new(c.x - s * 0.04, c.y - s * 0.08),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], thin);
            }
        }
        IconKind::List => {
            for dy in [-s * 0.5, 0.0, s * 0.5] {
                painter.circle_filled(Pos2::new(c.x - s * 0.62, c.y + dy), 1.4, color);
                painter.line_segment(
                    [Pos2::new(c.x - s * 0.28, c.y + dy), Pos2::new(c.x + s * 0.72, c.y + dy)],
                    st,
                );
            }
        }
        IconKind::Pulse => {
            let pts = [
                Pos2::new(c.x - s * 0.8, c.y + s * 0.05),
                Pos2::new(c.x - s * 0.38, c.y + s * 0.05),
                Pos2::new(c.x - s * 0.14, c.y - s * 0.65),
                Pos2::new(c.x + s * 0.16, c.y + s * 0.62),
                Pos2::new(c.x + s * 0.42, c.y + s * 0.05),
                Pos2::new(c.x + s * 0.8, c.y + s * 0.05),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], st);
            }
        }
        IconKind::Terminal => {
            let box_r = Rect::from_center_size(c, Vec2::new(s * 1.56, s * 1.32));
            painter.rect_stroke(box_r, CornerRadius::same(3), thin, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x - s * 0.42, c.y - s * 0.24), Pos2::new(c.x - s * 0.14, c.y)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(c.x - s * 0.14, c.y), Pos2::new(c.x - s * 0.42, c.y + s * 0.24)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(c.x + s * 0.05, c.y + s * 0.24), Pos2::new(c.x + s * 0.46, c.y + s * 0.24)],
                thin,
            );
        }
        IconKind::Settings => {
            painter.circle_stroke(c, s * 0.34, thin);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::PI / 3.0;
                let p1 = Pos2::new(c.x + a.cos() * s * 0.46, c.y + a.sin() * s * 0.46);
                let p2 = Pos2::new(c.x + a.cos() * s * 0.74, c.y + a.sin() * s * 0.74);
                painter.line_segment([p1, p2], st);
            }
        }
        IconKind::Power => {
            let r = s * 0.72;
            let segments = 24;
            let start_a = -std::f32::consts::FRAC_PI_2 + 0.55;
            let end_a = 3.0 * std::f32::consts::FRAC_PI_2 - 0.55;
            let mut prev = Pos2::new(c.x + start_a.cos() * r, c.y + start_a.sin() * r);
            for i in 1..=segments {
                let t = i as f32 / segments as f32;
                let a = start_a + (end_a - start_a) * t;
                let cur = Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r);
                painter.line_segment([prev, cur], Stroke::new(2.2_f32, color));
                prev = cur;
            }
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 1.05), Pos2::new(c.x, c.y - r * 0.1)],
                Stroke::new(2.2_f32, color),
            );
        }
        IconKind::Shield => {
            let pts = [
                Pos2::new(c.x, c.y - s * 0.8),
                Pos2::new(c.x + s * 0.65, c.y - s * 0.48),
                Pos2::new(c.x + s * 0.55, c.y + s * 0.25),
                Pos2::new(c.x, c.y + s * 0.8),
                Pos2::new(c.x - s * 0.55, c.y + s * 0.25),
                Pos2::new(c.x - s * 0.65, c.y - s * 0.48),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], thin);
            }
        }
        IconKind::Sun => {
            painter.circle_stroke(c, s * 0.36, thin);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = Pos2::new(c.x + a.cos() * s * 0.56, c.y + a.sin() * s * 0.56);
                let p2 = Pos2::new(c.x + a.cos() * s * 0.78, c.y + a.sin() * s * 0.78);
                painter.line_segment([p1, p2], thin);
            }
        }
        IconKind::Moon => {
            painter.circle_stroke(c, s * 0.62, thin);
            painter.circle_filled(
                Pos2::new(c.x + s * 0.28, c.y - s * 0.22),
                s * 0.46,
                Color32::from_rgb(12, 12, 15),
            );
        }
        IconKind::Minimize => {
            painter.line_segment(
                [Pos2::new(c.x - s * 0.55, c.y), Pos2::new(c.x + s * 0.55, c.y)],
                thin,
            );
        }
        IconKind::Maximize => {
            let r = Rect::from_center_size(c, Vec2::splat(s * 1.05));
            painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
        }
        IconKind::Close => {
            let d = s * 0.52;
            painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], thin);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], thin);
        }
        IconKind::Search => {
            let sc = Pos2::new(c.x - s * 0.14, c.y - s * 0.14);
            painter.circle_stroke(sc, s * 0.46, thin);
            painter.line_segment(
                [Pos2::new(sc.x + s * 0.34, sc.y + s * 0.34), Pos2::new(c.x + s * 0.68, c.y + s * 0.68)],
                st,
            );
        }
        IconKind::Trash => {
            painter.line_segment(
                [Pos2::new(c.x - s * 0.58, c.y - s * 0.45), Pos2::new(c.x + s * 0.58, c.y - s * 0.45)],
                thin,
            );
            let r = Rect::from_min_max(
                Pos2::new(c.x - s * 0.44, c.y - s * 0.42),
                Pos2::new(c.x + s * 0.44, c.y + s * 0.68),
            );
            painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
        }
        IconKind::Copy => {
            let r1 = Rect::from_min_size(Pos2::new(c.x - s * 0.55, c.y - s * 0.55), Vec2::splat(s * 0.85));
            let r2 = Rect::from_min_size(Pos2::new(c.x - s * 0.25, c.y - s * 0.25), Vec2::splat(s * 0.85));
            painter.rect_stroke(r1, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            painter.rect_stroke(r2, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
        }
    }
}

pub fn surface_card(ui: &mut Ui, p: Palette, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub fn inner_card(ui: &mut Ui, p: Palette, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(p.recessed)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub fn toggle_switch(ui: &mut Ui, p: Palette, on: &mut bool) -> Response {
    let desired = Vec2::new(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let how_on = ui.ctx().animate_bool_responsive(resp.id, *on);
    let radius = rect.height() * 0.5;
    let bg = if *on {
        p.accent
    } else if resp.hovered() {
        p.border_strong
    } else {
        p.border
    };
    ui.painter().rect_filled(rect, CornerRadius::same(radius as u8), bg);
    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), radius - 3.0, Color32::WHITE);
    resp
}

pub fn toggle_row(ui: &mut Ui, p: Palette, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        if toggle_switch(ui, p, value).changed() {
            changed = true;
        }
        let lbl = ui.add(
            egui::Label::new(egui::RichText::new(label).size(13.5).color(p.text))
                .sense(Sense::click()),
        );
        if lbl.clicked() {
            *value = !*value;
            changed = true;
        }
    });
    changed
}

pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: Palette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(p.recessed)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(val, label) in options {
                    let active = *current == val;
                    let galley = ui.painter().layout_no_wrap(
                        label.to_string(),
                        FontId::new(12.5, FontFamily::Name("semi".into())),
                        if active { Color32::WHITE } else { p.text_sec },
                    );
                    let size = Vec2::new(galley.size().x + 18.0, 26.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let bg = if active {
                        p.accent
                    } else if resp.hovered() {
                        p.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(6), bg);
                    }
                    let txt_pos = Pos2::new(
                        (rect.center().x - galley.size().x * 0.5).round(),
                        (rect.center().y - galley.size().y * 0.5).round(),
                    );
                    let txt_col = if active {
                        Color32::WHITE
                    } else if resp.hovered() {
                        p.text
                    } else {
                        p.text_sec
                    };
                    ui.painter().galley(txt_pos, galley, txt_col);
                    if resp.clicked() && !active {
                        *current = val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub fn pill_badge(ui: &mut Ui, label: &str, color: Color32, bg: Color32) {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::new(11.5, FontFamily::Name("semi".into())),
        color,
    );
    let size = Vec2::new(galley.size().x + 16.0, 24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(12),
        bg,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 100)),
        egui::StrokeKind::Inside,
    );
    let pos = Pos2::new(
        (rect.left() + 8.0).round(),
        (rect.center().y - galley.size().y * 0.5).round(),
    );
    ui.painter().galley(pos, galley, color);
}

pub fn hero_power_button(ui: &mut Ui, p: Palette, active: bool) -> Response {
    let size = Vec2::splat(64.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let c = rect.center();
    let hovered = resp.hovered();

    if active {
        ui.painter().circle_filled(
            c,
            32.0,
            Color32::from_rgba_unmultiplied(p.ok.r(), p.ok.g(), p.ok.b(), if hovered { 55 } else { 36 }),
        );
        ui.painter().circle_filled(c, 25.0, p.ok);
        paint_icon(
            ui.painter(),
            Rect::from_center_size(c, Vec2::splat(26.0)),
            IconKind::Power,
            Color32::WHITE,
        );
    } else {
        let ring = if hovered { p.accent } else { p.border_strong };
        ui.painter().circle(
            c,
            30.0,
            if hovered { p.hover } else { p.recessed },
            Stroke::new(1.8_f32, ring),
        );
        paint_icon(
            ui.painter(),
            Rect::from_center_size(c, Vec2::splat(26.0)),
            IconKind::Power,
            if hovered { p.text } else { p.text_sec },
        );
    }
    resp
}

pub fn chrome_icon_button(ui: &mut Ui, p: Palette, kind: IconKind, danger: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    let bg = if hovered {
        if danger { p.err } else { p.hover }
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    }
    let ic_col = if hovered && danger {
        Color32::WHITE
    } else if hovered {
        p.text
    } else {
        p.text_sec
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(13.0)),
        kind,
        ic_col,
    );
    resp
}

pub fn nav_item(
    ui: &mut Ui,
    p: Palette,
    icon: IconKind,
    label: &str,
    selected: bool,
    badge: Option<usize>,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    let hovered = resp.hovered();

    let bg = if selected {
        p.recessed
    } else if hovered {
        Color32::from_rgba_unmultiplied(p.hover.r(), p.hover.g(), p.hover.b(), 150)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            bg,
            if selected {
                Stroke::new(1.0_f32, p.border)
            } else {
                Stroke::NONE
            },
            egui::StrokeKind::Inside,
        );
    }

    if selected {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 3.0, rect.top() + 9.0),
            Vec2::new(3.0, rect.height() - 18.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), p.accent);
    }

    let ic_col = if selected {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.text_muted
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(rect.left() + 22.0, rect.center().y), Vec2::splat(15.0)),
        icon,
        ic_col,
    );

    let txt_col = if selected || hovered { p.text } else { p.text_sec };
    ui.painter().text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(13.5, FontFamily::Name("semi".into())),
        txt_col,
    );

    if let Some(n) = badge {
        if n > 0 {
            let txt = n.to_string();
            let galley = ui.painter().layout_no_wrap(
                txt,
                FontId::new(11.0, FontFamily::Name("semi".into())),
                p.text_sec,
            );
            let b_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 18.0, rect.center().y),
                Vec2::new((galley.size().x + 12.0).max(20.0), 18.0),
            );
            ui.painter()
                .rect_filled(b_rect, CornerRadius::same(9), p.hover);
            ui.painter().galley(
                Pos2::new(
                    (b_rect.center().x - galley.size().x * 0.5).round(),
                    (b_rect.center().y - galley.size().y * 0.5).round(),
                ),
                galley,
                p.text_sec,
            );
        }
    }

    resp.clicked()
}

pub fn accent_btn(label: &str, p: Palette) -> egui::Button<'_> {
    egui::Button::new(semi(label, 13.0).color(Color32::WHITE))
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
}

pub fn ok_btn(label: &str, p: Palette) -> egui::Button<'_> {
    egui::Button::new(semi(label, 13.0).color(Color32::WHITE))
        .fill(p.ok)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
}

pub fn err_btn(label: &str, p: Palette) -> egui::Button<'_> {
    egui::Button::new(semi(label, 13.0).color(Color32::WHITE))
        .fill(p.err)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
}

pub fn ghost_btn(label: &str, p: Palette) -> egui::Button<'_> {
    egui::Button::new(semi(label, 13.0).color(p.text))
        .fill(p.recessed)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(8))
}

pub fn search_input(ui: &mut Ui, p: Palette, value: &mut String, hint: &str, width: f32) -> Response {
    let mut inner_resp: Option<Response> = None;
    egui::Frame::new()
        .fill(p.recessed)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(80.0));
            ui.horizontal(|ui| {
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ic_r, IconKind::Search, p.text_muted);
                let r = ui.add(
                    egui::TextEdit::singleline(value)
                        .frame(false)
                        .hint_text(hint)
                        .desired_width(ui.available_width()),
                );
                inner_resp = Some(r);
            });
        });
    inner_resp.unwrap()
}
