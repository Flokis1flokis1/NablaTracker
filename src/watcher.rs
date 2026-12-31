//! Watches the game process: syncs the scores and writes look changes when it closes.

use crate::i18n::{t, time};
use crate::presence;
use crate::procs::{self, Busy};
use crate::game::Game;
#[cfg(windows)]
use crate::record;
use crate::store::{Derived, SAVE_FILE, Store};
use crate::tf;
use chrono::Local;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

const POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    Synced,
    GameClosed,
    Late,
    LookApplied,
}

/// Last event, kept without text so it follows language changes.
#[derive(Clone, Copy)]
pub struct Status {
    why: Why,
    at: i64,
    added: usize,
    first: bool,
}

impl Status {
    pub fn text(&self) -> String {
        if self.first {
            return tf!("{} scores importados", "{} scores imported", "{}件のスコアを読み込みました", self.added);
        }
        let why = match self.why {
            Why::Synced => t("Sincronizado", "Synced", "同期済み"),
            Why::GameClosed => t("Jogo fechado, atualizado", "Game closed, updated", "ゲーム終了、更新済み"),
            Why::Late => t("Atualizado", "Updated", "更新済み"),
            Why::LookApplied => t("Mudanças gravadas no jogo", "Changes saved to the game", "変更を保存しました"),
        };
        let n = match self.added {
            0 => t("nenhuma jogada nova", "no new plays", "新しいプレーなし").to_owned(),
            1 => t("1 jogada nova", "1 new play", "新しいプレー1件").to_owned(),
            n => tf!("{} jogadas novas", "{} new plays", "新しいプレー{}件", n),
        };
        let at = time(self.at);
        if self.why == Why::LookApplied {
            return format!("{why} ({at})");
        }
        tf!("{} às {}: {}", "{} at {}: {}", "{} ({}): {}", why, at, n)
    }
}

#[derive(Default)]
pub struct State {
    pub derived: Arc<Derived>,
    pub status: Option<Status>,
    /// What is preventing the look from being written now.
    pub busy: Option<Busy>,
    pub error: Option<String>,
    pub last_sync: Option<i64>,
    pub discord: Option<presence::Status>,
    /// Session that just ended (start, end) and the user has not seen yet.
    pub finished: Option<(i64, i64)>,
}

pub struct Shared {
    pub store: Mutex<Store>,
    state: Mutex<State>,
    pub playing: AtomicBool,
    /// Game process; 0 while it is closed.
    pub pid: AtomicU32,
    /// When it was opened, in ms since 1970.
    pub opened: AtomicI64,
    #[cfg(windows)]
    /// Request to start or stop a recording by hand.
    pub manual: AtomicBool,
    #[cfg(windows)]
    recorder: Mutex<record::State>,
    songs: Mutex<Option<Arc<Game>>>,
    /// There are look changes waiting to be written.
    pub waiting: AtomicBool,
    repaint: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn new(store: Store, repaint: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        let waiting = store.cfg.pending.values().any(|c| !c.is_empty());
        Arc::new(Self {
            waiting: AtomicBool::new(waiting),
            store: Mutex::new(store),
            state: Mutex::default(),
            playing: AtomicBool::new(false),
            pid: AtomicU32::new(0),
            opened: AtomicI64::new(0),
            #[cfg(windows)]
            manual: AtomicBool::new(false),
            #[cfg(windows)]
            recorder: Mutex::default(),
            songs: Mutex::default(),
            repaint: Box::new(repaint),
        })
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(windows)]
    pub fn recorder(&self) -> MutexGuard<'_, record::State> {
        self.recorder.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Song catalog, for the threads that work without the interface.
    pub fn songs(&self) -> MutexGuard<'_, Option<Arc<Game>>> {
        self.songs.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(windows)]
    pub fn repaint(&self) {
        (self.repaint)();
    }

    /// Notes the game process, which the recorder follows. `None` when it closes.
    fn follow(&self, run: Option<&procs::Running>) {
        self.opened.store(run.map_or(0, |r| r.start), Ordering::Relaxed);
        self.pid.store(run.map_or(0, |r| r.pid), Ordering::Relaxed);
    }

    /// Syncs and publishes the result to the interface. Returns whether it worked.
    pub fn sync(&self, why: Why) -> bool {
        let res = self.store().sync();
        let mut st = self.state();
        let ok = res.is_ok();
        match res {
            Ok(r) => {
                let now = Local::now().timestamp_millis();
                st.status = Some(Status { why, at: now, added: r.added, first: r.first_import });
                st.derived = Arc::new(r.derived);
                st.last_sync = Some(now);
                st.error = None;
            }
            Err(e) => st.error = Some(e),
        }
        drop(st);
        (self.repaint)();
        ok
    }

    /// Writes pending look changes if nothing is using the save. Otherwise they stay queued.
    pub fn try_apply(&self) {
        // The store lock holds back our other reads and writes while the file changes.
        let mut store = self.store();
        let busy = procs::save_in_use();
        let changed = {
            let mut st = self.state();
            std::mem::replace(&mut st.busy, busy) != busy
        };
        if busy.is_some() {
            drop(store);
            if changed {
                (self.repaint)();
            }
            return;
        }
        let res = store.apply_pending();
        drop(store);
        self.waiting.store(false, Ordering::Relaxed);
        match res {
            Ok(true) => {
                self.sync(Why::LookApplied);
            }
            Ok(false) => {}
            Err(e) => self.state().error = Some(e),
        }
        (self.repaint)();
    }
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Waits for Asphyxia to finish writing (file unchanged for 2 s, 20 s at most).
fn wait_until_settled(path: &Path) {
    let end = Instant::now() + Duration::from_secs(20);
    let mut last = stamp(path);
    let mut quiet = 0;
    while quiet < 2 && Instant::now() < end {
        std::thread::sleep(Duration::from_secs(1));
        let now = stamp(path);
        quiet = if now == last { quiet + 1 } else { 0 };
        last = now;
    }
}

/// Handles the end of a session: notes its duration and updates the scores.
fn finish(shared: &Shared, save: &Path, start: i64, end: i64, auto: bool) {
    if let Err(e) = shared.store().log_session(start, end) {
        shared.state().error = Some(e);
    }
    if auto {
        wait_until_settled(save);
        if shared.sync(Why::GameClosed) {
            shared.state().finished = Some((start, end));
        }
    }
    (shared.repaint)();
}

pub fn spawn(shared: Arc<Shared>) {
    std::thread::spawn(move || {
        // Late writes right after closing also count.
        let mut late: Option<(Instant, Option<(SystemTime, u64)>)> = None;
        loop {
            let (dir, auto) = {
                let s = shared.store();
                (s.cfg.game_dir.clone(), s.cfg.auto_sync)
            };
            let save = dir.join(SAVE_FILE);
            if let Some(mut run) = procs::game(&dir) {
                shared.playing.store(true, Ordering::Relaxed);
                shared.follow(Some(&run));
                (shared.repaint)();
                let start = run.start;
                let end = loop {
                    // While the game runs, this thread sleeps until the system says it closed.
                    let asleep = run.wait(60_000);
                    if !asleep {
                        std::thread::sleep(POLL);
                    }
                    if let Some(r) = procs::game(&dir) {
                        run = r;
                        shared.follow(Some(&run));
                        continue;
                    }
                    let end = Local::now().timestamp_millis();
                    shared.follow(None);
                    // Checks again, so as not to mistake a launcher restart for the end.
                    std::thread::sleep(POLL * 2);
                    match procs::game(&dir) {
                        Some(r) => {
                            run = r;
                            shared.follow(Some(&run));
                        }
                        None => break end,
                    }
                };
                shared.playing.store(false, Ordering::Relaxed);
                finish(&shared, &save, start, end, auto);
                late = auto.then(|| (Instant::now() + Duration::from_secs(60), stamp(&save)));
            }
            if let Some((until, mark)) = late {
                if stamp(&save) != mark {
                    wait_until_settled(&save);
                    late = Some((until, stamp(&save)));
                    shared.sync(Why::Late);
                } else if Instant::now() > until {
                    late = None;
                }
            }
            if shared.waiting.load(Ordering::Relaxed) {
                shared.try_apply();
            }
            std::thread::sleep(POLL);
        }
    });
}
