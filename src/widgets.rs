//! Các widget vẽ tay: icon file/thư mục, dòng điều hướng, thanh tab, breadcrumb, nút phím chức năng.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2,
    text::LayoutJob,
};

use crate::fs_util;
use crate::theme::{self, Palette};

// ------------------------------------------------------------------ icon

#[derive(Clone, Copy)]
pub enum Icon<'a> {
    Folder,
    /// Thư mục đã ghim: icon thư mục kèm chấm màu nhấn.
    Pinned,
    Drive,
    Star,
    /// File, kèm phần mở rộng để chọn màu.
    File(&'a str),
}

/// Màu theo nhóm loại file.
pub fn file_color(ext: &str) -> Color32 {
    let rgb = match ext {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tif" | "tiff"
        | "heic" => (168, 112, 240),
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" => (236, 84, 130),
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" => (40, 190, 170),
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" => (232, 140, 48),
        "doc" | "docx" | "odt" | "rtf" => (60, 130, 240),
        "xls" | "xlsx" | "csv" | "ods" => (40, 170, 90),
        "ppt" | "pptx" | "odp" => (232, 100, 60),
        "pdf" => (226, 64, 64),
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "hpp" | "cs" | "java"
        | "go" | "kt" | "html" | "css" | "json" | "toml" | "yaml" | "yml" | "xml" | "sh"
        | "ps1" | "sql" => (56, 182, 220),
        "exe" | "msi" | "bat" | "cmd" | "dll" | "appimage" | "deb" => (120, 132, 156),
        _ => (150, 158, 172),
    };
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon<'_>, p: &Palette) {
    let c = rect.center();
    match icon {
        Icon::Folder => {
            let w = rect.width() * 0.92;
            let h = rect.height() * 0.72;
            let body = Rect::from_center_size(c + Vec2::new(0.0, h * 0.06), Vec2::new(w, h));
            let tab = Rect::from_min_size(
                body.left_top() - Vec2::new(0.0, h * 0.14),
                Vec2::new(w * 0.42, h * 0.3),
            );
            let back = p.folder.linear_multiply(0.75);
            painter.rect_filled(tab, CornerRadius::same(2), back);
            painter.rect_filled(body, CornerRadius::same(2), p.folder);
            // viền trên sáng nhẹ cho có chiều sâu
            painter.line_segment(
                [
                    body.left_top() + Vec2::new(1.5, 1.0),
                    body.right_top() + Vec2::new(-1.5, 1.0),
                ],
                Stroke::new(1.0, Color32::from_white_alpha(70)),
            );
        }
        Icon::Pinned => {
            paint_icon(painter, rect, Icon::Folder, p);
            let dot = rect.right_bottom() - Vec2::new(3.0, 3.0);
            painter.circle_filled(dot, 4.0, p.bg);
            painter.circle_filled(dot, 3.0, p.accent);
        }
        Icon::Drive => {
            let r = Rect::from_center_size(c, Vec2::new(rect.width() * 0.95, rect.height() * 0.5));
            painter.rect_filled(r, CornerRadius::same(3), p.text_weak);
            painter.circle_filled(
                Pos2::new(r.right() - 4.0, r.center().y),
                1.6,
                Color32::from_rgb(90, 220, 120),
            );
        }
        Icon::Star => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "★",
                FontId::proportional(rect.height() * 0.95),
                p.accent,
            );
        }
        Icon::File(ext) => {
            let color = file_color(ext);
            let h = rect.height() * 0.95;
            let w = h * 0.76;
            let r = Rect::from_center_size(c, Vec2::new(w, h));
            let fold = w * 0.36;
            let pts = vec![
                r.left_top(),
                Pos2::new(r.right() - fold, r.top()),
                Pos2::new(r.right(), r.top() + fold),
                r.right_bottom(),
                r.left_bottom(),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.add(Shape::convex_polygon(
                vec![
                    Pos2::new(r.right() - fold, r.top()),
                    Pos2::new(r.right(), r.top() + fold),
                    Pos2::new(r.right() - fold, r.top() + fold),
                ],
                Color32::from_white_alpha(110),
                Stroke::NONE,
            ));
        }
    }
}

/// Icon đứng riêng trong layout (chiếm một ô vuông).
pub fn icon(ui: &mut egui::Ui, icon: Icon<'_>, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, &theme::current(ui));
}

// ------------------------------------------------------------------ dòng điều hướng

/// Một dòng có icon + chữ, chiếm hết chiều ngang, nền đổi màu khi rê chuột / được chọn.
pub fn nav_row(ui: &mut egui::Ui, icon: Icon<'_>, text: &str, selected: bool) -> Response {
    let p = theme::current(ui);
    let h = 26.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, CornerRadius::same(6), p.accent_soft);
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(6), p.row_hover);
        }
        let icon_rect =
            Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 5.0), Vec2::splat(16.0));
        paint_icon(painter, icon_rect, icon, &p);
        let color = if selected { p.accent } else { p.text };
        let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(14.0), color);
        let pos = Pos2::new(
            icon_rect.right() + 8.0,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.with_clip_rect(rect).galley(pos, galley, color);
    }
    resp
}

// ------------------------------------------------------------------ thanh tab

pub struct TabStripOutput {
    pub activate: Option<usize>,
    pub close: Option<usize>,
    pub new_tab: bool,
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

/// Thanh tab kiểu trình duyệt. `titles` là (tên tab, đường dẫn đầy đủ để hiện tooltip).
pub fn tab_strip(
    ui: &mut egui::Ui,
    titles: &[(String, String)],
    active: usize,
    pane_active: bool,
) -> TabStripOutput {
    let p = theme::current(ui);
    let mut out = TabStripOutput {
        activate: None,
        close: None,
        new_tab: false,
    };
    let h = 34.0;
    let can_close = titles.len() > 1;

    egui::ScrollArea::horizontal()
        .id_salt("tab-strip")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_space(6.0);
                for (i, (title, full)) in titles.iter().enumerate() {
                    let is_active = i == active;
                    let font = FontId::proportional(13.5);
                    let text_color = if is_active { p.text } else { p.text_weak };
                    let galley = ui
                        .painter()
                        .layout_no_wrap(shorten(title, 26), font, text_color);
                    let close_w = if can_close { 20.0 } else { 0.0 };
                    let w = 12.0 + 16.0 + 8.0 + galley.size().x + 8.0 + close_w + 6.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                    let tab_rect = Rect::from_min_max(rect.min + Vec2::new(0.0, 5.0), rect.max);

                    let close_rect = Rect::from_center_size(
                        Pos2::new(tab_rect.right() - 6.0 - close_w / 2.0, tab_rect.center().y),
                        Vec2::splat(18.0),
                    );
                    let close_resp = can_close
                        .then(|| ui.interact(close_rect, resp.id.with("close"), Sense::click()));

                    let painter = ui.painter();
                    let radius = CornerRadius {
                        nw: 8,
                        ne: 8,
                        sw: 0,
                        se: 0,
                    };
                    if is_active {
                        painter.rect_filled(tab_rect, radius, p.surface);
                        if pane_active {
                            let line = Rect::from_min_size(
                                tab_rect.left_top() + Vec2::new(8.0, 0.0),
                                Vec2::new(tab_rect.width() - 16.0, 2.0),
                            );
                            painter.rect_filled(line, CornerRadius::same(1), p.accent);
                        }
                    } else if resp.hovered() {
                        painter.rect_filled(tab_rect, radius, p.row_hover);
                    }
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(tab_rect.left() + 12.0, tab_rect.center().y - 8.0),
                        Vec2::splat(16.0),
                    );
                    paint_icon(painter, icon_rect, Icon::Folder, &p);
                    let text_pos = Pos2::new(
                        icon_rect.right() + 8.0,
                        tab_rect.center().y - galley.size().y / 2.0,
                    );
                    painter.galley(text_pos, galley, text_color);

                    if let Some(cr) = &close_resp {
                        if is_active || resp.hovered() || cr.hovered() {
                            if cr.hovered() {
                                painter.circle_filled(close_rect.center(), 9.0, p.row_hover);
                            }
                            painter.text(
                                close_rect.center(),
                                Align2::CENTER_CENTER,
                                "×",
                                FontId::proportional(15.0),
                                if cr.hovered() { p.text } else { p.text_weak },
                            );
                        }
                        if cr.clicked() {
                            out.close = Some(i);
                        }
                    }
                    if resp.middle_clicked() {
                        out.close = Some(i);
                    } else if resp.clicked() && out.close.is_none() {
                        out.activate = Some(i);
                    }
                    resp.on_hover_text(full);
                }

                // nút "+"
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, h), Sense::click());
                let r =
                    Rect::from_center_size(rect.center() + Vec2::new(0.0, 2.5), Vec2::splat(24.0));
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(r, CornerRadius::same(6), p.row_hover);
                }
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "+",
                    FontId::proportional(18.0),
                    p.text_weak,
                );
                if resp.on_hover_text("Tab mới (Ctrl+T)").clicked() {
                    out.new_tab = true;
                }
            });
        });
    out
}

// ------------------------------------------------------------------ breadcrumb

pub struct BreadcrumbOutput {
    pub navigate: Option<PathBuf>,
    pub start_edit: bool,
}

/// Đường dẫn dạng các nút bấm được: `C:\ › Users › Tuan`. Bấm vào khoảng trống để gõ đường dẫn.
pub fn breadcrumb(ui: &mut egui::Ui, path: &Path, width: f32) -> BreadcrumbOutput {
    let p = theme::current(ui);
    let mut out = BreadcrumbOutput {
        navigate: None,
        start_edit: false,
    };
    let mut parts: Vec<&Path> = path.ancestors().collect();
    parts.reverse();
    // Đường dẫn quá sâu: chỉ hiện 6 cấp cuối.
    let hidden = parts.len().saturating_sub(6);

    let frame = egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(4, 0));
    frame.show(ui, |ui| {
        ui.set_width(width - 10.0);
        ui.set_height(28.0);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().button_padding = egui::vec2(6.0, 3.0);
            if hidden > 0 {
                let target = parts[hidden - 1];
                if ui
                    .add(egui::Button::new("…").frame(false))
                    .on_hover_text(target.to_string_lossy())
                    .clicked()
                {
                    out.navigate = Some(target.to_path_buf());
                }
                crumb_sep(ui, &p);
            }
            let n = parts.len();
            for (i, part) in parts.iter().enumerate().skip(hidden) {
                let last = i + 1 == n;
                let name = fs_util::display_name(part);
                let name = name.trim_end_matches(['\\', '/']);
                let name = if name.is_empty() { "/" } else { name };
                let text = egui::RichText::new(name).color(if last { p.text } else { p.text_weak });
                let text = if last { text.strong() } else { text };
                if ui.add(egui::Button::new(text).frame(false)).clicked() {
                    out.navigate = Some(part.to_path_buf());
                }
                if !last {
                    crumb_sep(ui, &p);
                }
            }
            let rest = ui.available_rect_before_wrap();
            if rest.width() > 4.0 {
                let r = ui.interact(rest, ui.scope_id().with("crumb-rest"), Sense::click());
                if r.clicked() {
                    out.start_edit = true;
                }
                r.on_hover_cursor(egui::CursorIcon::Text)
                    .on_hover_text("Bấm để gõ đường dẫn (Ctrl+L)");
            }
        });
    });
    out
}

// ------------------------------------------------------------------ nút phím chức năng

/// Nút có nhãn phím (F5) màu nhấn và mô tả, ví dụ: `F5 Sao chép`.
pub fn key_button(ui: &mut egui::Ui, key: &str, label: &str) -> Response {
    let p = theme::current(ui);
    let mut job = LayoutJob::default();
    job.append(
        key,
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(12.0),
            color: p.accent,
            ..Default::default()
        },
    );
    job.append(
        label,
        6.0,
        egui::TextFormat {
            font_id: FontId::proportional(13.5),
            color: p.text,
            ..Default::default()
        },
    );
    ui.add(egui::Button::new(job).frame(true))
}

/// Nút icon vuông trên toolbar.
pub fn tool_button(ui: &mut egui::Ui, glyph: &str, enabled: bool, tip: &str) -> Response {
    let btn = egui::Button::new(egui::RichText::new(glyph).size(16.0))
        .min_size(Vec2::new(32.0, 28.0))
        .frame(false);
    ui.add_enabled(enabled, btn).on_hover_text(tip)
}

fn crumb_sep(ui: &mut egui::Ui, p: &Palette) {
    ui.add_space(1.0);
    ui.label(egui::RichText::new("›").color(p.text_weak));
    ui.add_space(1.0);
}

/// Đinh ghim vẽ bằng nét (không phụ thuộc font emoji): đầu tròn, thân và mũi kim.
pub fn paint_pin(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 16.0;
    // Nghiêng 45° như đinh ghim cắm vào bảng.
    let dir = Vec2::splat(std::f32::consts::FRAC_1_SQRT_2) * s;
    let perp = Vec2::new(-dir.y, dir.x);
    let head = center - dir * 3.5;
    let neck = center + dir * 0.5;
    let tip = center + dir * 6.5;
    painter.circle_filled(head, 3.6 * s, color);
    painter.add(egui::Shape::convex_polygon(
        vec![
            head + perp * 1.8,
            neck + perp * 3.6,
            neck - perp * 3.6,
            head - perp * 1.8,
        ],
        color,
        Stroke::NONE,
    ));
    painter.line_segment([neck, tip], Stroke::new(1.4 * s, color));
}

/// Nút phóng to (một ô vuông) / thu nhỏ (hai ô chồng nhau), kiểu nút cửa sổ.
pub fn paint_maximize(
    painter: &egui::Painter,
    rect: Rect,
    maximized: bool,
    hovered: bool,
    p: &Palette,
) {
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(6), p.row_hover);
    }
    let color = if hovered { p.text } else { p.text_weak };
    let stroke = Stroke::new(1.3, color);
    let c = rect.center();
    if maximized {
        let back = Rect::from_center_size(c + Vec2::new(2.0, -2.0), Vec2::splat(8.0));
        let front = Rect::from_center_size(c + Vec2::new(-1.5, 1.5), Vec2::splat(8.0));
        painter.rect_stroke(
            back,
            CornerRadius::same(1),
            stroke,
            egui::StrokeKind::Middle,
        );
        painter.rect_filled(
            front,
            CornerRadius::same(1),
            if hovered { p.row_hover } else { p.tab_inactive },
        );
        painter.rect_stroke(
            front,
            CornerRadius::same(1),
            stroke,
            egui::StrokeKind::Middle,
        );
    } else {
        let r = Rect::from_center_size(c, Vec2::splat(10.0));
        painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
    }
}
