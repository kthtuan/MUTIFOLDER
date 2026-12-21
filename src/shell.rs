//! Đăng ký MUTIFOLDER làm trình mở thư mục mặc định của Windows (chỉ cho tài khoản
//! hiện tại, không cần quyền admin).
//!
//! Ghi vào `HKCU\Software\Classes\{Directory,Drive}\shell`: thêm lệnh "mutifolder" và đặt
//! nó làm lệnh mặc định, nên nhấp đúp thư mục trên Desktop, mở thư mục từ ứng dụng khác…
//! sẽ mở bằng MUTIFOLDER. Thư mục ảo (This PC, Thùng rác, Control Panel) vẫn mở bằng
//! Explorer. Tắt đi thì xoá đúng những gì đã ghi và trả lại lệnh mặc định cũ.

#[cfg(windows)]
mod imp {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    const VERB: &str = "mutifolder";
    const CLASSES: [&str; 2] = [
        r"Software\Classes\Directory\shell",
        r"Software\Classes\Drive\shell",
    ];
    /// Lưu lệnh mặc định trước đó (nếu có) để khôi phục khi tắt.
    const PREVIOUS: &str = "MutifolderPreviousDefault";

    fn command() -> std::io::Result<String> {
        let exe = std::env::current_exe()?;
        Ok(format!("\"{}\" \"%1\"", exe.display()))
    }

    pub fn is_enabled() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(cmd) = command() else { return false };
        CLASSES.iter().all(|path| {
            let Ok(shell) = hkcu.open_subkey(path) else {
                return false;
            };
            let default: String = shell.get_value("").unwrap_or_default();
            let current: String = shell
                .open_subkey(format!(r"{VERB}\command"))
                .and_then(|k| k.get_value(""))
                .unwrap_or_default();
            default == VERB && current.eq_ignore_ascii_case(&cmd)
        })
    }

    pub fn enable() -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let cmd = command()?;
        for path in CLASSES {
            let (shell, _) = hkcu.create_subkey(path)?;
            let old: String = shell.get_value("").unwrap_or_default();
            if old != VERB {
                shell.set_value(PREVIOUS, &old)?;
            }
            let (verb, _) = shell.create_subkey(VERB)?;
            verb.set_value("", &"Mở bằng MUTIFOLDER")?;
            let (command, _) = verb.create_subkey("command")?;
            command.set_value("", &cmd)?;
            shell.set_value("", &VERB)?;
        }
        Ok(())
    }

    pub fn disable() -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for path in CLASSES {
            let Ok(shell) = hkcu.open_subkey_with_flags(path, winreg::enums::KEY_ALL_ACCESS) else {
                continue;
            };
            let default: String = shell.get_value("").unwrap_or_default();
            if default == VERB {
                let old: String = shell.get_value(PREVIOUS).unwrap_or_default();
                if old.is_empty() {
                    let _ = shell.delete_value("");
                } else {
                    shell.set_value("", &old)?;
                }
            }
            let _ = shell.delete_value(PREVIOUS);
            let _ = shell.delete_subkey_all(VERB);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_enabled() -> bool {
        false
    }
    pub fn enable() -> std::io::Result<()> {
        Err(std::io::Error::other("chỉ hỗ trợ trên Windows"))
    }
    pub fn disable() -> std::io::Result<()> {
        Ok(())
    }
}

pub use imp::{disable, enable, is_enabled};

/// Có hỗ trợ đặt làm trình mở thư mục mặc định trên hệ điều hành này không.
pub const SUPPORTED: bool = cfg!(windows);
