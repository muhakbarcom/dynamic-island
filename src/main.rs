#![windows_subsystem = "windows"]
//! A dynamic island for Windows: a pill at the top of the main screen that opens on hover and shows notices.
mod banner;
mod battery;
mod canvas;
mod island;
mod listener;
mod open;
mod quiet;
mod song;
mod startup;
mod view;

use battery::Battery;
use canvas::{Canvas, Rect};
use island::{Island, Notice, Spring, View};
use song::{Ask, Song};
use std::{cell::RefCell, path::PathBuf, sync::{mpsc::{Receiver, Sender}, OnceLock}, time::{Duration, Instant}};
use view::{Button, Fonts};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

const CLASS: PCWSTR = w!("DynamicIslandWindow");
const POLL: usize = 1;
const POLL_MS: u32 = 50;
const WM_TRAY: u32 = WM_APP + 1;
const WM_WELCOME: u32 = WM_APP + 2;
const MENU_QUIT: usize = 2;
const MENU_ACCESS: usize = 3;
const MENU_BANNER: usize = 4;
const MENU_STARTUP: usize = 5;
/// Half the width of the strip on the screen edge that opens the island. Narrower than the open island, or it would
/// close again under a cursor near the end of the strip.
const EDGE: f32 = view::IDLE.0 / 2.0;
const FADE_SECONDS: f32 = 0.11;

struct App {
    hwnd: HWND,
    canvas: Canvas,
    fonts: Fonts,
    island: Island,
    events: Receiver<listener::Event>,
    report: Sender<listener::Event>,
    access: bool,
    hide_banner: bool,
    /// Focus Assist is on.
    quiet: bool,
    at: POINT,
    scale: f32,
    w: Spring,
    h: Spring,
    /// 0 is above the screen, 1 is in place.
    drop: Spring,
    /// What is drawn now. It fades out before the next view fades in.
    drawn: View,
    drawn_notice: Option<Notice>,
    fade: f32,
    hot: Option<Button>,
    pressed: Option<Button>,
    animating: bool,
    animations_on: bool,
    menu_open: bool,
    minute: u16,
    battery: Option<Battery>,
    song: Option<Song>,
    songs: Receiver<Option<Song>>,
    player: Sender<Ask>,
    panel_open: bool,
    last_tick: Instant,
    last_frame: Instant,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// None if the app is closed or already in use further up the stack.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn same_content(a: View, b: View) -> bool {
    match (a, b) {
        (View::Notice { id: a, .. }, View::Notice { id: b, .. }) => a == b,
        _ => a == b,
    }
}

/// Kept in a `data` folder next to the exe.
fn banner_file() -> std::io::Result<PathBuf> { Ok(std::env::current_exe()?.with_file_name("data").join("hide-banner")) }

fn load_hide_banner() -> bool {
    banner_file().and_then(std::fs::read_to_string).map_or(true, |s| s.trim() != "0")
}

fn save_hide_banner(on: bool) -> std::io::Result<()> {
    let file = banner_file()?;
    std::fs::create_dir_all(file.with_file_name(""))?;
    std::fs::write(file, if on { "1" } else { "0" })
}

fn own_notice(title: &str, body: &str) -> Notice {
    Notice { app: "Dynamic Island".into(), title: title.into(), body: body.into(), color: 0xFF5B4BC4, icon: None, source: None }
}

impl App {
    fn new(hwnd: HWND) -> Result<App> {
        let canvas = Canvas::new()?;
        let now = Instant::now();
        let (report, events) = listener::start();
        let (player, songs) = song::start();
        Ok(App {
            hwnd, fonts: Fonts::new(&canvas)?, canvas, island: Island::default(), events, report, access: true, hide_banner: load_hide_banner(), quiet: quiet::is_on(), at: POINT::default(), scale: 1.0,
            w: Spring::new(view::SMALL.0), h: Spring::new(view::SMALL.1), drop: Spring::new(0.0),
            drawn: View::Hidden, drawn_notice: None, fade: 0.0, hot: None, pressed: None,
            animating: false, animations_on: true, menu_open: false, minute: 0, battery: Battery::read(), song: None, songs, player, panel_open: false, last_tick: now, last_frame: now,
        })
    }

    /// Fits the island to the main screen.
    fn place(&mut self) -> Result<()> {
        unsafe {
            let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut info).ok()?;
            let (mut dpi, mut same) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)?;
            self.scale = dpi as f32 / 96.0;
            let (w, h) = ((view::CANVAS.0 * self.scale).ceil() as i32, (view::CANVAS.1 * self.scale).ceil() as i32);
            let r = info.rcMonitor;
            self.at = POINT { x: r.left + (r.right - r.left - w) / 2, y: r.top };
            self.canvas.resize(w, h, self.scale)?;
            let mut on = BOOL(1);
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default());
            self.animations_on = on.as_bool();
        }
        self.animate();
        Ok(())
    }

    fn rect(&self, w: f32, h: f32) -> Rect {
        Rect { x: (view::CANVAS.0 - w) / 2.0, y: -h - 2.0 + (h + 2.0 + view::TOP) * self.drop.at, w, h }
    }

    fn cursor(&self) -> (f32, f32) {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        ((p.x - self.at.x) as f32 / self.scale, (p.y - self.at.y) as f32 / self.scale)
    }

    /// Where a mouse message happened.
    fn point(&self, l: LPARAM) -> (f32, f32) {
        ((l.0 & 0xFFFF) as i16 as f32 / self.scale, ((l.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale)
    }

    fn inside(&self, (x, y): (f32, f32)) -> bool {
        if self.menu_open { return true; }
        let from_center = (x - view::CANVAS.0 / 2.0).abs();
        if self.island.view() == View::Hidden { return (0.0..2.0).contains(&y) && from_center < EDGE; }
        // The gap above counts too, and so does the size it is growing to.
        let (w, h) = (self.w.at.max(self.w.to), self.h.at.max(self.h.to));
        from_center < w / 2.0 + 8.0 && (0.0..view::TOP + h + 8.0).contains(&y)
    }

    fn button_at(&self, p: (f32, f32)) -> Option<Button> {
        // Not while the previous view is still fading out over it.
        if !same_content(self.drawn, self.island.view()) { return None; }
        let can_open = self.island.notice().is_some_and(|n| n.source.is_some());
        let song = |can: fn(&Song) -> bool| self.song.as_ref().is_some_and(can);
        // In front first, with whether each is there.
        let shown = match self.island.view() {
            View::Idle => [(Button::Toggle, song(|s| s.can_toggle)), (Button::Next, song(|s| s.can_next))],
            View::Notice { expanded, .. } => [(Button::Close, expanded), (Button::Open, can_open)],
            View::Hidden => return None,
        };
        let r = self.rect(self.w.at, self.h.at);
        shown.into_iter().find(|&(b, there)| there && view::button(r, b).has(p)).map(|(b, _)| b)
    }

    fn poll(&mut self) {
        let dt = self.last_tick.elapsed().min(Duration::from_millis(500)); // the PC may have been asleep
        self.last_tick = Instant::now();
        let quiet = quiet::is_on();
        if quiet != self.quiet {
            self.quiet = quiet;
            self.apply_banner();
            if quiet { self.island.drop_waiting(); }
        }
        while let Ok(e) = self.events.try_recv() {
            match e {
                listener::Event::Notice(_) if self.quiet => {} // it waits in the action center
                listener::Event::Notice(n) => self.notify(n),
                listener::Event::NotOpened(app) => self.notify(own_notice(&format!("{app} tidak bisa dibuka"), "Coba buka dari pusat notifikasi.")),
                listener::Event::Access(on) => {
                    self.access = on;
                    self.apply_banner();
                    if !on { self.notify(own_notice("Belum bisa membaca notif", "Klik kanan island ini, pilih Izin notifikasi, lalu nyalakan aksesnya.")); }
                }
            }
        }
        let before = self.island.view();
        let p = self.cursor();
        self.island.tick(self.inside(p), dt);
        let view = self.island.view();
        let hot = self.button_at(p);
        let minute = unsafe { GetLocalTime() }.wMinute;
        if (view == View::Idle) != self.panel_open {
            self.panel_open = !self.panel_open;
            let _ = self.player.send(Ask::Panel(self.panel_open));
        }
        while let Ok(song) = self.songs.try_recv() {
            if song != self.song {
                self.song = song;
                self.animate();
            }
        }
        let battery = if view == View::Idle { Battery::read() } else { self.battery };
        if view != before || hot != self.hot || (view == View::Idle && minute != self.minute) || battery != self.battery { self.animate(); }
        (self.hot, self.minute, self.battery) = (hot, minute, battery);
        // A menu runs its own loop, so keep things moving from here meanwhile.
        if self.animating && self.last_frame.elapsed() > Duration::from_millis(100) { self.frame(); }
    }

    fn animate(&mut self) {
        if !self.animating {
            self.animating = true;
            self.last_frame = Instant::now();
        }
    }

    fn welcome(&mut self) { self.notify(own_notice("Sudah aktif", "Sorot tepi atas layar untuk membuka.")); }

    /// Without access the island shows nothing, so the Windows banner must stay. The same goes for what Focus Assist
    /// still lets through, such as alarms.
    fn apply_banner(&self) { banner::hide(self.hide_banner && self.access && !self.quiet); }

    fn toggle_banner(&mut self) {
        self.hide_banner = !self.hide_banner;
        self.apply_banner();
        if save_hide_banner(self.hide_banner).is_err() {
            self.notify(own_notice("Pilihan belum tersimpan", "Berlaku sampai aplikasi ditutup, karena folder data tidak bisa ditulis."));
        }
    }

    /// The way in for every notice.
    fn notify(&mut self, n: Notice) {
        self.island.push(n);
        self.animate();
    }

    fn release(&mut self, p: (f32, f32)) {
        let Some(b) = self.pressed.take() else { return };
        if self.button_at(p) != Some(b) { return; }
        match b {
            Button::Close => self.island.next(),
            Button::Toggle => { let _ = self.player.send(Ask::Toggle); }
            Button::Next => { let _ = self.player.send(Ask::Next); }
            Button::Open => {
                if let Some((source, app)) = self.island.notice().and_then(|n| Some((n.source.clone()?, n.app.clone()))) {
                    let report = self.report.clone();
                    open::open(source, move || { let _ = report.send(listener::Event::NotOpened(app)); });
                }
                self.island.next();
            }
        }
        self.hot = None;
        self.animate();
    }

    fn frame(&mut self) {
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();
        if self.draw(dt).is_err() { self.animating = false; } // the next change tries again
    }

    fn draw(&mut self, dt: f32) -> Result<()> {
        let view = self.island.view();
        let (w, h) = match (view, self.island.notice()) {
            (View::Notice { expanded, .. }, Some(n)) => view::notice_size(&self.canvas, &self.fonts, n, expanded)?,
            (View::Idle, _) => view::idle_size(self.battery.is_some(), self.song.is_some()),
            _ => view::SMALL,
        };
        (self.w.to, self.h.to, self.drop.to) = (w, h, if view == View::Hidden { 0.0 } else { 1.0 });

        let mut moving = false;
        if self.animations_on {
            moving |= self.w.step(dt, 0.2) | self.h.step(dt, 0.2) | self.drop.step(dt, 0.002);
        } else {
            for s in [&mut self.w, &mut self.h, &mut self.drop] { s.snap(); }
        }

        let step = if self.animations_on { dt / FADE_SECONDS } else { 1.0 };
        if same_content(self.drawn, view) {
            self.fade = (self.fade + step).min(1.0);
        } else {
            self.fade = (self.fade - step).max(0.0);
        }
        if self.fade == 0.0 || same_content(self.drawn, view) {
            moving |= !same_content(self.drawn, view);
            self.drawn = view;
            self.drawn_notice = self.island.notice().cloned();
        }
        self.animating = moving || self.fade < 1.0;

        let r = self.rect(self.w.at, self.h.at);
        self.canvas.begin()?;
        self.canvas.alpha = 1.0;
        view::shell(&self.canvas, r);
        self.canvas.alpha = self.fade;
        let (c, f) = (&self.canvas, &self.fonts);
        let drawn = c.clipped(r, || match (self.drawn, &self.drawn_notice) {
            (View::Idle, _) => view::idle(c, f, r, self.battery, self.song.as_ref(), self.hot),
            (View::Notice { expanded, .. }, Some(n)) => view::notice(c, f, r, n, self.island.waiting(), expanded, self.hot),
            _ => Ok(()),
        });
        self.canvas.present(self.hwnd, self.at)?;
        drawn?;

        unsafe {
            let visible = IsWindowVisible(self.hwnd).as_bool();
            if view == View::Hidden && self.drop.at == 0.0 {
                if visible { let _ = ShowWindow(self.hwnd, SW_HIDE); }
            } else if !visible {
                SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
            }
        }
        Ok(())
    }
}

// ---- tray and menu ----

fn tray(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

fn add_tray(hwnd: HWND) {
    // A white pill, readable on a dark taskbar, with a dark edge for a light one.
    let mut pixels = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let (dx, dy) = ((x as f32 - 15.5).abs() - 8.0, y as f32 - 15.5);
            let d = dx.max(0.0).hypot(dy);
            let alpha = ((8.0 - d).clamp(0.0, 1.0) * 255.0) as u8;
            let light = ((6.5 - d).clamp(0.0, 1.0) * 200.0) as u8 + 55;
            pixels.extend([light, light, light, alpha]);
        }
    }
    let mut data = tray(hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    for (to, from) in data.szTip.iter_mut().zip("Dynamic Island".encode_utf16()) { *to = from; }
    unsafe {
        let icon = CreateIcon(None, 32, 32, 1, 32, [0u8; 128].as_ptr(), pixels.as_ptr()).unwrap_or_default();
        data.hIcon = icon;
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
        let _ = DestroyIcon(icon); // the tray keeps its own copy
    }
}

fn show_menu(hwnd: HWND) -> Result<()> {
    let (access, hidden) = with(|a| { a.menu_open = true; (a.access, a.hide_banner) }).unwrap_or((true, true));
    let startup = startup::is_on();
    let check = |on| if on { MF_CHECKED } else { MF_UNCHECKED };
    let picked = unsafe {
        let menu = CreatePopupMenu()?;
        if !access { AppendMenuW(menu, MF_STRING, MENU_ACCESS, w!("Izin notifikasi..."))?; }
        AppendMenuW(menu, check(hidden), MENU_BANNER, w!("Sembunyikan banner Windows"))?;
        AppendMenuW(menu, check(startup), MENU_STARTUP, w!("Nyala bareng Windows"))?;
        AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
        AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Tutup Dynamic Island"))?;
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd); // otherwise the menu does not close on an outside click
        let picked = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, hwnd, None).0 as usize;
        let _ = DestroyMenu(menu);
        picked
    };
    with(|a| a.menu_open = false);
    match picked {
        MENU_BANNER => { with(|a| a.toggle_banner()); }
        MENU_STARTUP => if !startup::set(!startup) {
            with(|a| a.notify(own_notice("Pilihan gagal disimpan", "Pengaturan nyala bareng Windows tidak bisa diubah.")));
        },
        MENU_ACCESS => { unsafe { ShellExecuteW(None, w!("open"), w!("ms-settings:privacy-notifications"), None, None, SW_SHOWNORMAL) }; }
        MENU_QUIT => unsafe { DestroyWindow(hwnd)? },
        _ => {}
    }
    Ok(())
}

// ---- window ----

/// Explorer sends this to every window when it restarts, and the tray icon must be added again.
fn taskbar_created() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_TIMER if w.0 == POLL => { with(|a| a.poll()); }
        WM_LBUTTONDOWN => { with(|a| a.pressed = a.button_at(a.point(l))); }
        WM_LBUTTONUP => { with(|a| a.release(a.point(l))); }
        WM_SETCURSOR if with(|a| a.button_at(a.cursor())).flatten().is_some() => unsafe {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            return LRESULT(1);
        },
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP => { let _ = show_menu(h); }
        WM_TRAY => match l.0 as u32 {
            WM_RBUTTONUP | WM_LBUTTONUP => { let _ = show_menu(h); }
            _ => {}
        },
        WM_WELCOME => { with(|a| a.welcome()); }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => { with(|a| a.place()); }
        WM_DESTROY => unsafe {
            banner::hide(false);
            let _ = Shell_NotifyIconW(NIM_DELETE, &tray(h));
            PostQuitMessage(0);
        },
        _ if m == taskbar_created() => add_tray(h),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

fn main() -> Result<()> {
    let quiet = std::env::args().any(|a| a == startup::QUIET);
    unsafe {
        // Opening it again just shows that it is already running.
        if let Ok(running) = FindWindowW(CLASS, None) {
            return if quiet { Ok(()) } else { PostMessageW(Some(running), WM_WELCOME, WPARAM(0), LPARAM(0)) };
        }
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("Dynamic Island"), WS_POPUP,
            0, 0, 0, 0, None, None, Some(inst), None)?;
        let mut app = App::new(hwnd)?;
        app.place()?;
        if !quiet { app.welcome(); }
        APP.with(|a| *a.borrow_mut() = Some(app));
        add_tray(hwnd);
        banner::start();
        SetTimer(Some(hwnd), POLL, POLL_MS, None);

        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    // Release COM objects now: at thread exit Windows holds the loader lock and this can hang.
                    drop(APP.with(|a| a.borrow_mut().take()));
                    return Ok(());
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if with(|a| { if a.animating { a.frame(); } a.animating }) == Some(true) {
                if DwmFlush().is_err() { std::thread::sleep(Duration::from_millis(8)); } // waits for the next screen refresh
            } else {
                let _ = WaitMessage();
            }
        }
    }
}
