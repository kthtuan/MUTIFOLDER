//! Cửa sổ chính: thanh công cụ, cây thư mục, các pane (mỗi pane nhiều tab) và thanh phím chức năng.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use eframe::egui::{self, Key, Modifiers};
use egui_extras::{Column, TableBuilder};
use serde::{Deserialize, Serialize};

use crate::fs_util;
use crate::ops::{self, Job, JobResult};
use crate::tab::{SortKey, Tab};
use crate::tree::FolderTree;

pub const MAX_PANES: usize = 4;

#[derive(Serialize, Deserialize)]
pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

impl Pane {
    fn new(path: PathBuf, show_hidden: bool) -> Self {
        Self {
            tabs: vec![Tab::new(path, show_hidden)],
            active: 0,
        }
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn new_tab(&mut self, show_hidden: bool) {
        let t = self.tab().duplicate(show_hidden);
        self.tabs.insert(self.active + 1, t);
        self.active += 1;
    }

    fn close_tab(&mut self, i: usize) {
        if self.tabs.len() <= 1 {
            return; // luôn giữ ít nhất một tab
        }
        self.tabs.remove(i);
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    fn cycle_tab(&mut self, forward: bool) {
        let n = self.tabs.len();
        self.active = if forward {
            (self.active + 1) % n
        } else {
            (self.active + n - 1) % n
        };
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    /// Các pane đặt cạnh nhau theo chiều ngang.
    Columns,
    /// Các pane xếp chồng theo chiều dọc.
    Rows,
}

/// Phần trạng thái được lưu lại giữa các lần mở app.
#[derive(Serialize, Deserialize)]
struct State {
    panes: Vec<Pane>,
    active_pane: usize,
    layout: Layout,
    show_hidden: bool,
    show_tree: bool,
}

/// Yêu cầu sinh ra từ chuột (menu chuột phải, nút) hoặc bàn phím.
enum Request {
    Open(usize),
    Rename,
    NewFolder,
    Copy,
    Move,
    Trash,
}

enum Dialog {
    Rename { path: PathBuf, name: String },
    NewFolder { parent: PathBuf, name: String },
    Confirm { job: Job },
}

pub struct App {
    state: State,
    tree: FolderTree,
    dialog: Option<Dialog>,
    dialog_focus: bool,
    job: Option<(String, Receiver<JobResult>)>,
    status: Option<(String, bool)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let saved: Option<State> = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY));
        let state = match saved {
            Some(mut st) if !st.panes.is_empty() => {
                st.panes.truncate(MAX_PANES);
                for pane in &mut st.panes {
                    if pane.tabs.is_empty() {
                        pane.tabs.push(Tab::new(fs_util::home(), st.show_hidden));
                    }
                    pane.active = pane.active.min(pane.tabs.len() - 1);
                    for tab in &mut pane.tabs {
                        if !tab.path.is_dir() {
                            tab.path = fs_util::home();
                        }
                        tab.reload(st.show_hidden);
                    }
                }
                st.active_pane = st.active_pane.min(st.panes.len() - 1);
                st
            }
            _ => State {
                panes: vec![
                    Pane::new(fs_util::home(), false),
                    Pane::new(fs_util::home(), false),
                ],
                active_pane: 0,
                layout: Layout::Columns,
                show_hidden: false,
                show_tree: true,
            },
        };
        Self {
            state,
            tree: FolderTree::default(),
            dialog: None,
            dialog_focus: false,
            job: None,
            status: None,
        }
    }

    fn active_tab(&self) -> &Tab {
        self.state.panes[self.state.active_pane].tab()
    }

    fn active_tab_mut(&mut self) -> &mut Tab {
        let i = self.state.active_pane;
        self.state.panes[i].tab_mut()
    }

    /// Thư mục đích cho Sao chép/Di chuyển: tab đang mở của pane kế tiếp.
    fn other_dir(&self) -> Option<PathBuf> {
        let n = self.state.panes.len();
        (n > 1).then(|| {
            self.state.panes[(self.state.active_pane + 1) % n]
                .tab()
                .path
                .clone()
        })
    }

    fn reload_all(&mut self) {
        let hidden = self.state.show_hidden;
        for pane in &mut self.state.panes {
            for tab in &mut pane.tabs {
                tab.reload(hidden);
            }
        }
        self.tree.clear();
    }

    fn set_pane_count(&mut self, n: usize) {
        let n = n.clamp(1, MAX_PANES);
        let path = self.active_tab().path.clone();
        let hidden = self.state.show_hidden;
        while self.state.panes.len() < n {
            self.state.panes.push(Pane::new(path.clone(), hidden));
        }
        self.state.panes.truncate(n);
        self.state.active_pane = self.state.active_pane.min(n - 1);
    }

    fn info(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), false));
    }

    fn error(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), true));
    }

    fn handle(&mut self, req: Request) {
        let hidden = self.state.show_hidden;
        match req {
            Request::Open(i) => {
                if let Some(err) = self.active_tab_mut().activate(i, hidden) {
                    self.error(err);
                }
            }
            Request::Rename => match self.active_tab().targets().as_slice() {
                [one] => {
                    let name = fs_util::display_name(one);
                    self.open_dialog(Dialog::Rename {
                        path: one.clone(),
                        name,
                    });
                }
                [] => self.error("Chưa chọn mục nào để đổi tên."),
                _ => self.error("Chỉ đổi tên được một mục mỗi lần."),
            },
            Request::NewFolder => {
                let parent = self.active_tab().path.clone();
                self.open_dialog(Dialog::NewFolder {
                    parent,
                    name: "Thư mục mới".into(),
                });
            }
            Request::Copy | Request::Move => {
                let sources = self.active_tab().targets();
                if sources.is_empty() {
                    return self.error("Chưa chọn mục nào.");
                }
                let Some(dest_dir) = self.other_dir() else {
                    return self.error("Cần ít nhất 2 pane để sao chép/di chuyển sang pane kia.");
                };
                if dest_dir == self.active_tab().path {
                    return self.error("Pane đích đang mở cùng thư mục với pane nguồn.");
                }
                let job = if matches!(req, Request::Copy) {
                    Job::Copy { sources, dest_dir }
                } else {
                    Job::Move { sources, dest_dir }
                };
                self.open_dialog(Dialog::Confirm { job });
            }
            Request::Trash => {
                let targets = self.active_tab().targets();
                if targets.is_empty() {
                    return self.error("Chưa chọn mục nào để xoá.");
                }
                self.open_dialog(Dialog::Confirm {
                    job: Job::Trash { targets },
                });
            }
        }
    }

    fn open_dialog(&mut self, d: Dialog) {
        if self.job.is_some() && matches!(d, Dialog::Confirm { .. }) {
            return self.error("Đang có thao tác chạy, vui lòng chờ.");
        }
        self.dialog = Some(d);
        self.dialog_focus = true;
    }

    fn start_job(&mut self, job: Job, ctx: &egui::Context) {
        let label = job.describe();
        let rx = ops::spawn(job, ctx.clone());
        self.job = Some((label, rx));
    }

    fn poll_job(&mut self) {
        let Some((label, rx)) = &self.job else { return };
        if let Ok(res) = rx.try_recv() {
            let label = label.clone();
            self.job = None;
            self.reload_all();
            if res.errors.is_empty() {
                self.info(format!("{label}: xong {} mục.", res.done));
            } else {
                self.error(format!(
                    "{label}: xong {} mục, lỗi {} mục. {}",
                    res.done,
                    res.errors.len(),
                    res.errors.join(" | ")
                ));
            }
        }
    }

    // ------------------------------------------------------------------ bàn phím

    fn keyboard(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let hidden = self.state.show_hidden;
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let alt = Modifiers::ALT;
        let none = Modifiers::NONE;

        let mut req = None;
        let (shift, keys) = ctx.input_mut(|i| {
            let shift = i.modifiers.shift;
            let mut k = Vec::new();
            let mut take = |i: &mut egui::InputState, m, key, tag| {
                if i.consume_key(m, key) {
                    k.push(tag);
                }
            };
            take(i, ctrl, Key::T, "new_tab");
            take(i, ctrl, Key::W, "close_tab");
            take(i, ctrl_shift, Key::Tab, "prev_tab");
            take(i, ctrl, Key::Tab, "next_tab");
            take(i, none, Key::Tab, "switch_pane");
            take(i, ctrl, Key::R, "refresh");
            take(i, ctrl, Key::A, "select_all");
            take(i, ctrl, Key::H, "toggle_hidden");
            take(i, alt, Key::ArrowLeft, "back");
            take(i, alt, Key::ArrowRight, "forward");
            take(i, alt, Key::ArrowUp, "up");
            take(i, none, Key::Backspace, "up");
            take(i, none, Key::ArrowUp, "cur_up");
            take(i, none, Key::ArrowDown, "cur_down");
            take(i, none, Key::PageUp, "page_up");
            take(i, none, Key::PageDown, "page_down");
            take(i, none, Key::Home, "home");
            take(i, none, Key::End, "end");
            take(i, none, Key::Enter, "open");
            take(i, none, Key::F2, "rename");
            take(i, none, Key::F5, "copy");
            take(i, none, Key::F6, "move");
            take(i, none, Key::F7, "mkdir");
            take(i, none, Key::Delete, "trash");
            (shift, k)
        });

        for key in keys {
            let ap = self.state.active_pane;
            match key {
                "new_tab" => self.state.panes[ap].new_tab(hidden),
                "close_tab" => {
                    let a = self.state.panes[ap].active;
                    self.state.panes[ap].close_tab(a);
                }
                "prev_tab" => self.state.panes[ap].cycle_tab(false),
                "next_tab" => self.state.panes[ap].cycle_tab(true),
                "switch_pane" => self.state.active_pane = (ap + 1) % self.state.panes.len(),
                "refresh" => self.reload_all(),
                "select_all" => self.active_tab_mut().select_all(),
                "toggle_hidden" => {
                    self.state.show_hidden = !self.state.show_hidden;
                    self.reload_all();
                }
                "back" => self.active_tab_mut().go_back(hidden),
                "forward" => self.active_tab_mut().go_forward(hidden),
                "up" => self.active_tab_mut().go_up(hidden),
                "cur_up" => self.active_tab_mut().move_cursor(-1, shift),
                "cur_down" => self.active_tab_mut().move_cursor(1, shift),
                "page_up" => self.active_tab_mut().move_cursor(-20, shift),
                "page_down" => self.active_tab_mut().move_cursor(20, shift),
                "home" => self.active_tab_mut().move_cursor(isize::MIN / 2, shift),
                "end" => self.active_tab_mut().move_cursor(isize::MAX / 2, shift),
                "open" => req = self.active_tab().cursor.map(Request::Open),
                "rename" => req = Some(Request::Rename),
                "copy" => req = Some(Request::Copy),
                "move" => req = Some(Request::Move),
                "mkdir" => req = Some(Request::NewFolder),
                "trash" => req = Some(Request::Trash),
                _ => {}
            }
        }
        if let Some(r) = req {
            self.handle(r);
        }
    }

    // ------------------------------------------------------------------ giao diện

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let hidden = self.state.show_hidden;
        ui.horizontal(|ui| {
            let tab = self.active_tab();
            let (can_back, can_fwd) = (tab.can_go_back(), tab.can_go_forward());
            if ui
                .add_enabled(can_back, egui::Button::new("⬅"))
                .on_hover_text("Quay lại (Alt+←)")
                .clicked()
            {
                self.active_tab_mut().go_back(hidden);
            }
            if ui
                .add_enabled(can_fwd, egui::Button::new("➡"))
                .on_hover_text("Tiến tới (Alt+→)")
                .clicked()
            {
                self.active_tab_mut().go_forward(hidden);
            }
            if ui
                .button("⬆")
                .on_hover_text("Thư mục cha (Backspace)")
                .clicked()
            {
                self.active_tab_mut().go_up(hidden);
            }
            if ui.button("🔄").on_hover_text("Làm mới (Ctrl+R)").clicked() {
                self.reload_all();
            }
            ui.separator();

            ui.label("Pane:");
            let mut n = self.state.panes.len();
            for k in 1..=MAX_PANES {
                ui.selectable_value(&mut n, k, k.to_string());
            }
            if n != self.state.panes.len() {
                self.set_pane_count(n);
            }
            ui.selectable_value(&mut self.state.layout, Layout::Columns, "◫ Ngang")
                .on_hover_text("Các pane đặt cạnh nhau");
            ui.selectable_value(&mut self.state.layout, Layout::Rows, "⬓ Dọc")
                .on_hover_text("Các pane xếp chồng");
            ui.separator();

            ui.checkbox(&mut self.state.show_tree, "Cây thư mục");
            if ui
                .checkbox(&mut self.state.show_hidden, "File ẩn")
                .on_hover_text("Ctrl+H")
                .changed()
            {
                self.reload_all();
            }
        });
    }

    fn function_bar(&mut self, ui: &mut egui::Ui) {
        let mut req = None;
        ui.horizontal(|ui| {
            for (label, r) in [
                ("F2 Đổi tên", Request::Rename),
                ("F5 Sao chép", Request::Copy),
                ("F6 Di chuyển", Request::Move),
                ("F7 Thư mục mới", Request::NewFolder),
                ("Del Xoá", Request::Trash),
            ] {
                if ui.button(label).clicked() {
                    req = Some(r);
                }
            }
            ui.separator();
            if let Some((label, _)) = &self.job {
                ui.spinner();
                ui.label(label);
            } else if let Some((msg, is_err)) = &self.status {
                let color = if *is_err {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().text_color()
                };
                ui.colored_label(color, msg);
            } else {
                let tab = self.active_tab();
                let (n_sel, size) = tab.selected_size();
                let mut s = format!("{} mục", tab.view.len());
                if n_sel > 0 {
                    s += &format!(" · đã chọn {n_sel} ({})", fs_util::format_size(size));
                }
                ui.label(s);
            }
        });
        if let Some(r) = req {
            self.handle(r);
        }
    }

    fn panes(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let n = self.state.panes.len();
        let gap = 6.0;
        let rects: Vec<egui::Rect> = (0..n)
            .map(|i| match self.state.layout {
                Layout::Columns => {
                    let w = (rect.width() - gap * (n as f32 - 1.0)) / n as f32;
                    let x = rect.left() + i as f32 * (w + gap);
                    egui::Rect::from_min_size(
                        egui::pos2(x, rect.top()),
                        egui::vec2(w, rect.height()),
                    )
                }
                Layout::Rows => {
                    let h = (rect.height() - gap * (n as f32 - 1.0)) / n as f32;
                    let y = rect.top() + i as f32 * (h + gap);
                    egui::Rect::from_min_size(
                        egui::pos2(rect.left(), y),
                        egui::vec2(rect.width(), h),
                    )
                }
            })
            .collect();
        ui.allocate_rect(rect, egui::Sense::hover());

        let hidden = self.state.show_hidden;
        let mut request = None;
        for (i, r) in rects.into_iter().enumerate() {
            let is_active = i == self.state.active_pane;
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(r)
                    .id_salt(("pane", i))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let out = pane_ui(&mut child, &mut self.state.panes[i], i, is_active, hidden);
            if out.activated {
                self.state.active_pane = i;
            }
            if let Some(msg) = out.message {
                self.error(msg);
            }
            if out.request.is_some() {
                self.state.active_pane = i;
                request = out.request;
            }
        }
        if let Some(r) = request {
            self.handle(r);
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let mut ok = false;
        let mut cancel = false;
        let focus = std::mem::take(&mut self.dialog_focus);

        let modal = egui::Modal::new(egui::Id::unique("mutifolder-dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            let mut name_field = |ui: &mut egui::Ui, title: &str, name: &mut String| {
                ui.heading(title);
                let resp = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                if focus {
                    resp.request_focus();
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    ok = true;
                }
            };
            match dialog {
                Dialog::Rename { name, .. } => name_field(ui, "Đổi tên", name),
                Dialog::NewFolder { name, .. } => name_field(ui, "Tạo thư mục mới", name),
                Dialog::Confirm { job } => {
                    ui.heading("Xác nhận");
                    ui.label(job.describe());
                    let items: &[PathBuf] = match job {
                        Job::Copy { sources, .. } | Job::Move { sources, .. } => sources,
                        Job::Trash { targets } => targets,
                    };
                    for p in items.iter().take(8) {
                        ui.monospace(fs_util::display_name(p));
                    }
                    if items.len() > 8 {
                        ui.weak(format!("… và {} mục khác", items.len() - 8));
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        ok = true;
                    }
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Đồng ý").clicked() {
                    ok = true;
                }
                if ui.button("Huỷ").clicked() {
                    cancel = true;
                }
            });
        });
        if modal.should_close() {
            cancel = true;
        }

        if ok {
            match self.dialog.take() {
                Some(Dialog::Rename { path, name }) => match ops::rename(&path, name.trim()) {
                    Ok(_) => {
                        self.reload_all();
                        self.info("Đã đổi tên.");
                    }
                    Err(e) => self.error(format!("Không đổi tên được: {e}")),
                },
                Some(Dialog::NewFolder { parent, name }) => {
                    match ops::new_folder(&parent, name.trim()) {
                        Ok(created) => {
                            self.reload_all();
                            let tab = self.active_tab_mut();
                            if let Some(i) = tab.view.iter().position(|e| e.path == created) {
                                tab.click(i, false, false);
                                tab.scroll_to_cursor = true;
                            }
                            self.info("Đã tạo thư mục.");
                        }
                        Err(e) => self.error(format!("Không tạo được thư mục: {e}")),
                    }
                }
                Some(Dialog::Confirm { job }) => self.start_job(job, ctx),
                None => {}
            }
        } else if cancel {
            self.dialog = None;
        }
    }
}

struct PaneOutput {
    activated: bool,
    request: Option<Request>,
    message: Option<String>,
}

fn pane_ui(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    index: usize,
    is_active: bool,
    hidden: bool,
) -> PaneOutput {
    let mut out = PaneOutput {
        activated: false,
        request: None,
        message: None,
    };
    let stroke = if is_active {
        egui::Stroke::new(1.5, ui.visuals().selection.stroke.color)
    } else {
        egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
    };
    let frame = egui::Frame::group(ui.style())
        .stroke(stroke)
        .inner_margin(4.0);
    let resp = frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());

        // --- thanh tab
        egui::ScrollArea::horizontal()
            .id_salt(("tabs", index))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut close = None;
                    for (i, tab) in pane.tabs.iter().enumerate() {
                        let r = ui
                            .selectable_label(i == pane.active, format!("📁 {}", tab.title()))
                            .on_hover_text(tab.path.to_string_lossy());
                        if r.clicked() {
                            pane.active = i;
                        }
                        if r.middle_clicked() {
                            close = Some(i);
                        }
                        if pane.tabs.len() > 1
                            && ui
                                .small_button("×")
                                .on_hover_text("Đóng tab (Ctrl+W)")
                                .clicked()
                        {
                            close = Some(i);
                        }
                    }
                    if let Some(i) = close {
                        pane.close_tab(i);
                    }
                    if ui
                        .small_button("➕")
                        .on_hover_text("Tab mới (Ctrl+T)")
                        .clicked()
                    {
                        pane.new_tab(hidden);
                    }
                });
            });

        // --- thanh địa chỉ + lọc
        let tab = pane.tab_mut();
        ui.horizontal(|ui| {
            let filter_w = 140.0;
            let addr_w = (ui.available_width() - filter_w - ui.spacing().item_spacing.x).max(80.0);
            let addr = ui.add(egui::TextEdit::singleline(&mut tab.address).desired_width(addr_w));
            if addr.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let target = PathBuf::from(tab.address.trim());
                if target.is_dir() {
                    tab.navigate(target, hidden);
                } else {
                    out.message = Some(format!("Không tìm thấy thư mục: {}", target.display()));
                    tab.address = tab.path.to_string_lossy().into_owned();
                }
            } else if !addr.has_focus() && !addr.lost_focus() {
                tab.address = tab.path.to_string_lossy().into_owned();
            }
            let f = ui.add(
                egui::TextEdit::singleline(&mut tab.filter)
                    .hint_text("🔍 Lọc…")
                    .desired_width(filter_w),
            );
            if f.changed() {
                tab.apply_view(hidden);
            }
        });

        if let Some(err) = &tab.error {
            ui.colored_label(ui.visuals().error_fg_color, err);
        }

        file_table(ui, tab, index, hidden, &mut out);
    });

    if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(resp.response.rect) {
        out.activated = true;
    }
    out
}

fn file_table(ui: &mut egui::Ui, tab: &mut Tab, index: usize, hidden: bool, out: &mut PaneOutput) {
    let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    let mut builder = TableBuilder::new(ui)
        .id_salt(("table", index))
        .striped(true)
        .resizable(true)
        .sense(egui::Sense::click())
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::remainder().at_least(160.0).clip(true))
        .column(Column::initial(60.0).at_least(40.0))
        .column(Column::initial(80.0).at_least(50.0))
        .column(Column::initial(130.0).at_least(80.0));
    if std::mem::take(&mut tab.scroll_to_cursor)
        && let Some(c) = tab.cursor
    {
        builder = builder.scroll_to_row(c, None);
    }

    let mut sort_click = None;
    let mut clicked: Option<(usize, bool, bool)> = None;
    let mut open = None;
    let mut ctx_req = None;

    builder
        .header(row_h, |mut header| {
            for (key, label) in [
                (SortKey::Name, "Tên"),
                (SortKey::Ext, "Loại"),
                (SortKey::Size, "Kích thước"),
                (SortKey::Modified, "Ngày sửa (UTC)"),
            ] {
                header.col(|ui| {
                    let arrow = if tab.sort_key == key {
                        if tab.sort_asc { " ⏶" } else { " ⏷" }
                    } else {
                        ""
                    };
                    if ui
                        .add(egui::Button::new(format!("{label}{arrow}")).frame(false))
                        .clicked()
                    {
                        sort_click = Some(key);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(row_h, tab.view.len(), |mut row| {
                let i = row.index();
                let e = &tab.view[i];
                row.set_selected(
                    tab.selected.contains(&e.path)
                        || (tab.selected.is_empty() && tab.cursor == Some(i)),
                );
                row.col(|ui| {
                    let icon = if e.is_dir { "📁" } else { "📄" };
                    let text = egui::RichText::new(format!("{icon} {}", e.name));
                    let text = if e.hidden { text.weak() } else { text };
                    ui.add(egui::Label::new(text).selectable(false).truncate());
                });
                row.col(|ui| {
                    ui.add(egui::Label::new(e.extension()).selectable(false));
                });
                row.col(|ui| {
                    let s = if e.is_dir {
                        "<DIR>".to_owned()
                    } else {
                        fs_util::format_size(e.size)
                    };
                    ui.add(egui::Label::new(s).selectable(false));
                });
                row.col(|ui| {
                    ui.add(egui::Label::new(fs_util::format_time(e.modified)).selectable(false));
                });

                let resp = row.response();
                if resp.double_clicked() {
                    open = Some(i);
                } else if resp.clicked() {
                    let m = resp.ctx.input(|inp| inp.modifiers);
                    clicked = Some((i, m.command, m.shift));
                } else if resp.secondary_clicked() && !tab.selected.contains(&tab.view[i].path) {
                    clicked = Some((i, false, false));
                }
                resp.context_menu(|ui| {
                    for (label, make) in [
                        ("Mở", 0),
                        ("Đổi tên (F2)", 1),
                        ("Sao chép sang pane kia (F5)", 2),
                        ("Di chuyển sang pane kia (F6)", 3),
                        ("Đưa vào Thùng rác (Del)", 4),
                    ] {
                        if ui.button(label).clicked() {
                            ctx_req = Some(match make {
                                0 => Request::Open(i),
                                1 => Request::Rename,
                                2 => Request::Copy,
                                3 => Request::Move,
                                _ => Request::Trash,
                            });
                            ui.close();
                        }
                    }
                });
            });
        });

    if let Some(key) = sort_click {
        tab.set_sort(key, hidden);
    }
    if let Some((i, ctrl, shift)) = clicked {
        tab.click(i, ctrl, shift);
    }
    if let Some(i) = open {
        out.request = Some(Request::Open(i));
    } else if ctx_req.is_some() {
        out.request = ctx_req;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_job();
        self.keyboard(&ctx);

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(2.0);
            self.toolbar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::bottom("function_bar").show(ui, |ui| {
            ui.add_space(2.0);
            self.function_bar(ui);
            ui.add_space(2.0);
        });
        if self.state.show_tree {
            egui::Panel::left("tree")
                .resizable(true)
                .default_size(240.0)
                .show(ui, |ui| {
                    let current = self.active_tab().path.clone();
                    if let Some(p) = self.tree.ui(ui, &current, self.state.show_hidden) {
                        let hidden = self.state.show_hidden;
                        self.active_tab_mut().navigate(p, hidden);
                    }
                });
        }
        egui::CentralPanel::default().show(ui, |ui| self.panes(ui));

        self.dialogs(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.state);
    }
}
