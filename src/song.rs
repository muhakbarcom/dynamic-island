//! What is playing, as any player reports it to Windows, and its buttons. Only asked for while the panel is open.
use crate::{island::Icon, listener::decode};
use std::{sync::{mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Arc}, time::Duration};
use windows::{
    core::*,
    Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    Win32::System::Com::*,
};

const EVERY: Duration = Duration::from_millis(500);
/// Three times the size it is drawn at, since wide pictures lose their sides.
const COVER_PX: u32 = 120;

/// Players take a moment to act, so look sooner after a button.
const SOON: Duration = Duration::from_millis(150);
const SOON_TIMES: u32 = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Icon>>,
    pub playing: bool,
    pub can_toggle: bool,
    pub can_next: bool,
}

pub enum Ask {
    /// Whether the panel is open. What is playing is sent for as long as it is.
    Panel(bool),
    /// Pause or play the song that was sent last.
    Toggle,
    Next,
}

pub fn start() -> (Sender<Ask>, Receiver<Option<Song>>) {
    let (ask, asked) = channel();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut player = Player::new();
        let (mut open, mut soon) = (false, 0);
        loop {
            let ask = if open {
                if tx.send(player.look().ok().flatten()).is_err() { return; }
                match asked.recv_timeout(if soon > 0 { SOON } else { EVERY }) {
                    Ok(a) => a,
                    Err(RecvTimeoutError::Timeout) => {
                        soon = u32::saturating_sub(soon, 1);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(a) = asked.recv() else { return };
                a
            };
            match ask {
                Ask::Panel(on) => {
                    open = on;
                    player = Player::new();
                }
                Ask::Toggle | Ask::Next => {
                    let _ = player.press(matches!(ask, Ask::Next)); // the next look shows what became of it
                    soon = SOON_TIMES;
                }
            }
        }
    });
    (ask, rx)
}

#[derive(Default)]
struct Player {
    shown: Option<Session>,
    /// The app whose button was pressed. It stays shown, even paused while another one plays.
    kept: Option<String>,
}

impl Player {
    fn new() -> Player {
        // Lets a debug build be tried on a test player while something else plays.
        #[cfg(debug_assertions)]
        if let Ok(id) = std::env::var("ISLAND_TEST_PLAYER") { return Player { shown: None, kept: Some(id) }; }
        Player::default()
    }

    fn look(&mut self) -> Result<Option<Song>> {
        let manager = Manager::RequestAsync()?.join()?;
        let sessions: Vec<Session> = manager.GetSessions()?.into_iter().collect();
        let states: Vec<(String, Status)> = sessions.iter().map(|s| (app(s), status(s))).collect();
        let current = manager.GetCurrentSession().ok().map(|s| app(&s));
        self.shown = pick(&states, current.as_deref(), self.kept.as_deref()).map(|i| sessions[i].clone());
        let Some(session) = &self.shown else { return Ok(None) };

        let playing = status(session) == Status::Playing;
        let can = session.GetPlaybackInfo()?.Controls()?;
        let p = session.TryGetMediaPropertiesAsync()?.join()?;
        Ok(Some(Song {
            title: p.Title()?.to_string().split_whitespace().collect::<Vec<_>>().join(" "),
            artist: p.Artist()?.to_string().trim().into(),
            cover: p.Thumbnail().and_then(|t| decode(t.OpenReadAsync()?.join()?, COVER_PX)).ok().map(Arc::new),
            playing,
            can_toggle: if playing { can.IsPauseEnabled()? } else { can.IsPlayEnabled()? },
            can_next: can.IsNextEnabled()?,
        }).filter(|s| !s.title.is_empty()))
    }

    fn press(&mut self, next: bool) -> Result<bool> {
        let Some(s) = &self.shown else { return Ok(false) };
        self.kept = Some(app(s));
        if next { s.TrySkipNextAsync() } else if status(s) == Status::Playing { s.TryPauseAsync() } else { s.TryPlayAsync() }?.join()
    }
}

fn app(s: &Session) -> String { s.SourceAppUserModelId().unwrap_or_default().to_string() }

fn status(s: &Session) -> Status { s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).unwrap_or(Status::Closed) }

/// Which player to show: the one just used, then one that plays, then the current one if it is paused.
fn pick(states: &[(String, Status)], current: Option<&str>, kept: Option<&str>) -> Option<usize> {
    let find = |id: Option<&str>, wanted: &[Status]| states.iter().position(|(app, s)| Some(app.as_str()) == id && wanted.contains(s));
    find(kept, &[Status::Playing, Status::Paused, Status::Changing])
        .or_else(|| find(current, &[Status::Playing]))
        .or_else(|| states.iter().position(|(_, s)| *s == Status::Playing))
        .or_else(|| find(current, &[Status::Paused, Status::Changing]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_player_that_matters() {
        let s = |list: &[(&str, Status)]| list.iter().map(|(a, s)| (a.to_string(), *s)).collect::<Vec<_>>();
        let both = s(&[("web", Status::Playing), ("music", Status::Paused)]);
        assert_eq!(pick(&both, Some("music"), None), Some(0));
        assert_eq!(pick(&both, Some("web"), Some("music")), Some(1));
        assert_eq!(pick(&both, None, Some("closed")), Some(0));
        let idle = s(&[("web", Status::Paused), ("music", Status::Paused)]);
        assert_eq!(pick(&idle, Some("music"), None), Some(1));
        assert_eq!(pick(&s(&[("web", Status::Stopped)]), Some("web"), Some("web")), None);
    }

    /// Needs a test player with two songs, playing the first; ISLAND_TEST_PLAYER holds part of its app id.
    #[test]
    #[ignore]
    fn buttons_reach_the_player() {
        let Ok(id) = std::env::var("ISLAND_TEST_PLAYER") else { return println!("skipped: no test player") };
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let sessions = Manager::RequestAsync().unwrap().join().unwrap().GetSessions().unwrap();
        let id = sessions.into_iter().map(|s| app(&s)).find(|a| a.contains(&id)).expect("test player not found");
        let mut p = Player { kept: Some(id), shown: None };
        let mut after = |next: Option<bool>| {
            if let Some(next) = next { assert!(p.press(next).unwrap()); }
            std::thread::sleep(Duration::from_millis(1000));
            p.look().unwrap().unwrap()
        };
        let first = after(None);
        assert!(first.playing && first.can_toggle && first.can_next);
        assert!(!after(Some(false)).playing);
        assert!(after(Some(false)).playing);
        assert_ne!(after(Some(true)).title, first.title);
    }

    #[test]
    fn asks_only_while_the_panel_is_open() {
        let (panel, songs) = start();
        assert!(songs.recv_timeout(Duration::from_millis(300)).is_err());
        panel.send(Ask::Panel(true)).unwrap();
        assert!(songs.recv_timeout(Duration::from_secs(5)).is_ok());
        panel.send(Ask::Panel(false)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        while songs.try_recv().is_ok() {}
        assert!(songs.recv_timeout(EVERY * 2).is_err());
    }
}
