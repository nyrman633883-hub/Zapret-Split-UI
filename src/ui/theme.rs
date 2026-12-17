use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Style,
    TextStyle, Visuals,
};
use std::fs;
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub chrome: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub recessed: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_sec: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_bg: Color32,
    pub ok: Color32,
    pub ok_bg: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub err: Color32,
    pub err_bg: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            canvas: Color32::from_rgb(9, 9, 11),
            chrome: Color32::from_rgb(12, 12, 15),
            sidebar: Color32::from_rgb(12, 12, 15),
            card: Color32::from_rgb(18, 18, 22),
            recessed: Color32::from_rgb(24, 24, 30),
            hover: Color32::from_rgb(32, 32, 40),
            border: Color32::from_rgb(34, 34, 42),
            border_strong: Color32::from_rgb(52, 52, 64),
            text: Color32::from_rgb(248, 248, 250),
            text_sec: Color32::from_rgb(168, 168, 179),
            text_muted: Color32::from_rgb(113, 113, 126),
            accent: Color32::from_rgb(59, 130, 246),
            accent_bg: Color32::from_rgba_unmultiplied(59, 130, 246, 28),
            ok: Color32::from_rgb(16, 185, 129),
            ok_bg: Color32::from_rgba_unmultiplied(16, 185, 129, 26),
            warn: Color32::from_rgb(245, 158, 11),
            warn_bg: Color32::from_rgba_unmultiplied(245, 158, 11, 24),
            err: Color32::from_rgb(239, 68, 68),
            err_bg: Color32::from_rgba_unmultiplied(239, 68, 68, 24),
        }
    } else {
        Palette {
            canvas: Color32::from_rgb(244, 244, 246),
            chrome: Color32::from_rgb(255, 255, 255),
            sidebar: Color32::from_rgb(250, 250, 251),
            card: Color32::from_rgb(255, 255, 255),
            recessed: Color32::from_rgb(238, 238, 242),
            hover: Color32::from_rgb(228, 228, 234),
            border: Color32::from_rgb(224, 224, 230),
            border_strong: Color32::from_rgb(198, 198, 208),
            text: Color32::from_rgb(15, 15, 20),
            text_sec: Color32::from_rgb(82, 82, 92),
            text_muted: Color32::from_rgb(130, 130, 144),
            accent: Color32::from_rgb(37, 99, 235),
            accent_bg: Color32::from_rgba_unmultiplied(37, 99, 235, 22),
            ok: Color32::from_rgb(5, 150, 105),
            ok_bg: Color32::from_rgba_unmultiplied(5, 150, 105, 22),
            warn: Color32::from_rgb(217, 119, 6),
            warn_bg: Color32::from_rgba_unmultiplied(217, 119, 6, 22),
            err: Color32::from_rgb(220, 38, 38),
            err_bg: Color32::from_rgba_unmultiplied(220, 38, 38, 20),
        }
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    for path in [
        "C:\\Windows\\Fonts\\seguisb.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
    ] {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("ui_semi".to_owned(), Arc::new(FontData::from_owned(bytes)));
            break;
        }
    }

    for path in [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\tahoma.ttf",
    ] {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("ui_reg".to_owned(), Arc::new(FontData::from_owned(bytes)));
            break;
        }
    }

    for path in [
        "C:\\Windows\\Fonts\\CascadiaMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
    ] {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("ui_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
            break;
        }
    }

    if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
        if fonts.font_data.contains_key("ui_reg") {
            fam.insert(0, "ui_reg".to_owned());
        }
    }

    if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
        if fonts.font_data.contains_key("ui_mono") {
            fam.insert(0, "ui_mono".to_owned());
        }
    }

    if fonts.font_data.contains_key("ui_semi") {
        fonts.families.insert(
            FontFamily::Name("semi".into()),
            vec!["ui_semi".to_owned(), "ui_reg".to_owned()],
        );
    }

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    ctx.tessellation_options_mut(|opts| {
        opts.feathering = false;
        opts.round_text_to_pixels = true;
    });

    let mut style = Style::default();
    let mut visuals = if dark { Visuals::dark() } else { Visuals::light() };

    visuals.window_fill = p.card;
    visuals.panel_fill = p.canvas;
    visuals.faint_bg_color = p.card;
    visuals.extreme_bg_color = p.recessed;
    visuals.code_bg_color = p.recessed;

    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.recessed;
    visuals.widgets.inactive.weak_bg_fill = p.recessed;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.hover;
    visuals.widgets.hovered.weak_bg_fill = p.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = p.accent_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.accent;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 35 }),
    };

    style.visuals = visuals;
    style.text_styles = [
        (TextStyle::Heading, FontId::new(20.0, FontFamily::Name("semi".into()))),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        (TextStyle::Button, FontId::new(13.0, FontFamily::Name("semi".into()))),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(12);
    style.spacing.interact_size = egui::vec2(36.0, 30.0);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 5.0,
        handle_min_length: 28.0,
        bar_inner_margin: 3.0,
        bar_outer_margin: 2.0,
        ..egui::style::ScrollStyle::solid()
    };

    ctx.set_style(style);
}

pub fn semi(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, FontFamily::Name("semi".into())))
}
