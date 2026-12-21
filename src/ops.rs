//! Thao tác file chạy ở luồng nền để không làm đơ giao diện.
//!
//! Nguyên tắc an toàn: không bao giờ ghi đè mục đã tồn tại ở đích; xoá thì đưa vào Thùng rác.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use eframe::egui;

#[derive(Clone, Debug)]
pub enum Job {
    Copy {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    },
    Move {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    },
    Trash {
        targets: Vec<PathBuf>,
    },
    /// Giải nén mỗi file vào một thư mục mới trong `dest_dir`
    /// (`None`: ngay cạnh từng file nén).
    Extract {
        archives: Vec<PathBuf>,
        dest_dir: Option<PathBuf>,
    },
}

impl Job {
    pub fn describe(&self) -> String {
        match self {
            Job::Copy { sources, dest_dir } => {
                format!("Sao chép {} mục tới {}", sources.len(), dest_dir.display())
            }
            Job::Move { sources, dest_dir } => {
                format!("Di chuyển {} mục tới {}", sources.len(), dest_dir.display())
            }
            Job::Trash { targets } => format!("Đưa {} mục vào Thùng rác", targets.len()),
            Job::Extract { archives, dest_dir } => match dest_dir {
                Some(d) => format!("Giải nén {} file vào {}", archives.len(), d.display()),
                None => format!("Giải nén {} file", archives.len()),
            },
        }
    }

    /// Các mục mà thao tác tác động tới (để hiện trong hộp xác nhận).
    pub fn items(&self) -> &[PathBuf] {
        match self {
            Job::Copy { sources, .. } | Job::Move { sources, .. } => sources,
            Job::Trash { targets } => targets,
            Job::Extract { archives, .. } => archives,
        }
    }
}

pub struct JobResult {
    pub done: usize,
    pub errors: Vec<String>,
}

/// Chạy `job` ở luồng riêng; gọi `ctx.request_repaint()` khi xong.
pub fn spawn(job: Job, ctx: egui::Context) -> Receiver<JobResult> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = run(job);
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    rx
}

fn run(job: Job) -> JobResult {
    let mut done = 0;
    let mut errors = Vec::new();
    match job {
        Job::Copy { sources, dest_dir } => {
            for src in sources {
                match copy_into(&src, &dest_dir) {
                    Ok(()) => done += 1,
                    Err(e) => errors.push(format!("{}: {e}", src.display())),
                }
            }
        }
        Job::Move { sources, dest_dir } => {
            for src in sources {
                match move_into(&src, &dest_dir) {
                    Ok(()) => done += 1,
                    Err(e) => errors.push(format!("{}: {e}", src.display())),
                }
            }
        }
        Job::Extract { archives, dest_dir } => {
            for a in archives {
                let dir = dest_dir
                    .clone()
                    .or_else(|| a.parent().map(Path::to_path_buf))
                    .unwrap_or_default();
                match crate::archive::extract(&a, &dir) {
                    Ok(_) => done += 1,
                    Err(e) => errors.push(format!("{}: {e}", a.display())),
                }
            }
        }
        Job::Trash { targets } => {
            for t in targets {
                match trash::delete(&t) {
                    Ok(()) => done += 1,
                    Err(e) => errors.push(format!("{}: {e}", t.display())),
                }
            }
        }
    }
    JobResult { done, errors }
}

fn dest_for(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::other("không có tên file"))?;
    let dest = dest_dir.join(name);
    if dest.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "đích đã tồn tại, bỏ qua",
        ));
    }
    if src.is_dir() && is_inside(dest_dir, src) {
        return Err(io::Error::other(
            "không thể chép/chuyển thư mục vào chính nó",
        ));
    }
    Ok(dest)
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    match (child.canonicalize(), parent.canonicalize()) {
        (Ok(c), Ok(p)) => c.starts_with(p),
        _ => child.starts_with(parent),
    }
}

pub fn copy_into(src: &Path, dest_dir: &Path) -> io::Result<()> {
    let dest = dest_for(src, dest_dir)?;
    copy_recursive(src, &dest)
}

fn copy_recursive(src: &Path, dest: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.is_dir() {
        fs::create_dir(dest)?;
        for item in fs::read_dir(src)? {
            let item = item?;
            copy_recursive(&item.path(), &dest.join(item.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(src, dest).map(|_| ())
    }
}

pub fn move_into(src: &Path, dest_dir: &Path) -> io::Result<()> {
    let dest = dest_for(src, dest_dir)?;
    match fs::rename(src, &dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Khác ổ đĩa: chép xong mới xoá nguồn.
            copy_recursive(src, &dest)?;
            if src.is_dir() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            }
        }
    }
}

/// Đổi tên tại chỗ (chạy đồng bộ, rất nhanh).
pub fn rename(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    validate_name(new_name)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("không đổi tên được ổ gốc"))?;
    let dest = parent.join(new_name);
    if dest.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "tên này đã tồn tại",
        ));
    }
    fs::rename(path, &dest)?;
    Ok(dest)
}

pub fn new_folder(parent: &Path, name: &str) -> io::Result<PathBuf> {
    validate_name(name)?;
    let dest = parent.join(name);
    fs::create_dir(&dest)?;
    Ok(dest)
}

fn validate_name(name: &str) -> io::Result<()> {
    const BAD: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || name.contains(BAD) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "tên không hợp lệ",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mutifolder-ops-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn copy_move_rename() {
        let root = tmp("cmr");
        let a = root.join("a");
        let b = root.join("b");
        fs::create_dir_all(a.join("inner")).unwrap();
        fs::write(a.join("inner/f.txt"), b"x").unwrap();
        fs::create_dir(&b).unwrap();

        copy_into(&a, &b).unwrap();
        assert!(b.join("a/inner/f.txt").is_file());
        // Không ghi đè.
        assert!(copy_into(&a, &b).is_err());
        // Không chép vào chính nó.
        assert!(copy_into(&a, &a.join("inner")).is_err());

        let moved_src = root.join("m.txt");
        fs::write(&moved_src, b"m").unwrap();
        move_into(&moved_src, &b).unwrap();
        assert!(!moved_src.exists() && b.join("m.txt").is_file());

        let renamed = rename(&b.join("m.txt"), "n.txt").unwrap();
        assert!(renamed.ends_with("n.txt") && renamed.is_file());
        assert!(rename(&renamed, "bad/name").is_err());

        new_folder(&root, "new").unwrap();
        assert!(root.join("new").is_dir());

        fs::remove_dir_all(&root).unwrap();
    }
}
