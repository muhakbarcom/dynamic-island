//! Whether Focus Assist (Do Not Disturb on Windows 11) is on, by hand or by one of its automatic rules.
//! Windows has no documented way to ask, so this reads the state it shares between its own parts.
use std::ffi::c_void;

/// WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED: 0 is off, anything else is one of the quiet modes.
const ACTIVE_PROFILE: u64 = 0x0D83_063E_A3BF_1C75;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryWnfStateData(name: *const u64, kind: *const c_void, scope: *const c_void, stamp: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
}

/// Counts as off if Windows does not say, so no notice is lost.
pub fn is_on() -> bool {
    // Lets a debug build be tried without changing the setting: quiet while this file exists.
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("ISLAND_TEST_QUIET") { return std::path::Path::new(&file).exists(); }
    profile().is_some_and(|p| p != 0)
}

fn profile() -> Option<u32> {
    let (mut value, mut size, mut stamp) = (0u32, 4u32, 0u32);
    let status = unsafe { NtQueryWnfStateData(&ACTIVE_PROFILE, std::ptr::null(), std::ptr::null(), &mut stamp, (&raw mut value).cast(), &mut size) };
    (status == 0 && size == 4).then_some(value)
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn reads_this_pc() { println!("Focus Assist profile: {}", super::profile().expect("Windows did not say")); }
}
