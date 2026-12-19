//! Giao diện: bảng màu sáng/tối, font, khoảng cách, bo góc.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals,
    epaint::text::{FontInsert, FontPriority, InsertFontFamily},
};

/// Màu dùng riêng trong app (ngoài các màu chuẩn của egui).
#[derive(Clone, Copy)]
pub struct Palette {
    pub accent: Color32,
    pub accent_soft: Color32,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub row_hover: Color32,
    pub row_selected: Color32,
    pub tab_inactive: Color32,
    pub folder: Color32,
    pub danger: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            accent: Color32::from_rgb(76, 154, 255),
            accent_soft: Color32::from_rgba_unmultiplied(76, 154, 255, 40),
            bg: Color32::from_rgb(24, 26, 31),
            surface: Color32::from_rgb(32, 34, 40),
            surface_alt: Color32::from_rgb(38, 41, 48),
            border: Color32::from_rgb(52, 56, 66),
            text: Color32::from_rgb(226, 229, 235),
            text_weak: Color32::from_rgb(140, 147, 160),
            row_hover: Color32::from_rgb(42, 46, 55),
            row_selected: Color32::from_rgb(36, 64, 104),
            tab_inactive: Color32::from_rgb(28, 30, 36),
            folder: Color32::from_rgb(242, 190, 66),
            danger: Color32::from_rgb(240, 96, 96),
        }
    } else {
        Palette {
            accent: Color32::from_rgb(20, 108, 230),
            accent_soft: Color32::from_rgba_unmultiplied(20, 108, 230, 32),
            bg: Color32::from_rgb(238, 240, 244),
            surface: Color32::from_rgb(255, 255, 255),
            surface_alt: Color32::from_rgb(247, 248, 250),
            border: Color32::from_rgb(214, 218, 226),
            text: Color32::from_rgb(30, 33, 40),
            text_weak: Color32::from_rgb(110, 116, 128),
            row_hover: Color32::from_rgb(238, 242, 249),
            row_selected: Color32::from_rgb(208, 226, 252),
            tab_inactive: Color32::from_rgb(228, 231, 237),
            folder: Color32::from_rgb(232, 168, 32),
            danger: Color32::from_rgb(208, 48, 48),
        }
    }
}

/// Lấy bảng màu theo chế độ sáng/tối hiện tại của `ui`.
pub fn current(ui: &egui::Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r6 = CornerRadius::same(6);

    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = if dark {
        Color32::from_rgb(20, 22, 26)
    } else {
        Color32::WHITE
    };
    v.faint_bg_color = p.surface_alt;
    v.text_edit_bg_color = Some(if dark {
        Color32::from_rgb(22, 24, 29)
    } else {
        Color32::from_rgb(243, 245, 248)
    });
    v.hyperlink_color = p.accent;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.row_selected;
    v.selection.stroke = Stroke::new(1.0, p.accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r6;

    w.inactive.bg_fill = p.surface_alt;
    w.inactive.weak_bg_fill = p.surface_alt;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r6;

    w.hovered.bg_fill = p.row_hover;
    w.hovered.weak_bg_fill = p.row_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.border);
    w.hovered.fg_stroke = Stroke::new(1.5, p.text);
    w.hovered.corner_radius = r6;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.5, p.text);
    w.active.corner_radius = r6;
    w.active.expansion = 0.0;

    w.open = w.active;

    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (
                TextStyle::Small,
                FontId::new(11.5, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(18.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.indent = 16.0;
    });
}

/// Dùng font hệ thống đẹp hơn làm font chính nếu có (Segoe UI trên Windows).
/// Font mặc định của egui vẫn giữ làm dự phòng.
pub fn install_fonts(ctx: &egui::Context) {
    const CANDIDATES: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    if let Some(bytes) = CANDIDATES.iter().find_map(|p| std::fs::read(p).ok()) {
        ctx.add_font(FontInsert::new(
            "ui-font",
            FontData::from_owned(bytes),
            vec![InsertFontFamily {
                family: FontFamily::Proportional,
                priority: FontPriority::Highest,
            }],
        ));
    }
    // Ký hiệu dự phòng (mũi tên, hình học...) cho những ký tự font chính không có.
    const SYMBOLS: &[&str] = &[
        "C:\\Windows\\Fonts\\seguisym.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Apple Symbols.ttf",
    ];
    if let Some(bytes) = SYMBOLS.iter().find_map(|p| std::fs::read(p).ok()) {
        ctx.add_font(FontInsert::new(
            "ui-symbols",
            FontData::from_owned(bytes),
            vec![InsertFontFamily {
                family: FontFamily::Proportional,
                priority: FontPriority::Lowest,
            }],
        ));
    }
}
