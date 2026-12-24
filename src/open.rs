//! Opens the app a notification came from: its window if it has one, otherwise the app itself.
use crate::island::Source;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        Storage::{EnhancedStorage::*, Packaging::Appx::GetApplicationUserModelId},
        System::{Com::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    UI::Notifications::Management::UserNotificationListener,
};

/// `failed` runs on another thread, since asking Windows about apps can be slow.
pub fn open(source: Source, failed: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if go(&source.app_id).is_err() { return failed(); }
        // It has been read, so take it out of the action center like Windows does.
        let _ = UserNotificationListener::Current().and_then(|l| l.RemoveNotification(source.id));
    });
}

fn go(app_id: &str) -> Result<()> {
    if let Some(link) = own_link(app_id) { return run(link); }
    let path = format!(r"shell:AppsFolder\{app_id}");
    // Fails for an unknown app. Without this check Windows would open some folder instead.
    let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(&HSTRING::from(&path), None)? };
    let exe = property(&item, &PKEY_Link_TargetParsingPath);
    // A web app's exe is the browser, which has windows of its own.
    let exe = if property(&item, &PKEY_Link_Arguments).trim().is_empty() { exe } else { String::new() };
    match window_of(app_id, &exe) {
        Some(h) => bring_up(h),
        None => run(&path)?,
    }
    Ok(())
}

/// Parts of Windows that notify but have no Start menu entry.
fn own_link(app_id: &str) -> Option<&'static str> {
    match app_id {
        "Windows.Defender.SecurityCenter" => Some("windowsdefender:"),
        "Windows.SystemToast.WindowsUpdate.Notification" => Some("ms-settings:windowsupdate"),
        _ => None,
    }
}

fn property(item: &IShellItem2, key: &PROPERTYKEY) -> String {
    unsafe {
        let Ok(p) = item.GetString(key) else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

fn run(target: &str) -> Result<()> {
    let target = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}

fn bring_up(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
    }
}

struct Search<'a> { app_id: &'a str, exe: &'a str, found: Option<HWND> }

/// The app's topmost real window.
fn window_of(app_id: &str, exe: &str) -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, search: LPARAM) -> BOOL {
        let s = unsafe { &mut *(search.0 as *mut Search) };
        if is_app_window(h) && belongs(h, s.app_id, s.exe) { s.found = Some(h); }
        s.found.is_none().into()
    }
    let mut s = Search { app_id, exe, found: None };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut s as isize)) };
    s.found
}

fn is_app_window(h: HWND) -> bool {
    unsafe {
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        cloaked == 0 && IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0
            && GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

fn belongs(h: HWND, app_id: &str, exe: &str) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut path, mut n) = ([0u16; 1024], 1024);
        let _ = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n);
        let (mut id, mut m) = ([0u16; 256], 256);
        let _ = GetApplicationUserModelId(process, &mut m, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        let same = |buf: &[u16], s: &str| !s.is_empty() && String::from_utf16_lossy(buf).split('\0').next().is_some_and(|b| b.eq_ignore_ascii_case(s));
        same(&path, exe) || same(&id, app_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_app_is_an_error() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert!(go("dynamic-island.no.such.app").is_err());
    }
}
