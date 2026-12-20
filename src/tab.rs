//! Một tab = một thư mục đang mở, kèm lịch sử, sắp xếp, lọc và vùng chọn.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fs_util::{self, Entry};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKey {
    Name,
    Ext,
    Size,
    Modified,
}

#[derive(Serialize, Deserialize)]
pub struct Tab {
    pub path: PathBuf,
    pub sort_key: SortKey,
    pub sort_asc: bool,

    #[serde(skip)]
    back: Vec<PathBuf>,
    #[serde(skip)]
    forward: Vec<PathBuf>,
    /// Toàn bộ mục trong thư mục (chưa lọc).
    #[serde(skip)]
    all: Vec<Entry>,
    /// Các mục đang hiển thị (đã lọc + sắp xếp).
    #[serde(skip)]
    pub view: Vec<Entry>,
    #[serde(skip)]
    pub selected: HashSet<PathBuf>,
    /// Chỉ số con trỏ bàn phím trong `view`.
    #[serde(skip)]
    pub cursor: Option<usize>,
    /// Mốc cho Shift+click.
    #[serde(skip)]
    anchor: Option<usize>,
    #[serde(skip)]
    pub filter: String,
    #[serde(skip)]
    pub address: String,
    /// Đang gõ đường dẫn (thay cho breadcrumb).
    #[serde(skip)]
    pub editing_address: bool,
    #[serde(skip)]
    pub error: Option<String>,
    /// Yêu cầu cuộn tới con trỏ ở khung hình kế tiếp.
    #[serde(skip)]
    pub scroll_to_cursor: bool,
    /// Tìm kiếm trong cả thư mục con đang chạy hoặc đã xong. Khi có, danh sách hiển thị kết quả tìm.
    #[serde(skip)]
    pub search: Option<crate::search::Search>,
    /// Đã đọc thư mục chưa. Tab chưa xem tới sẽ chỉ được đọc khi được mở.
    #[serde(skip)]
    pub loaded: bool,
}

impl Tab {
    pub fn new(path: PathBuf, show_hidden: bool) -> Self {
        let mut tab = Self {
            path,
            sort_key: SortKey::Name,
            sort_asc: true,
            back: Vec::new(),
            forward: Vec::new(),
            all: Vec::new(),
            view: Vec::new(),
            selected: HashSet::new(),
            cursor: None,
            anchor: None,
            filter: String::new(),
            address: String::new(),
            editing_address: false,
            error: None,
            scroll_to_cursor: false,
            loaded: false,
            search: None,
        };
        tab.reload(show_hidden);
        tab
    }

    /// Bản sao mở cùng thư mục, cùng kiểu sắp xếp (dùng cho "tab mới").
    pub fn duplicate(&self, show_hidden: bool) -> Self {
        let mut t = Self::new(self.path.clone(), show_hidden);
        t.sort_key = self.sort_key;
        t.sort_asc = self.sort_asc;
        t.apply_view(show_hidden);
        t
    }

    pub fn title(&self) -> String {
        fs_util::display_name(&self.path)
    }

    /// Đọc lại thư mục hiện tại. Giữ vùng chọn với các mục còn tồn tại.
    pub fn reload(&mut self, show_hidden: bool) {
        self.loaded = true;
        self.address = self.path.to_string_lossy().into_owned();
        match fs_util::read_dir(&self.path) {
            Ok(entries) => {
                self.all = entries;
                self.error = None;
            }
            Err(e) => {
                self.all.clear();
                self.error = Some(format!("Không đọc được thư mục: {e}"));
            }
        }
        if let Some(search) = &mut self.search {
            // Bỏ các kết quả vừa bị xoá / di chuyển.
            search.results.retain(|e| e.path.exists());
        }
        self.apply_view(show_hidden);
        let existing: HashSet<&PathBuf> = self.view.iter().map(|e| &e.path).collect();
        self.selected.retain(|p| existing.contains(p));
    }

    /// Áp dụng lọc + sắp xếp lên `all` để ra `view`.
    pub fn apply_view(&mut self, show_hidden: bool) {
        let mut view: Vec<Entry> = if let Some(search) = &self.search {
            search.results.clone()
        } else {
            let needle = crate::search::fold(self.filter.trim());
            self.all
                .iter()
                .filter(|e| show_hidden || !e.hidden)
                .filter(|e| needle.is_empty() || crate::search::fold(&e.name).contains(&needle))
                .cloned()
                .collect()
        };

        let key = self.sort_key;
        let asc = self.sort_asc;
        let searching = self.search.is_some();
        view.sort_by(|a, b| {
            // Thư mục luôn đứng trước file.
            b.is_dir.cmp(&a.is_dir).then_with(|| {
                let ord = match key {
                    SortKey::Name => natural_cmp(&a.name, &b.name),
                    // Khi tìm kiếm, cột thứ hai là thư mục chứa: sắp theo đường dẫn.
                    SortKey::Ext if searching => a
                        .path
                        .parent()
                        .cmp(&b.path.parent())
                        .then_with(|| natural_cmp(&a.name, &b.name)),
                    SortKey::Ext => a
                        .extension()
                        .cmp(&b.extension())
                        .then_with(|| natural_cmp(&a.name, &b.name)),
                    SortKey::Size => a.size.cmp(&b.size),
                    SortKey::Modified => a.modified.cmp(&b.modified),
                };
                if asc { ord } else { ord.reverse() }
            })
        });
        self.view = view;
        if let Some(c) = self.cursor {
            self.cursor = if self.view.is_empty() {
                None
            } else {
                Some(c.min(self.view.len() - 1))
            };
        }
    }

    pub fn set_sort(&mut self, key: SortKey, show_hidden: bool) {
        if self.sort_key == key {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_key = key;
            self.sort_asc = true;
        }
        self.apply_view(show_hidden);
    }

    /// Mở thư mục mới, ghi vào lịch sử.
    pub fn navigate(&mut self, path: PathBuf, show_hidden: bool) {
        if path == self.path {
            self.reload(show_hidden);
            return;
        }
        let from = std::mem::replace(&mut self.path, path);
        self.back.push(from.clone());
        self.forward.clear();
        self.enter_loaded(show_hidden, Some(&from));
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn go_back(&mut self, show_hidden: bool) {
        if let Some(prev) = self.back.pop() {
            let from = std::mem::replace(&mut self.path, prev);
            self.forward.push(from.clone());
            self.enter_loaded(show_hidden, Some(&from));
        }
    }

    pub fn go_forward(&mut self, show_hidden: bool) {
        if let Some(next) = self.forward.pop() {
            let from = std::mem::replace(&mut self.path, next);
            self.back.push(from.clone());
            self.enter_loaded(show_hidden, Some(&from));
        }
    }

    pub fn go_up(&mut self, show_hidden: bool) {
        if let Some(parent) = self.path.parent().map(Path::to_path_buf) {
            self.navigate(parent, show_hidden);
        }
    }

    /// Sau khi đổi thư mục: xoá chọn, bỏ lọc, đặt con trỏ vào thư mục vừa rời (nếu có).
    fn enter_loaded(&mut self, show_hidden: bool, came_from: Option<&Path>) {
        self.selected.clear();
        self.filter.clear();
        self.search = None;
        self.anchor = None;
        self.reload(show_hidden);
        self.cursor = came_from
            .and_then(|from| self.view.iter().position(|e| e.path == from))
            .or(if self.view.is_empty() { None } else { Some(0) });
        self.scroll_to_cursor = true;
    }

    /// Bắt đầu tìm `filter` trong thư mục hiện tại và mọi thư mục con.
    pub fn start_search(&mut self, show_hidden: bool) {
        if self.filter.trim().is_empty() {
            return;
        }
        self.search = Some(crate::search::Search::start(
            self.path.clone(),
            self.filter.clone(),
            show_hidden,
        ));
        self.selected.clear();
        self.cursor = None;
        self.apply_view(show_hidden);
    }

    /// Thoát chế độ tìm kiếm, quay lại danh sách của thư mục hiện tại.
    pub fn end_search(&mut self, show_hidden: bool) {
        if self.search.take().is_some() {
            self.selected.clear();
            self.cursor = None;
            self.apply_view(show_hidden);
        }
    }

    /// Mở thư mục chứa `path` và chọn sẵn mục đó.
    pub fn reveal(&mut self, path: &Path, show_hidden: bool) {
        if let Some(parent) = path.parent() {
            self.navigate(parent.to_path_buf(), show_hidden);
            if let Some(i) = self.view.iter().position(|e| e.path == path) {
                self.selected.clear();
                self.selected.insert(path.to_path_buf());
                self.cursor = Some(i);
                self.scroll_to_cursor = true;
            }
        }
    }

    /// Mở mục: thư mục thì vào, file thì mở bằng ứng dụng mặc định của hệ điều hành.
    pub fn activate(&mut self, index: usize, show_hidden: bool) -> Option<String> {
        let entry = self.view.get(index)?.clone();
        if entry.is_dir {
            self.navigate(entry.path, show_hidden);
            None
        } else {
            open::that_detached(&entry.path)
                .err()
                .map(|e| format!("Không mở được {}: {e}", entry.name))
        }
    }

    /// Xử lý click chuột với Ctrl/Shift giống Explorer.
    pub fn click(&mut self, index: usize, ctrl: bool, shift: bool) {
        let Some(path) = self.view.get(index).map(|e| e.path.clone()) else {
            return;
        };
        if shift {
            let start = self.anchor.unwrap_or(index);
            let (lo, hi) = if start <= index {
                (start, index)
            } else {
                (index, start)
            };
            if !ctrl {
                self.selected.clear();
            }
            for e in &self.view[lo..=hi] {
                self.selected.insert(e.path.clone());
            }
        } else if ctrl {
            if !self.selected.remove(&path) {
                self.selected.insert(path);
            }
            self.anchor = Some(index);
        } else {
            self.selected.clear();
            self.selected.insert(path);
            self.anchor = Some(index);
        }
        self.cursor = Some(index);
    }

    /// Di chuyển con trỏ bằng bàn phím (delta có thể âm).
    pub fn move_cursor(&mut self, delta: isize, shift: bool) {
        if self.view.is_empty() {
            return;
        }
        let last = self.view.len() as isize - 1;
        let cur = self.cursor.map(|c| c as isize).unwrap_or(-1);
        let next = (cur + delta).clamp(0, last) as usize;
        self.click(next, false, shift);
        self.scroll_to_cursor = true;
    }

    pub fn select_all(&mut self) {
        self.selected = self.view.iter().map(|e| e.path.clone()).collect();
    }

    /// Các mục sẽ bị tác động bởi thao tác file: vùng chọn, hoặc mục dưới con trỏ nếu chưa chọn gì.
    pub fn targets(&self) -> Vec<PathBuf> {
        if !self.selected.is_empty() {
            let mut v: Vec<PathBuf> = self
                .view
                .iter()
                .filter(|e| self.selected.contains(&e.path))
                .map(|e| e.path.clone())
                .collect();
            if v.is_empty() {
                v = self.selected.iter().cloned().collect();
            }
            v
        } else {
            self.cursor
                .and_then(|c| self.view.get(c))
                .map(|e| vec![e.path.clone()])
                .unwrap_or_default()
        }
    }

    /// (số thư mục, số file) đang hiển thị.
    pub fn counts(&self) -> (usize, usize) {
        let dirs = self.view.iter().filter(|e| e.is_dir).count();
        (dirs, self.view.len() - dirs)
    }

    pub fn selected_size(&self) -> (usize, u64) {
        self.view
            .iter()
            .filter(|e| self.selected.contains(&e.path))
            .fold((0, 0), |(n, s), e| (n + 1, s + e.size))
    }
}

/// So sánh "tự nhiên", không phân biệt hoa thường: file2 < file10.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    bi.next();
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn natural_order() {
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_cmp("File", "file"), Ordering::Equal);
        assert_eq!(natural_cmp("a", "b"), Ordering::Less);
        assert_eq!(natural_cmp("img010", "img9"), Ordering::Greater);
    }

    #[test]
    fn navigate_and_history() {
        let root = std::env::temp_dir().join(format!("mutifolder-test-{}", std::process::id()));
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(root.join("a.txt"), b"hi").unwrap();

        let mut tab = Tab::new(root.clone(), false);
        assert_eq!(tab.view.len(), 2);
        assert!(tab.view[0].is_dir, "thư mục phải đứng trước file");

        tab.navigate(sub.clone(), false);
        assert_eq!(tab.path, sub);
        tab.go_up(false);
        assert_eq!(tab.path, root);
        assert_eq!(
            tab.cursor.map(|c| tab.view[c].path.clone()),
            Some(sub.clone())
        );
        tab.go_back(false);
        assert_eq!(tab.path, sub);
        tab.go_forward(false);
        assert_eq!(tab.path, root);

        std::fs::remove_dir_all(&root).unwrap();
    }
}
