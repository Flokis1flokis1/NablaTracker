//! Finds out where in the play the game is from the `log.txt` that spice writes in its folder.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const GAME: &str = "ALTERNATIVE_GAME_SCENE";
const RESULT: &str = "RESULT_SCENE";

/// What is on the screen, for whoever only wants to know the current situation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Screen {
    #[default]
    Boot,
    Title,
    Entry,
    Mode,
    Select,
    Song,
    Result,
    /// Choosing songs or cards for a Megamix Battle.
    Megamix,
    Arena,
    MyRoom,
    /// Summary and goodbye at the end of a credit.
    End,
    Test,
}

impl Screen {
    /// Scenes that only appear on top of others or in passing do not count.
    fn of(scene: &str) -> Option<Self> {
        Some(match scene {
            "APPMAINFLOW" | "ONLINEUPDATE" => Self::Boot,
            "TITLEDEMO_FLOW" | "TITLE_SCENE" => Self::Title,
            "CARD_ENTRY_END_SCENE" => return None,
            "CARD_ENTRY_MODE_SELECT_SCENE" => Self::Mode,
            "NAME_ENTRY_SCENE" => Self::Entry,
            s if s.starts_with("CARD_ENTRY") => Self::Entry,
            "MUSICSELECT" => Self::Select,
            GAME => Self::Song,
            RESULT => Self::Result,
            "MEGAMIXBATTLE_SCENE" => Self::Megamix,
            "ARENA_MATCHMAKE_SCENE" | "STATION_SCENE" => Self::Arena,
            "MYROOM_SCENE" => Self::MyRoom,
            "T_RESULT_SCENE" | "TOTAL_RESULT_FLOW" | "CARD_OUT_SCENE" => Self::End,
            "TESTMODE_FLOW" => Self::Test,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    /// The song screen opened. Carries the song that was selected.
    Start(Option<u32>),
    /// The track showed up and the song is about to play.
    Track,
    /// Same song, from the beginning, without leaving the screen.
    Restart,
    Result,
    ResultLeft,
    /// Left the song without going through the result.
    Quit,
    /// The server confirmed it stored the score.
    Saved,
}

#[derive(Default)]
pub struct Scanner {
    playing: bool,
    /// Left the song screen; the next screen tells whether it went to the result.
    leaving: bool,
    /// Last song selected.
    pub song: Option<u32>,
    /// Which of its jackets was shown: the number of the first difficulty that uses it.
    pub art: u8,
    pub screen: Screen,
    rest: Vec<u8>,
}

impl Scanner {
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<Scene>) {
        self.rest.extend_from_slice(bytes);
        let Some(end) = self.rest.iter().rposition(|b| *b == b'\n') else { return };
        let tail = self.rest.split_off(end + 1);
        let lines = std::mem::replace(&mut self.rest, tail);
        out.extend(String::from_utf8_lossy(&lines).lines().filter_map(|l| self.line(l.trim_end())));
    }

    fn line(&mut self, l: &str) -> Option<Scene> {
        if let Some((_, scene)) = l.split_once("I:Attach: in ") {
            self.screen = Screen::of(scene).unwrap_or(self.screen);
            if self.screen == Screen::Title {
                self.song = None;
            }
            if scene == GAME {
                self.leaving = false;
                return (!std::mem::replace(&mut self.playing, true)).then_some(Scene::Start(self.song));
            }
            let left = std::mem::take(&mut self.leaving);
            return match scene {
                RESULT if left => Some(Scene::Result),
                _ => left.then_some(Scene::Quit),
            };
        }
        if let Some((_, scene)) = l.split_once("I:Detach: in ") {
            if scene == GAME {
                self.leaving = std::mem::take(&mut self.playing);
                return None;
            }
            return (scene == RESULT).then_some(Scene::ResultLeft);
        }
        // At the end of the song the game loads the result screen. If it drops it without leaving
        // the song, it is because the player chose to restart.
        if self.playing && l.contains("ReleasingIFS start") && l.ends_with("/result.ifs") {
            return Some(Scene::Restart);
        }
        // The game complains about voices missing from the sound bank right when the track shows up.
        if self.playing && l.contains("CtrlSound: Bank[2] doesn't have Voice[6]") {
            return Some(Scene::Track);
        }
        // In song select, the large jacket is loaded every time the cursor stops on a song.
        if !self.playing && l.ends_with("_b.png...") {
            let mut parts = l.rsplit_once("/jk_").map_or("", |n| n.1).split('_');
            if let Some(id) = parts.next().and_then(|n| n.parse().ok()) {
                self.song = Some(id);
                self.art = parts.next().and_then(|n| n.parse().ok()).unwrap_or(1);
            }
            return None;
        }
        l.contains("_save_m result ").then_some(Scene::Saved)
    }
}

/// Follows the file while the game writes to it.
pub struct Tail {
    path: PathBuf,
    file: Option<File>,
    pos: u64,
    pub scan: Scanner,
}

impl Tail {
    pub fn new(path: PathBuf) -> Self {
        Self { path, file: None, pos: 0, scan: Scanner::default() }
    }

    /// What happened since the last read. The first one only finds out the current situation: the
    /// file may be from an earlier play, or the tracker may have been opened in the middle of a song.
    pub fn poll(&mut self) -> Vec<Scene> {
        let mut out = vec![];
        let first = self.file.is_none();
        if first {
            self.file = File::open(&self.path).ok();
        }
        let Some(f) = &mut self.file else { return out };
        let len = f.metadata().map_or(0, |m| m.len());
        if len < self.pos {
            // The game was opened again and restarted the file.
            (self.pos, self.scan) = (0, Scanner::default());
        }
        if len > self.pos {
            let mut buf = vec![];
            if f.seek(SeekFrom::Start(self.pos)).is_ok() && f.take(len - self.pos).read_to_end(&mut buf).is_ok() {
                self.pos += buf.len() as u64;
                self.scan.feed(&buf, &mut out);
            }
        }
        if first {
            out.clear();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "[2026/12/25 14:24:20] ";

    fn run(lines: &[&str]) -> Vec<Scene> {
        let mut out = vec![];
        let text: String = lines.iter().map(|l| format!("{T}{l}\r\n")).collect();
        let mut s = Scanner::default();
        // In pieces, as it really arrives.
        for part in text.as_bytes().chunks(37) {
            s.feed(part, &mut out);
        }
        out
    }

    #[test]
    fn a_session_with_restart_and_result() {
        let got = run(&[
            "I:Attach: in MUSICSELECT",
            "M:TexLoader: Loading /data/music/0083_blackboard_chocho/jk_0083_1_b.png...",
            "M:TexLoader: Loading /data/music/1474_blacklotus_wa/jk_1474_1_b.png...",
            "M:TexLoader: Loading /data/music/0083_blackboard_chocho/jk_0083_1.png...",
            "I:Detach: in MUSICSELECT",
            "I:Attach: in ALTERNATIVE_GAME_SCENE",
            "I:Attach: out ALTERNATIVE_GAME_SCENE",
            "W:CtrlSound: Bank[2] doesn't have Voice[6].",
            "W:CtrlSound: Bank[2] doesn't have Voice[7].",
            "M:GraphicUtility: LoadingIFS start @Thread: ver07/result.ifs",
            "M:GraphicUtility: ReleasingIFS start @Thread: ver07/result.ifs",
            "M:GraphicUtility: ReleasingIFS start @Thread: ver07/result_ja.ifs",
            "I:Detach: in ALTERNATIVE_GAME_SCENE",
            "I:Attach: in RESULT_SCENE",
            "M:xrpc: game.sv7_save_m result make/pkt/comm/resp/fin=277/115/94930/45/0",
            "I:Detach: in RESULT_SCENE",
            "M:GraphicUtility: ReleasingIFS start @Thread: ver07/result.ifs",
            "I:Attach: in MUSICSELECT",
        ]);
        assert_eq!(got, [Scene::Start(Some(1474)), Scene::Track, Scene::Restart, Scene::Result, Scene::Saved, Scene::ResultLeft]);
    }

    #[test]
    fn leaving_without_a_result_is_a_quit() {
        let got = run(&["I:Attach: in ALTERNATIVE_GAME_SCENE", "I:Detach: in ALTERNATIVE_GAME_SCENE", "I:Attach: in MUSICSELECT", "I:Attach: in RESULT_SCENE"]);
        assert_eq!(got, [Scene::Start(None), Scene::Quit]);
    }

    #[test]
    fn knows_the_screen_even_when_it_starts_late() {
        let p = std::env::temp_dir().join(format!("nabla-screen-{}.txt", std::process::id()));
        let steps = [
            ("APPMAINFLOW", Screen::Boot),
            ("TITLEDEMO_FLOW", Screen::Title),
            ("WARNING_SCENE", Screen::Title),
            ("CARD_ENTRY_JOIN_SCENE", Screen::Entry),
            ("MUSICSELECT", Screen::Select),
            (GAME, Screen::Song),
            (RESULT, Screen::Result),
            ("CARD_ENTRY_MODE_SELECT_SCENE", Screen::Mode),
            ("CARD_OUT_SCENE", Screen::End),
        ];
        let mut text = String::new();
        for (scene, screen) in steps {
            text += &format!("{T}I:Attach: in {scene}\r\n{T}I:Attach: out {scene}\r\n");
            std::fs::write(&p, &text).unwrap();
            let mut t = Tail::new(p.clone());
            t.poll();
            assert_eq!(t.scan.screen, screen, "{scene}");
        }
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn old_contents_are_silent_and_a_new_log_starts_over() {
        let p = std::env::temp_dir().join(format!("nabla-log-{}.txt", std::process::id()));
        std::fs::write(&p, format!("{T}I:Attach: in ALTERNATIVE_GAME_SCENE\r\n{}", "x".repeat(300))).unwrap();
        let mut t = Tail::new(p.clone());
        assert_eq!(t.poll(), []);
        std::fs::write(&p, format!("{T}I:Attach: in ALTERNATIVE_GAME_SCENE\r\n")).unwrap();
        assert_eq!(t.poll(), [Scene::Start(None)]);
        assert_eq!(t.poll(), []);
        std::fs::remove_file(p).unwrap();
    }
}
