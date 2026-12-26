//! Decides when to record, names the videos and looks after their list.

use crate::capture::{self, Capture, Done, Params};
use crate::game::fmt_level;
use crate::i18n::t;
use crate::scene::{Scene, Tail};
use crate::sound::From;
use crate::store::{Event, SAVE_FILE, local, parse_save};
use crate::tf;
use crate::watcher::Shared;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const LIST: &str = "recordings.json";
const GB: u64 = 1 << 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Sound {
    Game,
    Speakers,
    Off,
}

/// Choices of the recording tab.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub auto: bool,
    /// Without a chosen folder, nothing is recorded.
    pub folder: Option<PathBuf>,
    /// Includes the intro screen, before the track shows up.
    pub intro: bool,
    pub result_secs: u32,
    /// Also keeps attempts that were restarted or abandoned.
    pub keep_partial: bool,
    /// Videos shorter than this are discarded.
    pub min_secs: u32,
    pub screen: bool,
    pub scale: u32,
    pub fps: u32,
    pub quality: usize,
    pub hevc: bool,
    pub cursor: bool,
    pub sound: Sound,
    pub mic: bool,
    /// Percentage.
    pub mic_gain: u32,
    /// Space for the videos, in GB. 0 = no limit.
    pub limit_gb: u32,
}

/// Bits per pixel of each quality level.
pub const QUALITY: [f64; 4] = [0.06, 0.10, 0.16, 0.26];

impl Default for Options {
    fn default() -> Self {
        Self {
            auto: true,
            folder: None,
            intro: false,
            result_secs: 30,
            keep_partial: true,
            min_secs: 0,
            screen: false,
            scale: 100,
            fps: 60,
            quality: 1,
            hevc: false,
            cursor: false,
            sound: Sound::Game,
            mic: false,
            mic_gain: 100,
            limit_gb: 0,
        }
    }
}

impl Options {
    pub fn bpp(&self) -> f64 {
        QUALITY[self.quality.min(QUALITY.len() - 1)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Full,
    Restarted,
    Quit,
    Manual,
}

/// A finished video.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub path: PathBuf,
    /// When recording started.
    pub at: i64,
    pub secs: f64,
    pub bytes: u64,
    pub kind: Kind,
    pub mid: Option<u32>,
    /// Difficulty and score, when the play went all the way.
    pub result: Option<(u8, u32)>,
}

#[derive(Default)]
pub struct State {
    /// Start of the recording in progress and its song.
    pub now: Option<(Instant, Option<u32>)>,
    pub saving: bool,
    pub error: Option<String>,
    pub warning: Option<String>,
    pub clips: Vec<Clip>,
}

struct Take {
    cap: Capture,
    /// Ready, waiting for the track; if it is not noticed by then, starts anyway.
    armed: Option<Instant>,
    clip: Clip,
    until: Option<Instant>,
    delete: bool,
}

static QUIT: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Closes whatever is being recorded before the program exits; half an MP4 does not open.
pub fn shutdown() {
    QUIT.store(true, Relaxed);
    let end = Instant::now() + Duration::from_secs(20);
    while (BUSY.load(Relaxed) || capture::OPEN.load(Relaxed) > 0) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Replaces what Windows does not accept in file names with similar characters.
fn safe(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '\\' => '＼',
            '/' => '／',
            ':' => '：',
            '*' => '＊',
            '?' => '？',
            '"' => '”',
            '<' => '＜',
            '>' => '＞',
            '|' => '｜',
            c => c,
        })
        .take(90)
        .collect();
    s.trim_end_matches([' ', '.']).trim_start().to_owned()
}

fn free_name(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(format!("{name}.mp4"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| folder.join(format!("{name} ({n}).mp4"))).find(|p| !p.exists()).unwrap_or(first)
}

/// The most recent play after `at`, read from the end of the Asphyxia journal.
fn last_play(save: &Path, at: i64) -> Option<Event> {
    let mut f = std::fs::File::open(save).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(256 * 1024))).ok()?;
    let mut buf = vec![];
    f.read_to_end(&mut buf).ok()?;
    let save = parse_save(&String::from_utf8_lossy(&buf));
    save.events.into_values().flatten().filter(|e| e.t >= at).max_by_key(|e| e.t)
}

/// Deletes the oldest videos until they fit the limit. The newest one always stays.
fn trim(clips: &mut Vec<Clip>, limit: u64) {
    clips.sort_by_key(|c| c.at);
    let on_disk = |c: &Clip| std::fs::metadata(&c.path).map_or(0, |m| m.len());
    let mut total: u64 = clips.iter().map(on_disk).sum();
    let mut i = 0;
    while total > limit && i + 1 < clips.len() {
        let size = on_disk(&clips[i]);
        if size > 0 && std::fs::remove_file(&clips[i].path).is_ok() {
            total -= size;
            clips.remove(i);
        } else {
            i += 1;
        }
    }
}

struct Recorder {
    shared: Arc<Shared>,
    active: Option<Take>,
    closing: Vec<Take>,
    /// Start of the song whose score is not in the save yet, and until when to look for it.
    want: Option<(i64, Instant)>,
    /// Next time to look at the save.
    look: Instant,
    /// Scores found, by recording start.
    found: Vec<(i64, Event)>,
    /// Start of the last song that reached the result.
    ended: Option<i64>,
}

impl Recorder {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.shared.recorder()
    }

    fn name(&self, c: &Clip) -> String {
        let mut s = local(c.at).format("%Y-%m-%d %H-%M-%S").to_string();
        if let Some(mid) = c.mid {
            let songs = self.shared.songs();
            let song = songs.as_ref().and_then(|g| g.song(mid));
            s += &format!(" {}", song.map_or(format!("#{mid}"), |x| x.title.clone()));
            if let Some((ty, score)) = c.result {
                if let Some(ch) = song.and_then(|x| x.chart(ty)) {
                    s += &format!(" [{} {}]", ch.key.to_uppercase(), fmt_level(ch.level));
                }
                s += &format!(" {score}");
            }
        }
        match c.kind {
            Kind::Restarted => s += t(" (reiniciada)", " (restarted)", " (リスタート)"),
            Kind::Quit => s += t(" (incompleta)", " (incomplete)", " (途中終了)"),
            Kind::Full | Kind::Manual => {}
        }
        safe(&s)
    }

    fn start(&mut self, pid: u32, mid: Option<u32>, manual: bool) {
        let o = self.shared.store().cfg.record.clone();
        let Some(folder) = o.folder.clone() else { return };
        self.stop(Kind::Quit);
        let at = Local::now().timestamp_millis();
        let kind = if manual { Kind::Manual } else { Kind::Full };
        let mut clip = Clip { path: PathBuf::new(), at, secs: 0.0, bytes: 0, kind, mid, result: None };
        let mut st = self.shared.recorder();
        (st.error, st.warning) = (None, None);
        if let Err(e) = std::fs::create_dir_all(&folder) {
            st.error = Some(format!("{}: {e}", folder.display()));
            return;
        }
        if capture::free_space(&folder).is_some_and(|n| n < GB) {
            st.error = Some(t("Menos de 1 GB livre no disco dos vídeos: a gravação não começou.", "Less than 1 GB free on the video drive: recording did not start.", "保存先の空き容量が1GB未満のため、録画を開始しませんでした。").into());
            return;
        }
        drop(st);
        clip.path = free_name(&folder, &self.name(&clip));
        let wait = !manual && !o.intro;
        let cap = Capture::start(Params {
            pid,
            path: clip.path.clone(),
            wait,
            screen: o.screen,
            scale: o.scale,
            fps: o.fps,
            bpp: o.bpp(),
            hevc: o.hevc,
            cursor: o.cursor,
            sound: match o.sound {
                Sound::Game => Some(From::Process(pid)),
                Sound::Speakers => Some(From::Speakers),
                Sound::Off => None,
            },
            mic: o.mic.then_some(o.mic_gain as f32 / 100.0),
        });
        if !wait {
            self.state().now = Some((Instant::now(), mid));
        }
        let armed = wait.then(|| Instant::now() + Duration::from_secs(90));
        self.active = Some(Take { cap, armed, clip, until: None, delete: false });
    }

    /// Actually starts the recording that was ready.
    fn go(&mut self) {
        let Some(a) = self.active.as_mut().filter(|a| a.armed.is_some()) else { return };
        a.armed = None;
        a.cap.go();
        let mid = a.clip.mid;
        self.state().now = Some((Instant::now(), mid));
        self.shared.repaint();
    }

    fn stop(&mut self, kind: Kind) {
        let Some(mut a) = self.active.take() else { return };
        a.cap.stop();
        // Whoever reached the result has a full play, no matter how it stopped.
        if a.until.is_none() && a.clip.kind == Kind::Full {
            a.clip.kind = kind;
        }
        let partial = matches!(a.clip.kind, Kind::Restarted | Kind::Quit);
        a.delete = partial && !self.shared.store().cfg.record.keep_partial;
        self.closing.push(a);
        self.state().now = None;
    }

    fn event(&mut self, e: Scene, pid: u32) {
        // A manual recording only stops when the user says so.
        let manual = self.active.as_ref().is_some_and(|a| a.clip.kind == Kind::Manual);
        let (auto, secs) = {
            let s = self.shared.store();
            (s.cfg.record.auto, s.cfg.record.result_secs)
        };
        match e {
            Scene::Start(mid) if auto && !manual => self.start(pid, mid, false),
            Scene::Track => self.go(),
            Scene::Restart if !manual => {
                let mid = self.active.as_ref().and_then(|a| a.clip.mid);
                self.stop(Kind::Restarted);
                if auto {
                    self.start(pid, mid, false);
                }
            }
            Scene::Result if !manual => {
                self.ended = self.active.as_ref().map(|a| a.clip.at);
                if let Some(a) = &mut self.active {
                    a.until = Some(Instant::now() + Duration::from_secs(secs as u64));
                }
            }
            Scene::ResultLeft if !manual => self.stop(Kind::Full),
            Scene::Quit if !manual => self.stop(Kind::Quit),
            Scene::Saved => self.want = self.ended.take().map(|at| (at, Instant::now() + Duration::from_secs(15))),
            _ => {}
        }
    }

    fn close(&mut self, take: Take, r: Result<Done, String>) {
        let o = self.shared.store().cfg.record.clone();
        let mut clip = take.clip;
        match r {
            Err(e) => self.state().error = Some(e),
            // Stopped before the track showed up: there is no video.
            Ok(d) if d.secs == 0.0 => {}
            Ok(d) => {
                let short = clip.kind != Kind::Manual && d.secs < o.min_secs as f64;
                if take.delete || short {
                    let _ = std::fs::remove_file(&clip.path);
                    return;
                }
                if let Some(m) = d.mute {
                    self.state().warning = Some(tf!("O último vídeo saiu sem parte do som: {}", "The last video is missing some sound: {}", "直前の動画は一部の音声がありません: {}", m));
                } else if d.dropped as f64 > d.secs * o.fps as f64 * 0.02 {
                    self.state().warning = Some(tf!("A placa de vídeo não acompanhou e o último vídeo perdeu {} quadros. Diminua o tamanho, os quadros por segundo ou a qualidade.", "The graphics card could not keep up and the last video lost {} frames. Lower the size, the frame rate or the quality.", "グラフィックカードの処理が追いつかず、直前の動画は{}フレーム欠落しました。サイズ、フレームレート、画質を下げてください。", d.dropped));
                }
                clip.secs = d.secs;
                clip.bytes = std::fs::metadata(&clip.path).map_or(0, |m| m.len());
                self.rename(&mut clip);
                let mut st = self.shared.recorder();
                st.clips.push(clip);
                if o.limit_gb > 0 {
                    trim(&mut st.clips, o.limit_gb as u64 * GB);
                }
                drop(st);
                self.save_list();
            }
        }
    }

    /// Adjusts the file name to what is known now. If the video is open, it stays as it is.
    fn rename(&self, c: &mut Clip) {
        let Some(folder) = c.path.parent() else { return };
        let name = self.name(c);
        if c.path.file_stem().is_some_and(|s| s.to_string_lossy() == name) {
            return;
        }
        let to = free_name(folder, &name);
        if std::fs::rename(&c.path, &to).is_ok() {
            c.path = to;
        }
    }

    fn save_list(&self) {
        let path = self.shared.store().file(LIST);
        let st = self.shared.recorder();
        let tmp = path.with_extension("json.tmp");
        let ok = serde_json::to_vec_pretty(&st.clips).is_ok_and(|b| std::fs::write(&tmp, b).is_ok());
        if ok {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    /// One step of what does not depend on scenes: deadlines, closed files and scores that arrived.
    fn tick(&mut self, save: &Path) {
        if self.active.as_ref().is_some_and(|a| a.armed.is_some_and(|t| Instant::now() >= t)) {
            self.go();
        }
        if let Some(a) = &self.active {
            if a.until.is_some_and(|u| Instant::now() >= u) {
                self.stop(Kind::Full);
            } else if let Some(r) = a.cap.finished() {
                // Stopped on its own: an error, or the game window closed.
                let mut a = self.active.take().unwrap();
                if a.until.is_none() && a.clip.kind == Kind::Full {
                    a.clip.kind = Kind::Quit;
                }
                self.state().now = None;
                self.close(a, r);
                self.shared.repaint();
            }
        }
        let mut i = 0;
        while i < self.closing.len() {
            match self.closing[i].cap.finished() {
                Some(r) => {
                    let take = self.closing.remove(i);
                    self.close(take, r);
                    self.shared.repaint();
                }
                None => i += 1,
            }
        }
        if let Some((at, end)) = self.want.filter(|_| Instant::now() >= self.look) {
            self.look = Instant::now() + Duration::from_millis(500);
            if let Some(e) = last_play(save, at) {
                self.found.push((at, e));
                self.want = None;
            } else if Instant::now() > end {
                self.want = None;
            }
        }
        for k in (0..self.found.len()).rev() {
            let (at, e) = self.found[k];
            let clip = self.state().clips.iter().find(|c| c.at == at).cloned();
            let Some(mut c) = clip else {
                // Still being recorded or closed; if not, it was discarded.
                if !self.active.iter().chain(&self.closing).any(|a| a.clip.at == at) {
                    self.found.remove(k);
                }
                continue;
            };
            self.found.remove(k);
            (c.mid, c.result) = (Some(e.mid), Some((e.ty, e.score)));
            self.rename(&mut c);
            if let Some(old) = self.state().clips.iter_mut().find(|c| c.at == at) {
                *old = c;
            }
            self.save_list();
            self.shared.repaint();
        }
        let saving = !self.closing.is_empty();
        self.state().saving = saving;
        BUSY.store(saving || self.active.is_some(), Relaxed);
    }
}

pub fn spawn(shared: Arc<Shared>) {
    let list = shared.store().file(LIST);
    let clips = std::fs::read(&list).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    shared.recorder().clips = clips;
    std::thread::spawn(move || {
        let mut rec = Recorder { shared: shared.clone(), active: None, closing: vec![], want: None, look: Instant::now(), found: vec![], ended: None };
        let mut tail: Option<(u32, Tail)> = None;
        let mut save = PathBuf::new();
        loop {
            if QUIT.load(Relaxed) {
                rec.stop(Kind::Quit);
                rec.tick(&save);
                if rec.closing.is_empty() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            let pid = shared.pid.load(Relaxed);
            if pid == 0 {
                rec.stop(Kind::Quit);
                shared.manual.store(false, Relaxed);
                tail = None;
            } else {
                if tail.as_ref().is_none_or(|t| t.0 != pid) {
                    let dir = shared.store().cfg.game_dir.clone();
                    save = dir.join(SAVE_FILE);
                    tail = Some((pid, Tail::new(dir.join("log.txt"))));
                }
                if let Some((_, t)) = &mut tail {
                    for e in t.poll() {
                        rec.event(e, pid);
                        shared.repaint();
                    }
                }
                if shared.manual.swap(false, Relaxed) {
                    if rec.active.is_some() {
                        rec.stop(Kind::Quit);
                    } else {
                        rec.start(pid, None, true);
                    }
                    shared.repaint();
                }
            }
            rec.tick(&save);
            // With the game closed there is nothing to follow.
            let idle = pid == 0 && rec.closing.is_empty() && rec.want.is_none();
            std::thread::sleep(Duration::from_millis(if idle { 500 } else { 60 }));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_valid_on_windows() {
        assert_eq!(safe("2026 A/B: \"C\"? <D>|E* ..."), "2026 A／B： ”C”？ ＜D＞｜E＊");
    }

    #[test]
    fn trim_removes_the_oldest_but_never_the_newest() {
        let d = std::env::temp_dir().join(format!("nabla-trim-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clip = |at: i64| {
            let path = d.join(format!("{at}.mp4"));
            std::fs::write(&path, [0; 100]).unwrap();
            Clip { path, at, secs: 1.0, bytes: 100, kind: Kind::Full, mid: None, result: None }
        };
        let mut v = vec![clip(3), clip(1), clip(2)];
        trim(&mut v, 250);
        assert_eq!(v.iter().map(|c| c.at).collect::<Vec<_>>(), [2, 3]);
        assert!(!d.join("1.mp4").exists());
        trim(&mut v, 10);
        assert_eq!(v.len(), 1);
        assert!(d.join("3.mp4").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn options_from_an_older_version_keep_working() {
        let o: Options = serde_json::from_str(r#"{"fps":30}"#).unwrap();
        assert_eq!((o.fps, o.result_secs, o.auto, o.folder), (30, 30, true, None));
    }
}
