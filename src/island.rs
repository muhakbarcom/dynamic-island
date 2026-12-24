//! What the island shows and when. No Windows calls here, so it can be tested on its own.
use std::{collections::VecDeque, sync::Arc, time::Duration};

/// How long the cursor must rest on the screen edge, so passing by does not open the island.
const OPEN_DELAY: Duration = Duration::from_millis(100);
/// How long the island stays after the cursor leaves.
const CLOSE_DELAY: Duration = Duration::from_millis(300);
pub const NOTICE_TIME: Duration = Duration::from_secs(5);

/// Premultiplied BGRA, top row first.
#[derive(Debug, PartialEq)]
pub struct Icon { pub w: u32, pub h: u32, pub pixels: Vec<u8> }

/// Which app a notice came from and its number in the action center.
#[derive(Clone, Debug, PartialEq)]
pub struct Source { pub app_id: String, pub id: u32 }

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub app: String,
    pub title: String,
    pub body: String,
    /// Behind the first letter of the app name, when there is no icon.
    pub color: u32,
    pub icon: Option<Arc<Icon>>,
    /// None for this app's own notices, which open nothing.
    pub source: Option<Source>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Hidden,
    /// Opened by hovering, with nothing to report.
    Idle,
    Notice { id: u32, expanded: bool },
}

#[derive(Default)]
pub struct Island {
    current: Option<Notice>,
    queue: VecDeque<Notice>,
    id: u32,
    left: Duration,
    hover: bool,
    /// How long the cursor has disagreed with `hover`.
    pending: Duration,
    /// The cursor was already here when the notice arrived, so it does not count as reading it.
    ignore_hover: bool,
}

impl Island {
    pub fn push(&mut self, n: Notice) {
        self.queue.push_back(n);
        if self.current.is_none() { self.next(); }
    }

    /// The current notice still gets its time.
    pub fn drop_waiting(&mut self) { self.queue.clear(); }

    /// Closes the current notice and shows the next one, if any.
    pub fn next(&mut self) {
        self.current = self.queue.pop_front();
        if self.current.is_some() {
            self.id += 1;
            self.left = NOTICE_TIME;
            self.ignore_hover = self.hover;
        }
    }

    pub fn tick(&mut self, inside: bool, dt: Duration) {
        if inside == self.hover {
            self.pending = Duration::ZERO;
        } else {
            self.pending += dt;
            if self.pending >= if inside { OPEN_DELAY } else { CLOSE_DELAY } {
                self.hover = inside;
                self.pending = Duration::ZERO;
            }
        }
        if !self.hover { self.ignore_hover = false; }
        if self.current.is_some() && !self.reading() {
            self.left = self.left.saturating_sub(dt);
            if self.left.is_zero() { self.next(); }
        }
    }

    fn reading(&self) -> bool { self.hover && !self.ignore_hover }

    pub fn view(&self) -> View {
        match (&self.current, self.hover) {
            (Some(_), _) => View::Notice { id: self.id, expanded: self.reading() },
            (None, true) => View::Idle,
            (None, false) => View::Hidden,
        }
    }

    pub fn notice(&self) -> Option<&Notice> { self.current.as_ref() }
    pub fn waiting(&self) -> usize { self.queue.len() }
}

/// A value that moves to its target like a weight on a spring, with a slight overshoot.
#[derive(Clone, Copy)]
pub struct Spring {
    pub at: f32,
    pub to: f32,
    speed: f32,
}

impl Spring {
    pub fn new(at: f32) -> Spring { Spring { at, to: at, speed: 0.0 } }

    /// Returns true while still moving. `rest` is the distance that no longer shows.
    pub fn step(&mut self, dt: f32, rest: f32) -> bool {
        const STIFFNESS: f32 = 340.0;
        const DAMPING: f32 = 29.0;
        let steps = (dt * 480.0).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            self.speed += ((self.to - self.at) * STIFFNESS - self.speed * DAMPING) * h;
            self.at += self.speed * h;
        }
        if (self.to - self.at).abs() < rest && self.speed.abs() < rest * 10.0 { self.snap(); }
        self.at != self.to
    }

    pub fn snap(&mut self) { (self.at, self.speed) = (self.to, 0.0); }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(50);

    fn run(i: &mut Island, inside: bool, ms: u64) { for _ in 0..ms / 50 { i.tick(inside, FRAME); } }
    fn notice(title: &str) -> Notice { Notice { app: "A".into(), title: title.into(), body: String::new(), color: 0, icon: None, source: None } }
    fn title(i: &Island) -> &str { &i.notice().unwrap().title }

    #[test]
    fn hover_opens_after_a_rest_and_closes_after_leaving() {
        let mut i = Island::default();
        run(&mut i, true, 50);
        assert_eq!(i.view(), View::Hidden);
        run(&mut i, true, 50);
        assert_eq!(i.view(), View::Idle);
        run(&mut i, false, 250);
        assert_eq!(i.view(), View::Idle);
        run(&mut i, false, 50);
        assert_eq!(i.view(), View::Hidden);
    }

    #[test]
    fn notice_shows_without_hover_then_leaves() {
        let mut i = Island::default();
        i.push(notice("a"));
        run(&mut i, false, 4950);
        assert_eq!(i.view(), View::Notice { id: 1, expanded: false });
        run(&mut i, false, 50);
        assert_eq!(i.view(), View::Hidden);
    }

    #[test]
    fn hovering_a_notice_expands_it_and_stops_the_clock() {
        let mut i = Island::default();
        i.push(notice("a"));
        run(&mut i, true, 60_000);
        assert_eq!(i.view(), View::Notice { id: 1, expanded: true });
        run(&mut i, false, 6000);
        assert_eq!(i.view(), View::Hidden);
    }

    #[test]
    fn going_quiet_finishes_the_current_notice_only() {
        let mut i = Island::default();
        i.push(notice("a"));
        i.push(notice("b"));
        i.drop_waiting();
        assert_eq!(title(&i), "a");
        run(&mut i, false, 5000);
        assert_eq!(i.view(), View::Hidden);
    }

    #[test]
    fn notice_under_a_resting_cursor_still_leaves() {
        let mut i = Island::default();
        run(&mut i, true, 200);
        i.push(notice("a"));
        run(&mut i, true, 1000);
        assert_eq!(i.view(), View::Notice { id: 1, expanded: false });
        run(&mut i, false, 300);
        run(&mut i, true, 100);
        assert_eq!(i.view(), View::Notice { id: 1, expanded: true });
        i.next();
        assert_eq!(i.view(), View::Idle);
    }

    #[test]
    fn notices_wait_their_turn() {
        let mut i = Island::default();
        i.push(notice("a"));
        i.push(notice("b"));
        assert_eq!((title(&i), i.waiting()), ("a", 1));
        run(&mut i, false, 5000);
        assert_eq!((title(&i), i.waiting()), ("b", 0));
    }

    #[test]
    fn spring_settles_even_with_a_long_frame() {
        let mut s = Spring::new(0.0);
        s.to = 300.0;
        assert!(s.step(0.1, 0.1));
        for _ in 0..200 { s.step(1.0 / 60.0, 0.1); }
        assert_eq!(s.at, 300.0);
    }
}
