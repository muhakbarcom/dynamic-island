//! How the island looks. Units are 96-dpi pixels, measured from the top left of the canvas.
use crate::{battery::{Battery, Power}, canvas::{Canvas, Rect}, island::Notice, song::Song};
use windows::{core::Result, Win32::Graphics::DirectWrite::IDWriteTextFormat, Win32::System::SystemInformation::GetLocalTime};

/// Room for the largest island plus the spring's overshoot.
pub const CANVAS: (f32, f32) = (460.0, 240.0);
/// Space between the screen edge and the island.
pub const TOP: f32 = 8.0;
pub const SMALL: (f32, f32) = (120.0, 34.0);
/// The clock alone, and wide enough for the battery.
pub const IDLE: (f32, f32) = (208.0, 76.0);
const IDLE_WIDE: f32 = 284.0;
/// A song also needs room for its buttons.
const IDLE_SONG: f32 = 324.0;
const SONG: f32 = 56.0;
const NOTICE: (f32, f32) = (384.0, 82.0);
const MAX_RADIUS: f32 = 34.0;

const WHITE: u32 = 0xFFFFFFFF;
const SOFT: u32 = 0xFFB4B4BA;
const INK: u32 = 0xFF000000;

const PAD: f32 = 20.0;
const ICON: f32 = 42.0;
const BODY_TOP: f32 = 52.0;
const CLOSE_ROW: f32 = 46.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Close,
    /// Play or pause.
    Toggle,
    Next,
    /// The whole notice.
    Open,
}

pub struct Fonts { clock: IDWriteTextFormat, bold: IDWriteTextFormat, text: IDWriteTextFormat, small: IDWriteTextFormat, symbol: IDWriteTextFormat }

impl Fonts {
    pub fn new(c: &Canvas) -> Result<Fonts> {
        Ok(Fonts { clock: c.font(26.0, true)?, bold: c.font(14.0, true)?, text: c.font(14.0, false)?, small: c.font(12.0, false)?, symbol: c.symbols(14.0)? })
    }
}

fn body_width(island: f32) -> f32 { island - PAD * 2.0 - ICON - 12.0 }

pub fn notice_size(c: &Canvas, f: &Fonts, n: &Notice, expanded: bool) -> Result<(f32, f32)> {
    if !expanded { return Ok(NOTICE); }
    let body = c.text_height(&n.body, &f.text, body_width(NOTICE.0))?.min(76.0); // four lines
    Ok((NOTICE.0, BODY_TOP + body + CLOSE_ROW))
}

pub fn button(r: Rect, b: Button) -> Rect {
    match b {
        Button::Open => r,
        Button::Toggle => Rect { x: r.x + r.w - 18.0 - 68.0, y: r.y + IDLE.1 + 1.0, w: 34.0, h: 34.0 },
        Button::Next => Rect { x: r.x + r.w - 18.0 - 34.0, y: r.y + IDLE.1 + 1.0, w: 34.0, h: 34.0 },
        Button::Close => Rect { x: r.x + r.w - 16.0 - 76.0, y: r.y + r.h - 14.0 - 28.0, w: 76.0, h: 28.0 },
    }
}

pub fn shell(c: &Canvas, r: Rect) {
    let radius = (r.h / 2.0).min(MAX_RADIUS);
    c.fill(r, radius, INK);
    c.outline(r, radius, 0x30FFFFFF);
}

pub fn idle_size(battery: bool, song: bool) -> (f32, f32) {
    (if song { IDLE_SONG } else if battery { IDLE_WIDE } else { IDLE.0 }, IDLE.1 + if song { SONG } else { 0.0 })
}

pub fn idle(c: &Canvas, f: &Fonts, r: Rect, battery: Option<Battery>, song: Option<&Song>, hot: Option<Button>) -> Result<()> {
    let t = unsafe { GetLocalTime() };
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let date = format!("{}, {} {}", DAYS[t.wDayOfWeek as usize % 7], t.wDay, MONTHS[(t.wMonth as usize).clamp(1, 12) - 1]);
    if let Some(s) = song {
        let cover = Rect { x: r.x + 22.0, y: r.y + IDLE.1 - 2.0, w: 40.0, h: 40.0 };
        match &s.cover {
            Some(picture) => c.cover(picture, cover, 9.0)?,
            None => {
                c.fill(cover, 9.0, 0xFF2C2C30);
                c.label("♪", &f.bold, cover, SOFT)?;
            }
        }
        let (x, w) = (cover.x + 52.0, button(r, Button::Toggle).x - 8.0 - cover.x - 52.0);
        let top = if s.artist.is_empty() { 10.0 } else { 1.0 };
        c.text(&s.title, &f.bold, Rect { x, y: cover.y + top, w, h: 20.0 }, WHITE)?;
        c.text(&s.artist, &f.small, Rect { x, y: cover.y + 21.0, w, h: 17.0 }, SOFT)?;
        // Always in the same place, so a quick second click never lands on the other one.
        for (b, works, symbol) in [(Button::Toggle, s.can_toggle, if s.playing { "\u{E769}" } else { "\u{E768}" }), (Button::Next, s.can_next, "\u{E893}")] {
            let at = button(r, b);
            if hot == Some(b) { c.fill(at, at.h / 2.0, 0xFF2C2C30); }
            c.label(symbol, &f.symbol, at, if works { WHITE } else { 0xFF5A5A60 })?;
        }
    }
    let mid = r.y + IDLE.1 / 2.0;
    let clock = Rect { w: if battery.is_some() { r.w - 108.0 } else { r.w }, ..r };
    c.label(&format!("{:02}:{:02}", t.wHour, t.wMinute), &f.clock, Rect { y: mid - 28.0, h: 36.0, ..clock }, WHITE)?;
    c.label(&date, &f.small, Rect { y: mid + 7.0, h: 18.0, ..clock }, SOFT)?;
    let Some(b) = battery else { return Ok(()) };

    c.fill(Rect { x: r.x + clock.w, y: mid - 19.0, w: 1.0, h: 38.0 }, 0.0, 0xFF2C2C30);
    let shell = Rect { x: r.x + clock.w + 18.0, y: mid - 16.0, w: 27.0, h: 13.0 };
    c.outline(shell, 4.0, SOFT);
    c.fill(Rect { x: shell.x + shell.w + 1.0, y: shell.y + 4.0, w: 2.0, h: 5.0 }, 1.0, SOFT);
    let color = if b.is_low() { 0xFFFF6258 } else if b.power == Power::Charging { 0xFF3DD16A } else { WHITE };
    c.fill(Rect { x: shell.x + 2.0, y: shell.y + 2.0, w: ((shell.w - 4.0) * b.percent as f32 / 100.0).max(2.0), h: shell.h - 4.0 }, 2.0, color);
    c.text(&format!("{}%", b.percent), &f.bold, Rect { x: shell.x + 36.0, y: mid - 19.5, w: 50.0, h: 20.0 }, if b.is_low() { color } else { WHITE })?;
    c.text(&b.label(), &f.small, Rect { x: shell.x, y: mid + 7.0, w: 88.0, h: 18.0 }, SOFT)
}

pub fn notice(c: &Canvas, f: &Fonts, r: Rect, n: &Notice, waiting: usize, expanded: bool, hot: Option<Button>) -> Result<()> {
    let icon = Rect { x: r.x + PAD, y: r.y + (NOTICE.1 - ICON) / 2.0, w: ICON, h: ICON };
    if let Some(i) = &n.icon {
        c.fill(icon, 12.0, 0xFF2C2C30); // many app icons are white on transparent
        c.icon(i, Rect { x: icon.x + 6.0, y: icon.y + 6.0, w: ICON - 12.0, h: ICON - 12.0 })?;
    } else {
        c.fill(icon, 12.0, n.color);
        c.label(&n.app.chars().take(1).collect::<String>().to_uppercase(), &f.bold, icon, WHITE)?;
    }

    let (x, w) = (icon.x + ICON + 12.0, body_width(r.w));
    let more = if waiting > 0 { format!("{}  ·  {waiting} more", n.app) } else { n.app.clone() };
    c.text(&more, &f.small, Rect { x, y: r.y + 12.0, w, h: 17.0 }, SOFT)?;
    c.text(&n.title, &f.bold, Rect { x, y: r.y + 30.0, w, h: 20.0 }, WHITE)?;
    let below = if expanded { CLOSE_ROW } else { 10.0 };
    c.text(&n.body, &f.text, Rect { x, y: r.y + BODY_TOP - 2.0, w, h: (r.h - BODY_TOP - below + 2.0).max(20.0) }, SOFT)?;
    if expanded {
        let b = button(r, Button::Close);
        c.fill(b, 14.0, if hot == Some(Button::Close) { 0xFF48484E } else { 0xFF2C2C30 });
        c.label("Close", &f.small, b, WHITE)?;
    }
    Ok(())
}
