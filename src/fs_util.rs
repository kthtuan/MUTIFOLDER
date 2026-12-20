//! Đọc thư mục, liệt kê ổ đĩa và định dạng dữ liệu hiển thị.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Một mục (file hoặc thư mục) trong danh sách.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

impl Entry {
    /// Phần mở rộng viết thường, rỗng nếu là thư mục hoặc không có.
    pub fn extension(&self) -> String {
        if self.is_dir {
            return String::new();
        }
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }
}

/// Đọc nội dung một thư mục. Mục nào không đọc được metadata vẫn được giữ lại với giá trị mặc định.
pub fn read_dir(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        let item_path = item.path();
        // metadata() đi theo symlink để biết đích là thư mục hay file.
        let meta = fs::metadata(&item_path).or_else(|_| item.metadata());
        let (is_dir, size, modified) = match &meta {
            Ok(m) => (
                m.is_dir(),
                if m.is_dir() { 0 } else { m.len() },
                m.modified().ok(),
            ),
            Err(_) => (false, 0, None),
        };
        // Thuộc tính ẩn phải lấy từ chính mục này, không theo liên kết: các junction cũ của
        // Windows như "Documents and Settings", "My Documents" là ẩn + hệ thống (Explorer cũng
        // ẩn chúng), còn thư mục đích của chúng thì không.
        let own = item.metadata();
        let hidden = is_hidden(&name, own.as_ref().ok().or(meta.as_ref().ok()));
        out.push(Entry {
            name,
            path: item_path,
            is_dir,
            size,
            modified,
            hidden,
        });
    }
    Ok(out)
}

/// Chỉ lấy thư mục con (dùng cho cây thư mục), đã sắp theo tên.
pub fn sub_dirs(path: &Path, show_hidden: bool) -> Vec<PathBuf> {
    let mut dirs: Vec<Entry> = read_dir(path)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir && (show_hidden || !e.hidden))
        .collect();
    dirs.sort_by_key(|e| e.name.to_lowercase());
    dirs.into_iter().map(|e| e.path).collect()
}

#[cfg(windows)]
pub fn is_hidden(name: &str, meta: Option<&fs::Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    let attr_hidden = meta
        .map(|m| m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0)
        .unwrap_or(false);
    attr_hidden || name.starts_with('.')
}

#[cfg(not(windows))]
pub fn is_hidden(name: &str, _meta: Option<&fs::Metadata>) -> bool {
    name.starts_with('.')
}

/// Các điểm gốc cho cây thư mục: ổ đĩa trên Windows, `/` trên hệ khác.
pub fn roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLogicalDrives() -> u32;
        }
        // Đọc danh sách ổ từ bitmask của hệ thống: không chạm vào ổ nào, nên không bị treo
        // với ổ mạng mất kết nối, ổ đĩa quang hay đầu đọc thẻ trống.
        // SAFETY: hàm không có tham số và không có điều kiện trước.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| PathBuf::from(format!("{}:\\", (b'A' + i) as char)))
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

/// Thư mục truy cập nhanh: Home, Desktop, Documents, Downloads...
pub fn quick_access() -> Vec<(&'static str, PathBuf)> {
    [
        ("Home", dirs::home_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Documents", dirs::document_dir()),
        ("Downloads", dirs::download_dir()),
        ("Pictures", dirs::picture_dir()),
        ("Music", dirs::audio_dir()),
        ("Videos", dirs::video_dir()),
    ]
    .into_iter()
    .filter_map(|(label, p)| p.filter(|p| p.is_dir()).map(|p| (label, p)))
    .collect()
}

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| {
        roots()
            .into_iter()
            .next()
            .unwrap_or_else(|| PathBuf::from("."))
    })
}

/// Tên hiển thị của một đường dẫn (tên thư mục cuối, hoặc chính nó nếu là gốc ổ đĩa).
pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Định dạng thời gian theo giờ UTC, dạng `YYYY-MM-DD HH:MM`.
///
/// Dùng phép tính lịch thuần (không thêm crate) — chưa đổi sang múi giờ địa phương.
pub fn format_time(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return String::new() };
    let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) else {
        return String::new();
    };
    let secs = d.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, day) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{day:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// Thuật toán Howard Hinnant: số ngày kể từ 1970-01-01 -> (năm, tháng, ngày).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sizes() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }

    #[test]
    fn times() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(format_time(Some(t)), "2023-11-14 22:13");
        assert_eq!(
            format_time(Some(SystemTime::UNIX_EPOCH)),
            "1970-01-01 00:00"
        );
    }
}
