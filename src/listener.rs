//! Reads the notifications Windows receives. The change event only works for packaged apps, and asking for the list
//! keeps Windows busy for almost half a second. So this watches when Windows last wrote its notification database,
//! without opening what is in it, and asks only after a change.
use crate::island::{Icon, Notice, Source};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::{mpsc::{channel, Receiver, Sender}, Arc}, time::{Duration, Instant, SystemTime}};
use windows::{
    core::*,
    ApplicationModel::AppInfo,
    Foundation::Size,
    Storage::Streams::IRandomAccessStreamWithContentType,
    Win32::{
        Foundation::{E_FAIL, SIZE},
        Graphics::{Gdi::*, Imaging::*},
        System::{Com::*, WinRT::CreateStreamOverRandomAccessStream},
        UI::Shell::*,
    },
    UI::Notifications::{Management::*, *},
};

const EVERY: Duration = Duration::from_millis(250);
/// Ask anyway after this long, since where Windows keeps the database is not documented.
const ASK_ANYWAY: Duration = Duration::from_secs(60);
/// The same, when the database is not where it is expected.
const ASK_BLIND: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_secs(2);
/// Right after signing in, Windows may not answer yet. After this many failures it counts as no access.
const PATIENCE: u32 = 15;
/// Twice the size it is drawn at, to stay sharp on scaled screens.
const ICON_PX: u32 = 60;
const MAX_BODY: usize = 500;

pub enum Event {
    Notice(Notice),
    /// Whether Windows lets this app read notifications. Sent when it changes.
    Access(bool),
    /// The app with this name could not be opened.
    NotOpened(String),
}

/// The sender is for other threads that have something to report.
pub fn start() -> (Sender<Event>, Receiver<Event>) {
    let (tx, rx) = channel();
    let ours = tx.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Ends only when the app stops listening; any Windows error gets a fresh start.
        let mut reader = Reader::default();
        while let Ok(wait) = reader.step(&tx) { std::thread::sleep(wait); }
    });
    (ours, rx)
}

struct Closed;

#[derive(Default)]
struct Reader {
    /// None until the first look, whose notifications are old news.
    seen: Option<HashSet<u32>>,
    icons: HashMap<String, Option<Arc<Icon>>>,
    access: Option<bool>,
    failures: u32,
    /// When the list was last asked for, and the state of the database just before.
    asked: Option<(Instant, Option<Stamp>)>,
}

/// Changes whenever Windows writes to its notification database.
type Stamp = [Option<(SystemTime, u64)>; 2];

fn stamp() -> Option<Stamp> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications");
    let s = ["wpndatabase.db", "wpndatabase.db-wal"].map(|f| {
        let m = std::fs::metadata(folder.join(f)).ok()?;
        Some((m.modified().ok()?, m.len()))
    });
    s.iter().any(Option::is_some).then_some(s)
}

fn should_ask(asked: Option<(Instant, Option<Stamp>)>, now: Option<Stamp>) -> bool {
    let Some((at, before)) = asked else { return true };
    now != before || at.elapsed() >= if now.is_some() { ASK_ANYWAY } else { ASK_BLIND }
}

impl Reader {
    fn step(&mut self, tx: &Sender<Event>) -> std::result::Result<Duration, Closed> {
        let access = allowed(self.access.is_none());
        self.failures = if access.is_ok() { 0 } else { self.failures + 1 };
        if (1..PATIENCE).contains(&self.failures) { return Ok(RETRY); }
        let access = access.unwrap_or(false);
        if self.access.replace(access) != Some(access) { tx.send(Event::Access(access)).map_err(|_| Closed)?; }
        if !access {
            self.seen = None; // what arrives meanwhile is old news once access returns
            self.asked = None;
            return Ok(RETRY);
        }
        let now = stamp();
        if !should_ask(self.asked, now) { return Ok(EVERY); }
        let Ok(all) = current() else { return Ok(RETRY) };
        self.asked = Some((Instant::now(), now));
        let Some(seen) = &mut self.seen else {
            self.seen = Some(all.iter().map(|(id, _)| *id).collect());
            return Ok(EVERY);
        };
        for (_, n) in all.into_iter().filter(|(id, _)| seen.insert(*id)) {
            if let Some(n) = read(&n, &mut self.icons) { tx.send(Event::Notice(n)).map_err(|_| Closed)?; }
        }
        Ok(EVERY)
    }
}

fn allowed(ask: bool) -> Result<bool> {
    let listener = UserNotificationListener::Current()?;
    let mut status = listener.GetAccessStatus()?;
    if ask && status == UserNotificationListenerAccessStatus::Unspecified { status = listener.RequestAccessAsync()?.join()?; }
    Ok(status == UserNotificationListenerAccessStatus::Allowed)
}

/// Everything in the action center, oldest first.
fn current() -> Result<Vec<(u32, UserNotification)>> {
    let list = UserNotificationListener::Current()?.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut all: Vec<_> = list.into_iter().filter_map(|n| Some((n.CreationTime().ok()?.UniversalTime, n.Id().ok()?, n))).collect();
    all.sort_by_key(|(time, id, _)| (*time, *id));
    Ok(all.into_iter().map(|(_, id, n)| (id, n)).collect())
}

fn read(n: &UserNotification, icons: &mut HashMap<String, Option<Arc<Icon>>>) -> Option<Notice> {
    let lines = lines(n).unwrap_or_default();
    let info = n.AppInfo().ok();
    let app = info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or("Windows".into());
    let app_id = info.as_ref().and_then(|i| i.AppUserModelId().ok());
    let source = app_id.as_ref().and_then(|a| Some(Source { app_id: a.to_string(), id: n.Id().ok()? }));
    let icon = info.zip(app_id).and_then(|(i, id)| {
        icons.entry(id.to_string()).or_insert_with(|| logo(&i).or_else(|_| shell_icon(&id)).ok().map(Arc::new)).clone()
    });
    Some(Notice { source, ..compose(app, &lines, icon)? })
}

fn lines(n: &UserNotification) -> Result<Vec<String>> {
    let binding = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    binding.GetTextElements()?.into_iter().map(|t| Ok(t.Text()?.to_string())).collect()
}

/// The first line is the title. None if there is nothing to read.
fn compose(app: String, lines: &[String], icon: Option<Arc<Icon>>) -> Option<Notice> {
    let mut lines = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
    let title = lines.next()?.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = lines.collect::<Vec<_>>().join("\n").chars().take(MAX_BODY).collect();
    const COLORS: [u32; 6] = [0xFF1F9D57, 0xFFC5392C, 0xFF2F6BDB, 0xFF5B4BC4, 0xFFB3541E, 0xFF0F7C86];
    let color = COLORS[app.bytes().map(usize::from).sum::<usize>() % COLORS.len()];
    Some(Notice { app, title, body, color, icon, source: None })
}

/// Store apps have a logo of their own.
fn logo(app: &AppInfo) -> Result<Icon> {
    let side = ICON_PX as f32;
    decode(app.DisplayInfo()?.GetLogo(Size { Width: side, Height: side })?.OpenReadAsync()?.join()?, ICON_PX)
}

/// A picture scaled to `side` pixels along its longest edge.
pub fn decode(source: IRandomAccessStreamWithContentType, side: u32) -> Result<Icon> {
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&source)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let picture = wic.CreateFormatConverter()?;
        picture.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        picture.GetSize(&mut w, &mut h)?;
        let ratio = side as f32 / w.max(h).max(1) as f32;
        let fit = |v: u32| ((v as f32 * ratio).round() as u32).max(1);
        let (w, h) = (fit(w), fit(h));
        let scaled = wic.CreateBitmapScaler()?;
        scaled.Initialize(&picture, w, h, WICBitmapInterpolationModeFant)?;
        let mut pixels = vec![0; (w * h * 4) as usize];
        scaled.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok(Icon { w, h, pixels })
    }
}

/// Other apps only have the icon of their Start menu entry.
fn shell_icon(id: &HSTRING) -> Result<Icon> {
    let side = ICON_PX as i32;
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{id}")), None)?;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)?;
        let mut pixels = vec![0u8; (side * side * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side, biHeight: -side, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let dc = GetDC(None);
        let rows = GetDIBits(dc, bitmap, 0, side as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap.into());
        if rows == 0 { return Err(E_FAIL.into()); }
        if pixels.chunks(4).all(|p| p[3] == 0) { pixels.chunks_mut(4).for_each(|p| p[3] = 255); }
        // Some icons come with plain alpha. A color above its alpha is impossible in premultiplied data.
        if pixels.chunks(4).any(|p| p[..3].iter().any(|&c| c > p[3])) {
            for p in pixels.chunks_mut(4) {
                let a = p[3] as u16;
                for c in &mut p[..3] { *c = (*c as u16 * a / 255) as u8; }
            }
        }
        Ok(Icon { w: ICON_PX, h: ICON_PX, pixels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(lines: &[&str]) -> Option<(String, String)> {
        let lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
        compose("App".into(), &lines, None).map(|n| (n.title, n.body))
    }

    #[test]
    fn first_line_is_the_title_and_the_rest_the_body() {
        assert_eq!(made(&["Rina", "Halo", "Lagi di mana?"]), Some(("Rina".into(), "Halo\nLagi di mana?".into())));
    }

    #[test]
    fn blank_lines_are_skipped_and_an_empty_notice_dropped() {
        assert_eq!(made(&["", " Judul\nbaru "]), Some(("Judul baru".into(), "".into())));
        assert_eq!(made(&["", "  "]), None);
    }

    #[test]
    fn long_body_is_cut_between_letters() {
        assert_eq!(made(&["a", &"é".repeat(900)]).unwrap().1.chars().count(), MAX_BODY);
    }

    #[test]
    fn asks_only_when_the_database_changed() {
        let a = Some([Some((SystemTime::UNIX_EPOCH, 1)), None]);
        let b = Some([Some((SystemTime::UNIX_EPOCH, 2)), None]);
        let just_now = Instant::now();
        assert!(should_ask(None, a));
        assert!(!should_ask(Some((just_now, a)), a));
        assert!(should_ask(Some((just_now, a)), b));
        assert!(!should_ask(Some((just_now, None)), None));
    }

    /// Needs access to the notifications on this PC. Prints counts only, never what they say.
    #[test]
    #[ignore]
    fn reads_this_pc() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        assert!(allowed(false).unwrap());
        let all = current().unwrap();
        let mut icons = HashMap::new();
        let read = all.iter().filter_map(|(_, n)| read(n, &mut icons)).count();
        println!("{} notifications, {read} readable, {} apps, {} with icon", all.len(), icons.len(), icons.values().flatten().count());
    }
}
