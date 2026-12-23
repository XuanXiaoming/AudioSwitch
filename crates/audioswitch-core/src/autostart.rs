use crate::config::REG_VALUE;
use std::io;
use std::path::PathBuf;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("AudioSwitch.exe"))
}

pub fn expected_command() -> io::Result<String> {
    let exe = current_exe();
    let exe = exe.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-unicode exe path"))?;
    Ok(format!("\"{exe}\" --autostart"))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    fn read_value() -> io::Result<Option<String>> {
        unsafe {
            let run_key = wide(RUN_KEY);
            let mut hkey = HKEY::default();
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, windows::core::PCWSTR(run_key.as_ptr()), None, KEY_QUERY_VALUE, &mut hkey);
            if status.0 != ERROR_SUCCESS.0 {
                return Ok(None);
            }
            let mut ty = Default::default();
            let mut size: u32 = 0;
            let name = wide(REG_VALUE);
            let status = RegQueryValueExW(hkey, windows::core::PCWSTR(name.as_ptr()), None, Some(&mut ty), None, Some(&mut size));
            if status.0 != ERROR_SUCCESS.0 {
                let _ = RegCloseKey(hkey);
                return Ok(None);
            }
            let mut buf = vec![0u16; (size as usize) / 2 + 1];
            let mut size2 = size;
            let status = RegQueryValueExW(
                hkey,
                windows::core::PCWSTR(name.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut size2),
            );
            let _ = RegCloseKey(hkey);
            if status.0 != ERROR_SUCCESS.0 {
                return Ok(None);
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Ok(Some(String::from_utf16_lossy(&buf[..len])))
        }
    }

    pub fn enable() -> io::Result<()> {
        let cmd = expected_command()?;
        unsafe {
            let run_key = wide(RUN_KEY);
            let mut hkey = HKEY::default();
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, windows::core::PCWSTR(run_key.as_ptr()), None, KEY_SET_VALUE, &mut hkey);
            if status.0 != ERROR_SUCCESS.0 {
                return Err(io::Error::from_raw_os_error(status.0 as i32));
            }
            let name = wide(REG_VALUE);
            let value = wide(&cmd);
            let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
            let status = RegSetValueExW(hkey, windows::core::PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes));
            let _ = RegCloseKey(hkey);
            if status.0 != ERROR_SUCCESS.0 {
                return Err(io::Error::from_raw_os_error(status.0 as i32));
            }
        }
        Ok(())
    }

    pub fn disable() -> io::Result<()> {
        unsafe {
            let run_key = wide(RUN_KEY);
            let mut hkey = HKEY::default();
            let status = RegOpenKeyExW(HKEY_CURRENT_USER, windows::core::PCWSTR(run_key.as_ptr()), None, KEY_SET_VALUE, &mut hkey);
            if status.0 != ERROR_SUCCESS.0 {
                return Ok(());
            }
            let name = wide(REG_VALUE);
            let status = RegDeleteValueW(hkey, windows::core::PCWSTR(name.as_ptr()));
            let _ = RegCloseKey(hkey);
            if status.0 != ERROR_SUCCESS.0 && status.0 != ERROR_FILE_NOT_FOUND.0 {
                return Err(io::Error::from_raw_os_error(status.0 as i32));
            }
        }
        Ok(())
    }

    pub fn is_enabled_matching_current_exe() -> bool {
        match read_value() {
            Ok(Some(cmd)) => match expected_command() {
                Ok(expected) => cmd.eq_ignore_ascii_case(&expected),
                Err(_) => false,
            },
            _ => false,
        }
    }

    pub fn sync(enabled: bool) -> io::Result<()> {
        if enabled {
            if read_value().ok().flatten().as_deref() != expected_command().ok().as_deref() {
                enable()?;
            }
        } else {
            disable()?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn enable() -> io::Result<()> {
        Ok(())
    }
    pub fn disable() -> io::Result<()> {
        Ok(())
    }
    pub fn is_enabled_matching_current_exe() -> bool {
        false
    }
    pub fn sync(_enabled: bool) -> io::Result<()> {
        Ok(())
    }
}

pub use imp::{disable, enable, is_enabled_matching_current_exe, sync};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_exe_path() {
        let cmd = expected_command().unwrap();
        assert!(cmd.starts_with('"'));
        assert!(cmd.ends_with("\" --autostart"));
    }
}
