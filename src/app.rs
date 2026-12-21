//! Cửa sổ chính: thanh công cụ, cây thư mục, các pane (mỗi pane nhiều tab) và thanh phím chức năng.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use eframe::egui::{self, Key, Modifiers};
use egui_extras::{Column, TableBuilder};
use serde::{Deserialize, Serialize};

use crate::fs_util;
use crate::ops::{self, Job, JobResult};
use crate::places::Places;
use crate::tab::{SortKey, Tab};
use crate::theme;
use crate::tree::FolderTree;
use crate::widgets::{self, Icon};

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
    #[serde(default = "default_dark")]
    dark: bool,
    #[serde(default)]
    places: Places,
}

fn default_dark() -> bool {
    true
}

/// Yêu cầu sinh ra từ chuột (menu chuột phải, nút) hoặc bàn phím.
enum Request {
    Open(usize),
    Rename,
    NewFolder,
    Copy,
    Move,
    Trash,
    /// Ghim / bỏ ghim thư mục vào Truy cập nhanh.
    TogglePin(PathBuf),
    /// Mở thư mục chứa một kết quả tìm kiếm.
    Reveal(PathBuf),
    /// Giải nén các file nén đang chọn: vào thư mục hiện tại hoặc sang pane kia.
    Extract {
        to_other: bool,
    },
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
    /// Thư mục đang mở của từng pane ở khung hình trước, để đếm lượt mở.
    last_seen: Vec<PathBuf>,
    /// Pane đang được phóng to chiếm cả vùng hiển thị (các pane khác tạm ẩn).
    maximized: Option<usize>,
    diag: crate::diag::Diag,
    ctx: egui::Context,
    /// Đường dẫn do các lần mở app sau gửi sang.
    incoming: Option<std::sync::mpsc::Receiver<crate::instance::Incoming>>,
    /// MUTIFOLDER đang là trình mở thư mục mặc định của Windows.
    default_opener: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Self {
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
                    // Chỉ đọc tab đang hiện của mỗi pane; các tab khác đọc khi được mở,
                    // để app khởi động nhanh.
                    let tab = pane.tab_mut();
                    if !tab.path.is_dir() {
                        tab.path = fs_util::home();
                    }
                    tab.reload(st.show_hidden);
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
                dark: true,
                places: Places::default(),
            },
        };
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, state.dark);
        let mut app = Self {
            state,
            tree: FolderTree::default(),
            dialog: None,
            dialog_focus: false,
            job: None,
            status: None,
            last_seen: Vec::new(),
            maximized: None,
            diag: Default::default(),
            ctx: cc.egui_ctx.clone(),
            incoming: crate::instance::listen(cc.egui_ctx.clone()),
            default_opener: crate::shell::SUPPORTED && crate::shell::is_enabled(),
        };
        if let Some(path) = initial {
            app.open_in_new_tab(path);
        }
        app
    }

    /// Mở thư mục trong một tab mới của pane đang chọn (dùng khi Windows mở thư mục bằng app).
    fn open_in_new_tab(&mut self, path: PathBuf) {
        let hidden = self.state.show_hidden;
        let pane = &mut self.state.panes[self.state.active_pane];
        // Thư mục đã mở sẵn ở tab nào đó của pane này thì chỉ chuyển sang tab đó.
        if let Some(i) = pane.tabs.iter().position(|t| t.path == path) {
            pane.active = i;
            return;
        }
        pane.tabs.insert(pane.active + 1, Tab::new(path, hidden));
        pane.active += 1;
    }

    fn poll_incoming(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.incoming else { return };
        let msgs: Vec<_> = rx.try_iter().collect();
        if msgs.is_empty() {
            return;
        }
        for m in msgs {
            if let crate::instance::Incoming::Open(path) = m {
                self.open_in_new_tab(path);
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn set_default_opener(&mut self, on: bool) {
        let result = if on {
            crate::shell::enable()
        } else {
            crate::shell::disable()
        };
        match result {
            Ok(()) => {
                self.default_opener = crate::shell::is_enabled();
                self.info(if on {
                    "Đã đặt MUTIFOLDER làm trình mở thư mục mặc định. Tắt lại trong menu Cài đặt."
                } else {
                    "Đã trả lại Explorer làm trình mở thư mục mặc định."
                });
            }
            Err(e) => self.error(format!("Không đổi được cài đặt của Windows: {e}")),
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

    /// Đếm một lượt mở mỗi khi thư mục đang xem của một pane thay đổi.
    fn track_visits(&mut self) {
        let current: Vec<PathBuf> = self
            .state
            .panes
            .iter()
            .map(|p| p.tab().path.clone())
            .collect();
        for (i, path) in current.iter().enumerate() {
            if self.last_seen.get(i) != Some(path) {
                self.state.places.record_visit(path);
            }
        }
        self.last_seen = current;
    }

    fn reload_all(&mut self) {
        let hidden = self.state.show_hidden;
        for pane in &mut self.state.panes {
            let active = pane.active;
            for (i, tab) in pane.tabs.iter_mut().enumerate() {
                if i == active {
                    tab.reload(hidden);
                } else {
                    tab.loaded = false;
                }
            }
        }
        self.tree.clear();
    }

    fn toggle_maximize(&mut self, i: usize) {
        self.maximized = if self.maximized == Some(i) {
            None
        } else {
            Some(i)
        };
        self.state.active_pane = i;
    }

    fn set_pane_count(&mut self, n: usize) {
        let n = n.clamp(1, MAX_PANES);
        self.maximized = None;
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
            Request::Reveal(path) => self.active_tab_mut().reveal(&path, hidden),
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
            Request::TogglePin(path) => {
                let name = fs_util::display_name(&path);
                if self.state.places.toggle(path) {
                    self.info(format!("Đã ghim \"{name}\" vào Truy cập nhanh."));
                } else {
                    self.info(format!("Đã bỏ ghim \"{name}\"."));
                }
            }
            Request::Extract { to_other } => {
                let archives: Vec<PathBuf> = self
                    .active_tab()
                    .targets()
                    .into_iter()
                    .filter(|p| crate::archive::is_archive(p))
                    .collect();
                if archives.is_empty() {
                    return self.error("Chưa chọn file nén nào (.zip, .7z, .rar, .tar...).");
                }
                let dest_dir = if to_other {
                    match self.other_dir() {
                        Some(d) => Some(d),
                        None => return self.error("Cần ít nhất 2 pane để giải nén sang pane kia."),
                    }
                } else {
                    None
                };
                if archives.len() == 1 && !to_other {
                    // Một file, ngay tại chỗ: không cần hỏi lại vì không ghi đè gì.
                    self.start_job_now(Job::Extract { archives, dest_dir });
                } else {
                    self.open_dialog(Dialog::Confirm {
                        job: Job::Extract { archives, dest_dir },
                    });
                }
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

    /// Bắt đầu thao tác không cần hộp xác nhận.
    fn start_job_now(&mut self, job: Job) {
        if self.job.is_some() {
            return self.error("Đang có thao tác chạy, vui lòng chờ.");
        }
        let ctx = self.ctx.clone();
        self.start_job(job, &ctx);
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
            take(i, ctrl, Key::M, "maximize");
            take(i, ctrl, Key::D, "toggle_pin");
            take(i, ctrl, Key::L, "edit_address");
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
                "switch_pane" => {
                    let next = (ap + 1) % self.state.panes.len();
                    self.state.active_pane = next;
                    if self.maximized.is_some() {
                        self.maximized = Some(next);
                    }
                }
                "maximize" if self.state.panes.len() > 1 => self.toggle_maximize(ap),
                "refresh" => self.reload_all(),
                "select_all" => self.active_tab_mut().select_all(),
                "toggle_hidden" => {
                    self.state.show_hidden = !self.state.show_hidden;
                    self.reload_all();
                }
                "toggle_pin" => req = Some(Request::TogglePin(self.active_tab().path.clone())),
                "edit_address" => self.active_tab_mut().editing_address = true,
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
        let p = theme::current(ui);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let tab = self.active_tab();
            let (can_back, can_fwd) = (tab.can_go_back(), tab.can_go_forward());
            if widgets::tool_button(ui, "⬅", can_back, "Quay lại (Alt+←)").clicked() {
                self.active_tab_mut().go_back(hidden);
            }
            if widgets::tool_button(ui, "➡", can_fwd, "Tiến tới (Alt+→)").clicked() {
                self.active_tab_mut().go_forward(hidden);
            }
            let has_parent = self.active_tab().path.parent().is_some();
            if widgets::tool_button(ui, "⬆", has_parent, "Thư mục cha (Backspace)").clicked() {
                self.active_tab_mut().go_up(hidden);
            }
            if widgets::tool_button(ui, "⟳", true, "Làm mới (Ctrl+R)").clicked() {
                self.reload_all();
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("MUTIFOLDER").strong().color(p.accent));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut want_default = None;
                ui.menu_button("Cài đặt", |ui| {
                    ui.set_min_width(300.0);
                    if crate::shell::SUPPORTED {
                        let mut on = self.default_opener;
                        if ui
                            .checkbox(&mut on, "Mở thư mục bằng MUTIFOLDER thay cho Explorer")
                            .on_hover_text(
                                "Nhấp đúp thư mục trên Desktop hoặc mở thư mục từ ứng dụng khác \
                                 sẽ mở trong MUTIFOLDER (tab mới của cửa sổ đang chạy).\n\
                                 Chỉ áp dụng cho tài khoản Windows của bạn. Bỏ chọn để trả lại Explorer.",
                            )
                            .changed()
                        {
                            want_default = Some(on);
                        }
                    } else {
                        ui.weak("Đặt làm trình mở thư mục mặc định chỉ có trên Windows.");
                    }
                });
                if let Some(on) = want_default {
                    self.set_default_opener(on);
                }
                let theme_glyph = if self.state.dark { "☀" } else { "☾" };
                if widgets::tool_button(ui, theme_glyph, true, "Đổi giao diện sáng/tối").clicked()
                {
                    self.state.dark = !self.state.dark;
                    theme::apply(ui.ctx(), self.state.dark);
                }
                if ui
                    .selectable_label(self.state.show_hidden, "File ẩn")
                    .on_hover_text("Hiện/ẩn file ẩn (Ctrl+H)")
                    .clicked()
                {
                    self.state.show_hidden = !self.state.show_hidden;
                    self.reload_all();
                }
                if ui
                    .selectable_label(self.state.show_tree, "Cây thư mục")
                    .clicked()
                {
                    self.state.show_tree = !self.state.show_tree;
                }
                ui.separator();

                // Nhóm nút chọn bố cục, đặt trong một khung bo góc.
                segmented(ui, |ui| {
                    ui.selectable_value(&mut self.state.layout, Layout::Rows, "☰ Dọc")
                        .on_hover_text("Các pane xếp chồng");
                    ui.selectable_value(&mut self.state.layout, Layout::Columns, "▥ Ngang")
                        .on_hover_text("Các pane đặt cạnh nhau");
                });
                let mut n = self.state.panes.len();
                segmented(ui, |ui| {
                    for k in (1..=MAX_PANES).rev() {
                        ui.selectable_value(&mut n, k, k.to_string())
                            .on_hover_text(format!("{k} pane"));
                    }
                });
                ui.label(egui::RichText::new("Pane").color(p.text_weak));
                if n != self.state.panes.len() {
                    self.set_pane_count(n);
                }
            });
        });
    }

    fn function_bar(&mut self, ui: &mut egui::Ui) {
        let p = theme::current(ui);
        let mut req = None;
        ui.horizontal_centered(|ui| {
            for (key, label, r) in [
                ("F2", "Đổi tên", Request::Rename),
                ("F5", "Sao chép", Request::Copy),
                ("F6", "Di chuyển", Request::Move),
                ("F7", "Thư mục mới", Request::NewFolder),
                ("Del", "Xoá", Request::Trash),
            ] {
                if widgets::key_button(ui, key, label).clicked() {
                    req = Some(r);
                }
            }
            ui.add_space(8.0);
            if let Some((label, _)) = &self.job {
                ui.spinner();
                ui.label(label);
            } else if let Some((msg, is_err)) = &self.status {
                let color = if *is_err { p.danger } else { p.text_weak };
                ui.add(egui::Label::new(egui::RichText::new(msg).color(color)).truncate());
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
        if self.maximized.is_some_and(|m| m >= n || n < 2) {
            self.maximized = None;
        }
        let maximized = self.maximized;
        let rects: Vec<egui::Rect> = (0..n)
            .map(|i| match self.state.layout {
                _ if maximized == Some(i) => rect,
                // Pane bị ẩn khi có pane khác đang phóng to.
                _ if maximized.is_some() => egui::Rect::NOTHING,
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
        let can_maximize = n > 1;
        let mut toggle_max = None;
        for (i, r) in rects.into_iter().enumerate() {
            if r == egui::Rect::NOTHING {
                continue;
            }
            let is_active = i == self.state.active_pane;
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(r)
                    .id_salt(("pane", i))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            // Không cho nội dung pane tràn sang pane bên cạnh.
            child.set_clip_rect(r.expand(1.0));
            let out = pane_ui(
                &mut child,
                &mut self.state.panes[i],
                i,
                is_active,
                hidden,
                &self.state.places,
                can_maximize.then_some(maximized == Some(i)),
            );
            if out.toggle_max {
                toggle_max = Some(i);
            }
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
        if let Some(i) = toggle_max {
            self.toggle_maximize(i);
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

        let p = palette_of(ctx);
        let modal = egui::Modal::new(egui::Id::unique("mutifolder-dialog")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            let mut name_field = |ui: &mut egui::Ui, title: &str, name: &mut String| {
                ui.label(egui::RichText::new(title).heading().strong());
                let resp = ui.add(
                    egui::TextEdit::singleline(name)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 6)),
                );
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
                    ui.label(egui::RichText::new("Xác nhận").heading().strong());
                    ui.label(job.describe());
                    let items: &[PathBuf] = job.items();
                    for item in items.iter().take(8) {
                        ui.horizontal(|ui| {
                            let ext = item
                                .extension()
                                .map(|e| e.to_string_lossy().to_lowercase())
                                .unwrap_or_default();
                            let icon = if item.is_dir() {
                                Icon::Folder
                            } else {
                                Icon::File(&ext)
                            };
                            widgets::icon(ui, icon, 16.0);
                            ui.label(fs_util::display_name(item));
                        });
                    }
                    if items.len() > 8 {
                        ui.weak(format!("… và {} mục khác", items.len() - 8));
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        ok = true;
                    }
                }
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let primary = egui::Button::new(
                    egui::RichText::new("Đồng ý")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(p.accent)
                .min_size(egui::vec2(90.0, 30.0));
                if ui.add(primary).clicked() {
                    ok = true;
                }
                if ui
                    .add(egui::Button::new("Huỷ").min_size(egui::vec2(80.0, 30.0)))
                    .clicked()
                {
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

/// Khung bo góc chứa nhóm nút lựa chọn liền nhau.
fn segmented(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let p = theme::current(ui);
    egui::Frame::new()
        .fill(p.surface_alt)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
            add(ui);
        });
}

struct PaneOutput {
    activated: bool,
    toggle_max: bool,
    request: Option<Request>,
    message: Option<String>,
}

fn pane_ui(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    index: usize,
    is_active: bool,
    hidden: bool,
    places: &Places,
    // `None`: không hiện nút phóng to (chỉ có 1 pane); `Some(true)`: pane đang phóng to.
    maximize_state: Option<bool>,
) -> PaneOutput {
    let p = theme::current(ui);
    let mut out = PaneOutput {
        activated: false,
        toggle_max: false,
        request: None,
        message: None,
    };
    let border = if is_active {
        p.accent.linear_multiply(0.7)
    } else {
        p.border
    };
    let frame = egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(egui::CornerRadius::same(10));
    let resp = frame.show(ui, |ui| {
        let size = ui.available_size() - egui::vec2(2.0, 2.0);
        ui.set_min_size(size);
        ui.set_max_size(size);
        ui.spacing_mut().item_spacing.y = 0.0;

        // --- thanh tab (nền tối hơn, tab đang mở hoà vào nội dung bên dưới)
        let strip_rect =
            egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), 34.0));
        ui.painter().rect_filled(
            strip_rect,
            egui::CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            },
            p.tab_inactive,
        );
        let titles: Vec<(String, String)> = pane
            .tabs
            .iter()
            .map(|t| (t.title(), t.path.to_string_lossy().into_owned()))
            .collect();
        // Chừa góc phải cho nút phóng to / thu nhỏ.
        let btn_w = if maximize_state.is_some() { 36.0 } else { 0.0 };
        let strip = ui
            .allocate_ui(egui::vec2(strip_rect.width() - btn_w, 34.0), |ui| {
                ui.push_id(("tabs", index), |ui| {
                    widgets::tab_strip(ui, &titles, pane.active, is_active)
                })
                .inner
            })
            .inner;
        if let Some(is_max) = maximize_state {
            let btn_rect = egui::Rect::from_center_size(
                egui::pos2(strip_rect.right() - 20.0, strip_rect.center().y + 2.0),
                egui::vec2(26.0, 24.0),
            );
            let resp = ui.interact(
                btn_rect,
                ui.scope_id().with(("max", index)),
                egui::Sense::click(),
            );
            widgets::paint_maximize(ui.painter(), btn_rect, is_max, resp.hovered(), &p);
            let tip = if is_max {
                "Thu nhỏ, hiện lại các pane (Ctrl+M)"
            } else {
                "Phóng to pane này (Ctrl+M)"
            };
            if resp.on_hover_text(tip).clicked() {
                out.toggle_max = true;
            }
        }
        if let Some(i) = strip.activate {
            pane.active = i;
        }
        if let Some(i) = strip.close {
            pane.close_tab(i);
        }
        if strip.new_tab {
            pane.new_tab(hidden);
        }

        let tab = pane.tab_mut();
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 8))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                ui.horizontal(|ui| {
                    let filter_w = 150.0;
                    let pin_w = 30.0;
                    let addr_w = (ui.available_width() - filter_w - pin_w - 12.0).max(80.0);
                    if tab.editing_address {
                        let addr = ui.add_sized(
                            [addr_w, 28.0],
                            egui::TextEdit::singleline(&mut tab.address)
                                .align(egui::Align2::LEFT_CENTER),
                        );
                        if !addr.has_focus() && !addr.lost_focus() {
                            addr.request_focus();
                        }
                        if addr.lost_focus() {
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                let target = PathBuf::from(tab.address.trim());
                                if target.is_dir() {
                                    tab.navigate(target, hidden);
                                } else {
                                    out.message = Some(format!(
                                        "Không tìm thấy thư mục: {}",
                                        target.display()
                                    ));
                                }
                            }
                            tab.editing_address = false;
                            tab.address = tab.path.to_string_lossy().into_owned();
                        }
                    } else {
                        let crumb = widgets::breadcrumb(ui, &tab.path.clone(), addr_w);
                        if let Some(target) = crumb.navigate {
                            tab.navigate(target, hidden);
                        }
                        if crumb.start_edit {
                            tab.editing_address = true;
                        }
                    }
                    let pinned = places.is_pinned(&tab.path);
                    let pin_color = if pinned { p.accent } else { p.text_weak };
                    let pin_btn = egui::Button::new("")
                        .min_size(egui::vec2(pin_w, 28.0))
                        .fill(if pinned {
                            p.accent_soft
                        } else {
                            egui::Color32::TRANSPARENT
                        });
                    let tip = if pinned {
                        "Bỏ ghim thư mục này (Ctrl+D)"
                    } else {
                        "Ghim thư mục này vào Truy cập nhanh (Ctrl+D)"
                    };
                    let pin_resp = ui.add(pin_btn);
                    widgets::paint_pin(ui.painter(), pin_resp.rect.center(), 15.0, pin_color);
                    if pin_resp.on_hover_text(tip).clicked() {
                        out.request = Some(Request::TogglePin(tab.path.clone()));
                    }
                    let f = ui
                        .add_sized(
                            [filter_w, 28.0],
                            egui::TextEdit::singleline(&mut tab.filter)
                                .hint_text("Lọc / tìm theo tên")
                                .align(egui::Align2::LEFT_CENTER),
                        )
                        .on_hover_text(
                            "Gõ để lọc thư mục đang mở.\nNhấn Enter để tìm cả trong mọi thư mục con.",
                        );
                    if f.changed() {
                        // Sửa từ khoá thì quay về lọc tức thì trong thư mục hiện tại.
                        tab.search = None;
                        tab.apply_view(hidden);
                    }
                    if f.lost_focus() {
                        let (enter, esc) =
                            ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
                        if enter {
                            tab.start_search(hidden);
                        } else if esc {
                            tab.filter.clear();
                            tab.end_search(hidden);
                        }
                    }
                });

                search_bar(ui, tab, hidden, &p);

                if let Some(err) = &tab.error {
                    ui.add_space(4.0);
                    ui.colored_label(p.danger, err);
                }
                ui.add_space(4.0);

                // chừa chỗ cho dòng trạng thái của pane
                let footer_h = 22.0;
                let table_h = (ui.available_height() - footer_h).max(60.0);
                ui.allocate_ui(egui::vec2(ui.available_width(), table_h), |ui| {
                    ui.set_min_height(table_h);
                    if tab.view.is_empty() && tab.error.is_none() {
                        ui.centered_and_justified(|ui| {
                            let msg = match &tab.search {
                                Some(s) if s.running => "Đang tìm…",
                                Some(_) => "Không tìm thấy mục nào",
                                None if tab.filter.is_empty() => "Thư mục trống",
                                None => "Không có mục nào khớp bộ lọc. Nhấn Enter để tìm trong thư mục con",
                            };
                            ui.label(egui::RichText::new(msg).color(p.text_weak));
                        });
                    } else {
                        file_table(
                            ui,
                            tab,
                            index,
                            maximize_state == Some(true),
                            hidden,
                            places,
                            &mut out,
                        );
                    }
                });

                // --- dòng trạng thái của pane
                ui.horizontal(|ui| {
                    let (dirs, files) = tab.counts();
                    let (n_sel, size) = tab.selected_size();
                    let mut s = format!("{dirs} thư mục · {files} file");
                    if n_sel > 0 {
                        s += &format!("   |   Đã chọn {n_sel}");
                        if size > 0 {
                            s += &format!(" ({})", fs_util::format_size(size));
                        }
                    }
                    ui.label(egui::RichText::new(s).small().color(p.text_weak));
                });
            });
    });

    if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(resp.response.rect) {
        out.activated = true;
    }
    out
}

fn file_table(
    ui: &mut egui::Ui,
    tab: &mut Tab,
    index: usize,
    wide: bool,
    hidden: bool,
    places: &Places,
    out: &mut PaneOutput,
) {
    let p = theme::current(ui);
    let row_h = 28.0;
    let searching = tab.search.is_some();
    let mut builder = TableBuilder::new(ui)
        .id_salt(("table", index, wide, searching))
        .striped(false)
        .resizable(true)
        .sense(egui::Sense::click())
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::remainder().at_least(120.0).clip(true))
        .column(
            Column::initial(if searching { 130.0 } else { 64.0 })
                .at_least(40.0)
                .clip(true),
        )
        .column(Column::initial(84.0).at_least(56.0).clip(true))
        .column(Column::initial(128.0).at_least(80.0).clip(true));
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
        .header(26.0, |mut header| {
            for (key, label, right) in [
                (SortKey::Name, "Tên", false),
                (
                    SortKey::Ext,
                    if searching { "Nằm trong" } else { "Loại" },
                    false,
                ),
                (SortKey::Size, "Kích thước", true),
                (SortKey::Modified, "Ngày sửa (UTC)", false),
            ] {
                header.col(|ui| {
                    let active = tab.sort_key == key;
                    let arrow = if active {
                        if tab.sort_asc { "  ▲" } else { "  ▼" }
                    } else {
                        ""
                    };
                    let text = egui::RichText::new(format!("{label}{arrow}"))
                        .size(12.5)
                        .color(if active { p.text } else { p.text_weak });
                    let layout = if right {
                        egui::Layout::right_to_left(egui::Align::Center)
                    } else {
                        egui::Layout::left_to_right(egui::Align::Center)
                    };
                    ui.with_layout(layout, |ui| {
                        if ui.add(egui::Button::new(text).frame(false)).clicked() {
                            sort_click = Some(key);
                        }
                    });
                });
            }
        })
        .body(|body| {
            body.rows(row_h, tab.view.len(), |mut row| {
                let i = row.index();
                let e = &tab.view[i];
                let selected = tab.selected.contains(&e.path);
                let is_cursor = tab.cursor == Some(i);
                row.set_selected(selected || (tab.selected.is_empty() && is_cursor));
                let ext = e.extension();
                let name_color = if e.hidden { p.text_weak } else { p.text };

                row.col(|ui| {
                    ui.add_space(4.0);
                    let icon = if e.is_dir {
                        Icon::Folder
                    } else {
                        Icon::File(&ext)
                    };
                    widgets::icon(ui, icon, 18.0);
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(&e.name).color(name_color))
                            .selectable(false)
                            .truncate(),
                    )
                    .on_hover_text(e.path.to_string_lossy());
                });
                row.col(|ui| {
                    let kind = if let Some(search) = &tab.search {
                        let rel = search.relative_parent(&e.path);
                        if rel.is_empty() { ".".to_owned() } else { rel }
                    } else if e.is_dir {
                        "Thư mục".to_owned()
                    } else {
                        ext.to_uppercase()
                    };
                    ui.add(
                        egui::Label::new(egui::RichText::new(kind).size(12.5).color(p.text_weak))
                            .selectable(false),
                    );
                });
                row.col(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.0);
                        let s = if e.is_dir {
                            String::new()
                        } else {
                            fs_util::format_size(e.size)
                        };
                        ui.add(
                            egui::Label::new(egui::RichText::new(s).size(12.5).color(p.text_weak))
                                .selectable(false),
                        );
                    });
                });
                row.col(|ui| {
                    ui.add_space(6.0);
                    let t = fs_util::format_time(e.modified);
                    ui.add(
                        egui::Label::new(egui::RichText::new(t).size(12.5).color(p.text_weak))
                            .selectable(false),
                    );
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
                let is_dir = tab.view[i].is_dir;
                let path = tab.view[i].path.clone();
                let searching = tab.search.is_some();
                let archive = !is_dir && crate::archive::is_archive(&path);
                resp.context_menu(|ui| {
                    ui.set_min_width(220.0);
                    if archive {
                        let here =
                            format!("Giải nén vào \"{}\"", crate::archive::folder_name(&path));
                        if ui.add(egui::Button::new(here).frame(false)).clicked() {
                            ctx_req = Some(Request::Extract { to_other: false });
                            ui.close();
                        }
                        if ui
                            .add(egui::Button::new("Giải nén sang pane kia").frame(false))
                            .clicked()
                        {
                            ctx_req = Some(Request::Extract { to_other: true });
                            ui.close();
                        }
                        ui.separator();
                    }
                    if searching {
                        if ui
                            .add(egui::Button::new("Mở thư mục chứa").frame(false))
                            .clicked()
                        {
                            ctx_req = Some(Request::Reveal(path.clone()));
                            ui.close();
                        }
                        ui.separator();
                    }
                    for (label, key, make) in [
                        ("Mở", "Enter", 0),
                        ("Đổi tên", "F2", 1),
                        ("Sao chép sang pane kia", "F5", 2),
                        ("Di chuyển sang pane kia", "F6", 3),
                        ("Đưa vào Thùng rác", "Del", 4),
                    ] {
                        let btn = egui::Button::new(label).shortcut_text(key).frame(false);
                        if ui.add(btn).clicked() {
                            ctx_req = Some(match make {
                                0 => Request::Open(i),
                                1 => Request::Rename,
                                2 => Request::Copy,
                                3 => Request::Move,
                                _ => Request::Trash,
                            });
                            ui.close();
                        }
                        if make == 0 || make == 3 {
                            ui.separator();
                        }
                        if make == 0 && is_dir {
                            let label = if places.is_pinned(&path) {
                                "Bỏ ghim"
                            } else {
                                "Ghim vào Truy cập nhanh"
                            };
                            if ui
                                .add(egui::Button::new(label).shortcut_text("").frame(false))
                                .clicked()
                            {
                                ctx_req = Some(Request::TogglePin(path.clone()));
                                ui.close();
                            }
                            ui.separator();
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
        let p = theme::current(ui);
        self.poll_job();
        self.poll_incoming(&ctx);
        let hidden = self.state.show_hidden;
        for pane in &mut self.state.panes {
            let tab = pane.tab_mut();
            if !tab.loaded {
                tab.reload(hidden);
            }
            for tab in &mut pane.tabs {
                let Some(search) = &mut tab.search else {
                    continue;
                };
                if search.poll() {
                    tab.apply_view(hidden);
                }
                if tab.search.as_ref().is_some_and(|s| s.running) {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
        self.track_visits();
        self.keyboard(&ctx);

        let bar = |fill| {
            egui::Frame::new()
                .fill(fill)
                .inner_margin(egui::Margin::symmetric(10, 6))
        };
        egui::Panel::top("toolbar")
            .frame(bar(p.surface))
            .exact_size(44.0)
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("function_bar")
            .frame(bar(p.surface))
            .exact_size(42.0)
            .show(ui, |ui| self.function_bar(ui));
        if self.state.show_tree {
            egui::Panel::left("tree")
                .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin {
                    left: 8,
                    right: 4,
                    top: 8,
                    bottom: 8,
                }))
                .resizable(true)
                .default_size(250.0)
                .show(ui, |ui| {
                    let current = self.active_tab().path.clone();
                    let hidden = self.state.show_hidden;
                    let out = self.tree.ui(ui, &current, hidden, &mut self.state.places);
                    if let Some(path) = out.navigate {
                        self.active_tab_mut().navigate(path, hidden);
                    }
                    if let Some(path) = out.new_tab {
                        let pane = &mut self.state.panes[self.state.active_pane];
                        pane.tabs.insert(pane.active + 1, Tab::new(path, hidden));
                        pane.active += 1;
                    }
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| self.panes(ui));

        self.dialogs(&ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12)) {
            self.diag.open = !self.diag.open;
        }
        self.diag.ui(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.state);
    }
}

fn palette_of(ctx: &egui::Context) -> theme::Palette {
    theme::palette(ctx.global_style().visuals.dark_mode)
}

/// Dòng trạng thái tìm kiếm phía trên danh sách: tiến độ, nút dừng / thoát,
/// hoặc gợi ý nhấn Enter khi đang lọc.
fn search_bar(ui: &mut egui::Ui, tab: &mut Tab, hidden: bool, p: &theme::Palette) {
    let mut end = false;
    let mut stop = false;
    if let Some(s) = &tab.search {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let text = if s.running {
                format!(
                    "Đang tìm \"{}\" trong thư mục con… {} kết quả, đã duyệt {} thư mục",
                    s.query.trim(),
                    s.results.len(),
                    s.scanned
                )
            } else if s.truncated {
                format!(
                    "Hiện {} kết quả đầu tiên cho \"{}\". Hãy gõ từ khoá cụ thể hơn",
                    s.results.len(),
                    s.query.trim()
                )
            } else {
                format!(
                    "Tìm thấy {} kết quả cho \"{}\" trong {} thư mục",
                    s.results.len(),
                    s.query.trim(),
                    s.scanned
                )
            };
            if s.running {
                ui.spinner();
            }
            ui.label(egui::RichText::new(text).small().color(p.text));
            if s.running && ui.small_button("Dừng").clicked() {
                stop = true;
            }
            if ui.small_button("Thoát tìm kiếm").clicked() {
                end = true;
            }
        });
    } else if !tab.filter.trim().is_empty() {
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new("Nhấn Enter để tìm cả trong thư mục con")
                .small()
                .color(p.text_weak),
        );
    }
    if stop && let Some(s) = &mut tab.search {
        s.stop();
    }
    if end {
        tab.filter.clear();
        tab.end_search(hidden);
    }
}
