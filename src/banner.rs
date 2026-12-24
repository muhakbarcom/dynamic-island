//! Keeps the Windows notification banner off the screen without touching any Windows setting.
//! Windows shows every banner in one window and puts it back in place for each new one, so it recovers by itself
//! once this app is gone.
use std::{cell::Cell, sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::SeqCst}};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

/// Far left of any screen.
const AWAY: i32 = -32000;
const CLASS: &str = "Windows.UI.Core.CoreWindow";
/// Its title on an English Windows. Other languages translate it, and then the banner stays visible.
const TITLE: &str = "New notification";
const OWNER: &str = "ShellExperienceHost.exe";

static HIDE: AtomicBool = AtomicBool::new(false);
static BANNER: AtomicIsize = AtomicIsize::new(0);
/// Where Windows had put the banner, from the left.
static HOME: AtomicI32 = AtomicI32::new(0);

thread_local!(static MOVES: Cell<HWINEVENTHOOK> = const { Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) });

/// Its own thread, so drawing the island never delays moving the banner.
pub fn start() {
    std::thread::spawn(|| unsafe {
        // Finds the banner window whenever Windows makes a new one.
        SetWinEventHook(EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        find();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
}

/// Turning it off also brings back a banner that is away right now.
pub fn hide(on: bool) {
    HIDE.store(on, SeqCst);
    let h = HWND(BANNER.load(SeqCst) as *mut _);
    if on { push_away(h); } else if left(h).is_some_and(|x| x == AWAY) { move_to(h, HOME.load(SeqCst)); }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 { return; }
    if h.0 as isize != BANNER.load(SeqCst) {
        if !is_banner(h) { return; }
        watch(h);
    }
    push_away(h);
}

fn find() {
    let mut h = HWND::default();
    while let Ok(next) = unsafe { FindWindowExW(None, Some(h), &HSTRING::from(CLASS), None) } {
        h = next;
        if is_banner(h) {
            watch(h);
            return push_away(h);
        }
    }
}

/// Follows every move of the banner, which starts before it becomes visible.
fn watch(h: HWND) {
    unsafe {
        let mut process = 0;
        let thread = GetWindowThreadProcessId(h, Some(&mut process));
        let hook = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_event), process, thread, WINEVENT_OUTOFCONTEXT);
        let old = MOVES.replace(hook);
        if !old.is_invalid() { let _ = UnhookWinEvent(old); }
    }
    BANNER.store(h.0 as isize, SeqCst);
}

fn is_banner(h: HWND) -> bool {
    let mut buf = [0u16; 128];
    let class = unsafe { GetClassNameW(h, &mut buf) } as usize;
    if String::from_utf16_lossy(&buf[..class]) != CLASS { return false; }
    let title = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..title]) == TITLE && owner(h).is_some_and(|path| path.ends_with(OWNER))
}

fn owner(h: HWND) -> Option<String> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(h, Some(&mut id));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let (mut buf, mut len) = ([0u16; 512], 512);
        let done = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        done.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// None if the window is gone or has nothing in it.
fn left(h: HWND) -> Option<i32> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    (r.bottom > r.top).then_some(r.left)
}

fn push_away(h: HWND) {
    if !HIDE.load(SeqCst) { return; }
    let Some(x) = left(h).filter(|&x| x != AWAY) else { return };
    HOME.store(x, SeqCst);
    move_to(h, AWAY);
}

fn move_to(h: HWND, x: i32) {
    let mut r = RECT::default();
    unsafe {
        if GetWindowRect(h, &mut r).is_ok() { let _ = SetWindowPos(h, None, x, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    }
}
