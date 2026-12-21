//! Chỉ chạy một cửa sổ MUTIFOLDER: lần mở sau (ví dụ khi Windows mở một thư mục bằng
//! MUTIFOLDER) gửi đường dẫn sang cửa sổ đang chạy rồi thoát.
//!
//! Giao tiếp qua TCP chỉ trên 127.0.0.1; cổng được ghi vào file trong thư mục dữ liệu
//! của người dùng. Cửa sổ đang chạy chỉ nhận đường dẫn thư mục có thật.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use eframe::egui;

/// Dòng gửi khi chỉ cần đưa cửa sổ lên trước, không mở thư mục nào.
const FOCUS_ONLY: &str = "<focus>";
/// Cửa sổ đang chạy trả lời dòng này, để chắc chắn bên kia đúng là MUTIFOLDER
/// (cổng cũ trong file có thể đã bị chương trình khác dùng lại).
const ACK: &str = "MUTIFOLDER-OK";

fn port_file() -> Option<PathBuf> {
    Some(
        dirs::data_local_dir()?
            .join("mutifolder")
            .join("instance.port"),
    )
}

/// Thử chuyển yêu cầu sang cửa sổ đang chạy. Trả về `true` nếu đã chuyển (khi đó nên thoát).
pub fn forward_to_running(path: Option<&PathBuf>) -> bool {
    let Some(port) = port_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| s.trim().parse::<u16>().ok())
    else {
        return false;
    };
    let addr = (Ipv4Addr::LOCALHOST, port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        return false;
    };
    let line = match path {
        Some(p) => p.to_string_lossy().into_owned(),
        None => FOCUS_ONLY.to_owned(),
    };
    if stream.write_all(format!("{line}\n").as_bytes()).is_err() {
        return false;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).is_ok() && reply.trim() == ACK
}

/// Yêu cầu từ lần mở sau.
pub enum Incoming {
    Open(PathBuf),
    Focus,
}

/// Bắt đầu lắng nghe yêu cầu từ các lần mở sau.
pub fn listen(ctx: egui::Context) -> Option<Receiver<Incoming>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let file = port_file()?;
    std::fs::create_dir_all(file.parent()?).ok()?;
    std::fs::write(&file, port.to_string()).ok()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            let Ok(mut writer) = stream.try_clone() else {
                continue;
            };
            if BufReader::new(stream).read_line(&mut line).is_err() {
                continue;
            }
            let _ = writer.write_all(format!("{ACK}\n").as_bytes());
            let line = line.trim();
            let msg = if line == FOCUS_ONLY {
                Incoming::Focus
            } else {
                let path = PathBuf::from(line);
                if !path.is_dir() {
                    continue;
                }
                Incoming::Open(path)
            };
            if tx.send(msg).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    Some(rx)
}

/// Đường dẫn thư mục được truyền khi chạy app (`mutifolder.exe "D:\Tài liệu"`).
pub fn path_from_args() -> Option<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_dir())
}
