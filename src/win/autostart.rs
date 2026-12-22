//! Starting with Windows: one value in the current user's `Run` key, nothing else.

use super::wide;
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Where Windows remembers what the user has switched off in Task Manager.
const APPROVED: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
const NAME: &str = "OvergrownCursor";

/// What Windows should run: the full path of this program, quoted because of spaces.
/// `None` if it is too long for the `Run` key, so that the menu never promises a start
/// which will not happen.
fn command() -> Option<String> {
    quoted(std::env::current_exe().ok()?.to_str()?)
}

fn quoted(path: &str) -> Option<String> {
    const LIMIT: usize = 260;
    let command = format!("\"{path}\"");
    (command.encode_utf16().count() <= LIMIT).then_some(command)
}

/// True if Windows will start this very file. A copy that was moved since is not on, and
/// neither is one switched off in Task Manager.
pub fn is_on() -> bool {
    let saved = read(RUN, RRF_RT_REG_SZ).map(|bytes| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .take_while(|&unit| unit != 0)
            .collect();
        String::from_utf16_lossy(&units)
    });
    let same = match (saved, command()) {
        (Some(saved), Some(command)) => saved.eq_ignore_ascii_case(&command),
        _ => false,
    };
    same && !read(APPROVED, RRF_RT_REG_BINARY).is_some_and(|bytes| switched_off(&bytes))
}

/// Task Manager marks a disabled entry with an odd first byte.
fn switched_off(approved: &[u8]) -> bool {
    approved.first().is_some_and(|flags| flags & 1 == 1)
}

/// If this fails, the menu simply goes on showing the real state.
pub fn set(on: bool) {
    let name = wide(NAME);
    unsafe {
        if on {
            let Some(command) = command() else { return };
            let data = wide(&command);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * size_of::<u16>()) as u32,
            );
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), name.as_ptr());
        }
        // Turning it on here overrides an earlier "disabled" in Task Manager; turning it
        // off leaves no trace.
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(APPROVED).as_ptr(), name.as_ptr());
    }
}

fn read(key: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    // Longer than any path Windows accepts here.
    let mut data = vec![0u8; 4096];
    let mut length = data.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(NAME).as_ptr(),
            kind,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut length,
        )
    };
    data.truncate(length as usize);
    (status == 0).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_manager_marks() {
        assert!(!switched_off(&[]));
        assert!(!switched_off(&[2, 0, 0, 0]));
        assert!(!switched_off(&[6, 0, 0, 0]));
        assert!(switched_off(&[3, 0, 0, 0, 1, 2, 3, 4]));
        assert!(switched_off(&[7, 0, 0, 0]));
    }

    #[test]
    fn a_path_too_long_for_windows_is_refused() {
        assert!(quoted(&"x".repeat(258)).is_some());
        assert!(quoted(&"x".repeat(259)).is_none());
    }

    #[test]
    fn the_command_is_a_quoted_full_path() {
        let command = command().unwrap();
        let path = command
            .strip_prefix('"')
            .unwrap()
            .strip_suffix('"')
            .unwrap();
        assert!(std::path::Path::new(path).is_absolute());
        assert!(std::path::Path::new(path).exists());
    }
}
