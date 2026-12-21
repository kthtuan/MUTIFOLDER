//! Giải nén file nén: .zip, .7z, .tar, .tar.gz/.tgz bằng thư viện Rust có sẵn;
//! .rar và định dạng khác qua 7-Zip nếu máy đã cài.
//!
//! Luôn giải nén vào một thư mục mới (không bao giờ ghi đè), và chặn đường dẫn
//! thoát ra ngoài thư mục đích ("zip slip").

use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    /// Chỉ giải nén được khi có 7-Zip.
    External,
}

fn kind(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let k = if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Kind::TarGz
    } else if name.ends_with(".zip") {
        Kind::Zip
    } else if name.ends_with(".7z") {
        Kind::SevenZ
    } else if name.ends_with(".tar") {
        Kind::Tar
    } else if [
        ".rar", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".iso", ".cab",
    ]
    .iter()
    .any(|e| name.ends_with(e))
    {
        Kind::External
    } else {
        return None;
    };
    Some(k)
}

/// File này có phải file nén app giải được (hoặc giải được nhờ 7-Zip) không.
pub fn is_archive(path: &Path) -> bool {
    kind(path).is_some()
}

/// Tên thư mục sẽ tạo khi giải nén: tên file bỏ phần mở rộng nén.
pub fn folder_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_lowercase();
    for ext in [".tar.gz", ".tar.xz", ".tar.bz2"] {
        if lower.ends_with(ext) {
            return name[..name.len() - ext.len()].to_owned();
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_owned(),
        _ => format!("{name} (giải nén)"),
    }
}

/// Thư mục đích chưa tồn tại: "Tên", hoặc "Tên (2)", "Tên (3)"...
fn unique_dir(parent: &Path, name: &str) -> PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|i| parent.join(format!("{name} ({i})")))
        .find(|p| !p.exists())
        .expect("luôn tìm được tên trống")
}

/// Giải nén `archive` vào `dest_dir`. Trả về mục đã tạo.
///
/// Nếu bên trong file nén chỉ có một thư mục (hoặc một file) ở gốc, mục đó được đặt thẳng
/// vào `dest_dir`, tránh cảnh "Hồ sơ/Hồ sơ/...". Ngược lại, tạo thư mục mang tên file nén.
/// Tên trùng thì thêm " (2)", " (3)"... chứ không ghi đè.
pub fn extract(archive: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    let kind = kind(archive).ok_or_else(|| io::Error::other("không phải file nén được hỗ trợ"))?;
    // Giải nén vào thư mục tạm (ẩn) ngay trong đích để bước đổi tên sau đó chỉ là rename.
    let tmp = unique_dir(
        dest_dir,
        &format!(".mutifolder-giai-nen-{}", std::process::id()),
    );
    fs::create_dir(&tmp)?;
    let result = match kind {
        Kind::Zip => extract_zip(archive, &tmp),
        Kind::SevenZ => extract_7z(archive, &tmp),
        Kind::Tar => tar::Archive::new(BufReader::new(File::open(archive)?)).unpack(&tmp),
        Kind::TarGz => {
            let gz = flate2::read::GzDecoder::new(BufReader::new(File::open(archive)?));
            tar::Archive::new(gz).unpack(&tmp)
        }
        Kind::External => extract_with_7zip(archive, &tmp),
    };
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let entries: Vec<PathBuf> = fs::read_dir(&tmp)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    let out = if let [single] = entries.as_slice() {
        let name = single
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = unique_name(dest_dir, &name);
        fs::rename(single, &target)?;
        fs::remove_dir(&tmp)?;
        target
    } else {
        let target = unique_dir(dest_dir, &folder_name(archive));
        fs::rename(&tmp, &target)?;
        target
    };
    Ok(out)
}

/// Như `unique_dir` nhưng giữ phần mở rộng cho file: "a.txt" → "a (2).txt".
fn unique_name(parent: &Path, name: &str) -> PathBuf {
    if !parent.join(name).exists() {
        return parent.join(name);
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (2..)
        .map(|i| parent.join(format!("{stem} ({i}){ext}")))
        .find(|p| !p.exists())
        .expect("luôn tìm được tên trống")
}

fn extract_zip(archive: &Path, out: &Path) -> io::Result<()> {
    let mut zip =
        zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    // `extract` bỏ qua đường dẫn không an toàn (tuyệt đối hoặc chứa "..").
    zip.extract(out).map_err(|e| match e {
        zip::result::ZipError::UnsupportedArchive(m) if m.contains("assword") => {
            io::Error::other("file zip có mật khẩu, chưa hỗ trợ")
        }
        e => io::Error::other(e),
    })
}

fn extract_7z(archive: &Path, out: &Path) -> io::Result<()> {
    let root = out.to_path_buf();
    sevenz_rust2::decompress_file_with_extract_fn(archive, out, |entry, reader, dest| {
        let safe = dest.starts_with(&root)
            && !dest
                .strip_prefix(&root)
                .map(|rel| rel.components().any(|c| !matches!(c, Component::Normal(_))))
                .unwrap_or(true);
        if !safe {
            return Err(sevenz_rust2::Error::Other(
                format!("đường dẫn không an toàn: {}", dest.display()).into(),
            ));
        }
        sevenz_rust2::default_entry_extract_fn(entry, reader, dest)
    })
    .map_err(|e| match e {
        sevenz_rust2::Error::PasswordRequired => {
            io::Error::other("file 7z có mật khẩu, chưa hỗ trợ")
        }
        e => io::Error::other(e.to_string()),
    })
}

/// Đường dẫn tới 7-Zip nếu máy đã cài.
fn seven_zip() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join("7-Zip").join("7z.exe"))
        .collect();
    #[cfg(not(windows))]
    let candidates: Vec<PathBuf> = ["/usr/bin/7z", "/usr/bin/7zz", "/usr/local/bin/7z"]
        .iter()
        .map(PathBuf::from)
        .collect();
    candidates.into_iter().find(|p| p.is_file())
}

fn extract_with_7zip(archive: &Path, out: &Path) -> io::Result<()> {
    let exe = seven_zip()
        .ok_or_else(|| io::Error::other("cần cài 7-Zip (7-zip.org) để giải nén định dạng này"))?;
    let mut cmd = std::process::Command::new(exe);
    // x: giữ cấu trúc thư mục; -aos: bỏ qua file trùng tên (không ghi đè); -y: không hỏi.
    cmd.arg("x")
        .arg(archive)
        .arg(format!("-o{}", out.display()))
        .arg("-aos")
        .arg("-y")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "7-Zip báo lỗi (mã {})",
            status.code().unwrap_or(-1)
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mf-arc-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names() {
        assert_eq!(folder_name(Path::new("Báo cáo.zip")), "Báo cáo");
        assert_eq!(folder_name(Path::new("src.tar.gz")), "src");
        assert!(is_archive(Path::new("a.RAR")));
        assert!(!is_archive(Path::new("a.pdf")));
    }

    #[test]
    fn zip_roundtrip_never_overwrites() {
        let d = tmp("zip");
        let zp = d.join("Tài liệu.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&zp).unwrap());
            let opt = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            w.start_file("thư mục/ghi chú.txt", opt).unwrap();
            w.write_all(b"xin chao").unwrap();
            w.finish().unwrap();
        }
        // Chỉ có một thư mục ở gốc: đặt thẳng thư mục đó, không lồng thêm một cấp.
        let out = extract(&zp, &d).unwrap();
        assert_eq!(out, d.join("thư mục"));
        assert_eq!(fs::read(out.join("ghi chú.txt")).unwrap(), b"xin chao");
        // Giải nén lần hai tạo thư mục mới thay vì ghi đè.
        let out2 = extract(&zp, &d).unwrap();
        assert_eq!(out2, d.join("thư mục (2)"));
        // Không để lại thư mục tạm.
        let leftovers = fs::read_dir(&d)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".mutifolder"))
            .count();
        assert_eq!(leftovers, 0);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn targz_roundtrip() {
        let d = tmp("tgz");
        let src = d.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("sub/a.txt"), b"a").unwrap();
        let tgz = d.join("goi.tar.gz");
        {
            let gz = flate2::write::GzEncoder::new(
                File::create(&tgz).unwrap(),
                flate2::Compression::default(),
            );
            let mut t = tar::Builder::new(gz);
            t.append_dir_all("goi", &src).unwrap();
            t.into_inner().unwrap().finish().unwrap();
        }
        let out = extract(&tgz, &d).unwrap();
        assert_eq!(out, d.join("goi"));
        assert_eq!(fs::read(out.join("sub/a.txt")).unwrap(), b"a");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sevenz_roundtrip() {
        let d = tmp("7z");
        let src = d.join("src");
        fs::create_dir_all(src.join("thu_muc")).unwrap();
        fs::write(src.join("thu_muc/b.txt"), b"bbb").unwrap();
        fs::write(src.join("c.txt"), b"c").unwrap();
        let a = d.join("nen.7z");
        sevenz_rust2::compress_to_path(&src, &a).unwrap();
        // Nhiều mục ở gốc: tạo thư mục mang tên file nén.
        let out = extract(&a, &d).unwrap();
        assert_eq!(out, d.join("nen"));
        assert_eq!(fs::read(out.join("thu_muc/b.txt")).unwrap(), b"bbb");
        fs::remove_dir_all(&d).unwrap();
    }
}
