//! Tìm file theo tên trong thư mục và mọi thư mục con, chạy ở luồng riêng.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use unicode_normalization::UnicodeNormalization;

use crate::fs_util::{self, Entry};

/// Dừng sau chừng này kết quả, tránh danh sách quá dài khi từ khoá quá chung.
pub const MAX_RESULTS: usize = 5000;

/// Chuẩn hoá để so khớp: chữ thường, bỏ dấu tiếng Việt ("Thuật ngữ" khớp "thuat ngu").
pub fn fold(s: &str) -> String {
    s.nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| match c {
            'đ' | 'Đ' => 'd',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

enum Msg {
    Found(Vec<Entry>),
    Progress(usize),
    Done,
}

pub struct Search {
    pub query: String,
    pub root: PathBuf,
    pub results: Vec<Entry>,
    /// Số thư mục đã duyệt.
    pub scanned: usize,
    pub running: bool,
    /// Đã dừng vì chạm giới hạn kết quả.
    pub truncated: bool,
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
}

impl Search {
    pub fn start(root: PathBuf, query: String, show_hidden: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let needle = fold(query.trim());
        let start = root.clone();
        std::thread::spawn(move || {
            walk(&start, &needle, show_hidden, &stop, |m| tx.send(m).is_ok());
        });
        Self {
            query,
            root,
            results: Vec::new(),
            scanned: 0,
            running: true,
            truncated: false,
            rx,
            cancel,
        }
    }

    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.running = false;
    }

    /// Nhận kết quả mới từ luồng tìm kiếm. Trả về `true` nếu có thay đổi.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                Ok(Msg::Found(batch)) => {
                    self.results.extend(batch);
                    if self.results.len() >= MAX_RESULTS {
                        self.results.truncate(MAX_RESULTS);
                        self.truncated = true;
                        self.stop();
                    }
                    changed = true;
                }
                Ok(Msg::Progress(n)) => {
                    self.scanned = n;
                    changed = true;
                }
                Ok(Msg::Done) | Err(TryRecvError::Disconnected) => {
                    changed |= self.running;
                    self.running = false;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        changed
    }

    /// Thư mục chứa kết quả, tính từ gốc tìm kiếm (rỗng nếu nằm ngay trong gốc).
    pub fn relative_parent(&self, path: &Path) -> String {
        path.parent()
            .and_then(|p| p.strip_prefix(&self.root).ok())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Duyệt theo chiều rộng: kết quả ở gần thư mục gốc hiện ra trước.
fn walk(
    root: &Path,
    needle: &str,
    show_hidden: bool,
    cancel: &AtomicBool,
    mut send: impl FnMut(Msg) -> bool,
) {
    let mut queue = VecDeque::from([root.to_path_buf()]);
    let mut batch = Vec::new();
    let mut found = 0usize;
    let mut scanned = 0usize;
    let mut last_send = Instant::now();
    while let Some(dir) = queue.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(items) = fs::read_dir(&dir) else {
            continue;
        };
        scanned += 1;
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let Ok(own) = item.metadata() else { continue };
            let ft = own.file_type();
            if !show_hidden && fs_util::is_hidden(&name, Some(&own)) {
                continue;
            }
            // Không đi theo symlink/junction: tránh vòng lặp và tránh quét trùng.
            let is_dir = ft.is_dir() && !ft.is_symlink();
            if is_dir {
                queue.push_back(item.path());
            }
            if fold(&name).contains(needle) {
                batch.push(Entry {
                    path: item.path(),
                    is_dir: ft.is_dir(),
                    size: if ft.is_dir() { 0 } else { own.len() },
                    modified: own.modified().ok(),
                    hidden: fs_util::is_hidden(&name, Some(&own)),
                    name,
                });
                found += 1;
            }
        }
        if last_send.elapsed() > Duration::from_millis(150) || found >= MAX_RESULTS {
            if !batch.is_empty() && !send(Msg::Found(std::mem::take(&mut batch))) {
                return;
            }
            if !send(Msg::Progress(scanned)) {
                return;
            }
            last_send = Instant::now();
            if found >= MAX_RESULTS {
                break;
            }
        }
    }
    if !batch.is_empty() {
        send(Msg::Found(batch));
    }
    send(Msg::Progress(scanned));
    send(Msg::Done);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_removes_vietnamese_marks() {
        assert_eq!(fold("Thuật ngữ tiếng Anh MEP"), "thuat ngu tieng anh mep");
        assert_eq!(fold("ĐƯỜNG Đi"), "duong di");
    }

    #[test]
    fn finds_nested_files() {
        let root = std::env::temp_dir().join(format!("mf-search-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/Báo cáo.pdf"), b"x").unwrap();
        fs::write(root.join("khac.txt"), b"x").unwrap();
        let mut s = Search::start(root.clone(), "bao cao".into(), false);
        let t = Instant::now();
        while s.running && t.elapsed() < Duration::from_secs(5) {
            s.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(s.results.len(), 1);
        assert_eq!(s.results[0].name, "Báo cáo.pdf");
        assert_eq!(
            s.relative_parent(&s.results[0].path),
            Path::new("a").join("b").to_string_lossy()
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
