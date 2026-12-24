//! Starting together with Windows, through the current user's own list of startup apps.
use windows::{core::*, Win32::{Foundation::ERROR_SUCCESS, System::Registry::*}};

/// Added to the command when Windows starts the app, which then skips its welcome.
pub const QUIET: &str = "--quiet";
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager keeps what the user turned off there.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("DynamicIsland");

fn command() -> Option<String> { Some(format!("\"{}\" {QUIET}", std::env::current_exe().ok()?.display())) }

/// False too if the entry is for a copy of the app somewhere else, so turning it on repairs that.
pub fn is_on() -> bool {
    let (mut text, mut size) = ([0u16; 1024], 2048);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
    let text = String::from_utf16_lossy(text.split(|&c| c == 0).next().unwrap_or_default());
    found == ERROR_SUCCESS && command().is_some_and(|c| c.eq_ignore_ascii_case(&text)) && !turned_off_in_task_manager()
}

fn turned_off_in_task_manager() -> bool {
    let (mut state, mut size) = ([0u8; 32], 32);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr().cast()), Some(&mut size)) };
    found == ERROR_SUCCESS && state[0] & 1 == 1
}

/// Returns whether it worked.
pub fn set(on: bool) -> bool {
    unsafe {
        if !on { return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) == ERROR_SUCCESS; }
        let Some(command) = command() else { return false };
        let v: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME); // usually not there
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2) == ERROR_SUCCESS
    }
}
