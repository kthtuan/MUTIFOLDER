//! Thư mục đã ghim và thống kê thư mục hay mở (được lưu giữa các lần mở app).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Giới hạn số thư mục được đếm lượt mở, tránh file cấu hình phình to.
const MAX_TRACKED: usize = 300;

#[derive(Default, Serialize, Deserialize)]
pub struct Places {
    pinned: Vec<PathBuf>,
    visits: HashMap<PathBuf, u32>,
    /// Tăng mỗi khi dữ liệu đổi, để thanh bên biết lúc cần tính lại.
    #[serde(skip)]
    revision: u64,
}

impl Places {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn pinned(&self) -> &[PathBuf] {
        &self.pinned
    }

    pub fn is_pinned(&self, path: &Path) -> bool {
        self.pinned.iter().any(|p| p == path)
    }

    pub fn pin(&mut self, path: PathBuf) {
        if !self.is_pinned(&path) {
            self.pinned.push(path);
            self.revision += 1;
        }
    }

    pub fn unpin(&mut self, path: &Path) {
        self.pinned.retain(|p| p != path);
        self.revision += 1;
    }

    /// Ghim nếu chưa ghim, bỏ ghim nếu đã ghim. Trả về `true` nếu sau thao tác thư mục đang được ghim.
    pub fn toggle(&mut self, path: PathBuf) -> bool {
        if self.is_pinned(&path) {
            self.unpin(&path);
            false
        } else {
            self.pin(path);
            true
        }
    }

    /// Đổi vị trí mục ghim thứ `i` lên (`delta` < 0) hoặc xuống.
    pub fn move_pinned(&mut self, i: usize, delta: isize) {
        let j = i as isize + delta;
        if i < self.pinned.len() && j >= 0 && (j as usize) < self.pinned.len() {
            self.pinned.swap(i, j as usize);
            self.revision += 1;
        }
    }

    pub fn record_visit(&mut self, path: &Path) {
        *self.visits.entry(path.to_path_buf()).or_insert(0) += 1;
        self.revision += 1;
        if self.visits.len() > MAX_TRACKED {
            // Bỏ bớt các thư mục ít mở nhất.
            let mut counts: Vec<u32> = self.visits.values().copied().collect();
            counts.sort_unstable();
            let cutoff = counts[counts.len() - MAX_TRACKED * 3 / 4];
            self.visits.retain(|_, n| *n > cutoff);
        }
    }

    /// Các thư mục hay mở nhất (ít nhất 2 lần), bỏ qua mục đã ghim và mục trong `exclude`.
    pub fn frequent(&self, limit: usize, exclude: &[PathBuf]) -> Vec<PathBuf> {
        let mut v: Vec<(&PathBuf, u32)> = self
            .visits
            .iter()
            .filter(|(p, n)| {
                **n >= 2 && !self.is_pinned(p) && !exclude.contains(p) && p.parent().is_some()
            })
            .map(|(p, n)| (p, *n))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        v.into_iter()
            .filter(|(p, _)| p.is_dir())
            .take(limit)
            .map(|(p, _)| p.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_toggle_and_order() {
        let mut pl = Places::default();
        let (a, b, c) = (
            PathBuf::from("/a"),
            PathBuf::from("/b"),
            PathBuf::from("/c"),
        );
        pl.pin(a.clone());
        pl.pin(b.clone());
        pl.pin(a.clone()); // không bị trùng
        assert_eq!(pl.pinned(), &[a.clone(), b.clone()]);
        assert!(pl.toggle(c.clone()));
        assert!(!pl.toggle(b.clone()));
        assert_eq!(pl.pinned(), &[a.clone(), c.clone()]);
        pl.move_pinned(1, -1);
        assert_eq!(pl.pinned(), &[c.clone(), a.clone()]);
        pl.move_pinned(0, -1); // ngoài phạm vi: không đổi
        assert_eq!(pl.pinned(), &[c, a]);
    }

    #[test]
    fn frequent_folders() {
        let tmp = std::env::temp_dir();
        let one = tmp.join(format!("mf-freq-1-{}", std::process::id()));
        let two = tmp.join(format!("mf-freq-2-{}", std::process::id()));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();

        let mut pl = Places::default();
        for _ in 0..3 {
            pl.record_visit(&one);
        }
        pl.record_visit(&two); // chỉ 1 lần: chưa tính là hay mở
        assert_eq!(pl.frequent(5, &[]), vec![one.clone()]);
        pl.pin(one.clone());
        assert!(
            pl.frequent(5, &[]).is_empty(),
            "mục đã ghim không lặp lại trong Hay mở"
        );

        std::fs::remove_dir_all(&one).unwrap();
        std::fs::remove_dir_all(&two).unwrap();
    }
}
