//! Tells Discord what is being played, through the local connection it offers to other programs.

use crate::game::Game;
use crate::i18n::t;
use crate::scene::{Screen, Tail};
use crate::watcher::Shared;
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

#[cfg(windows)]
#[path = "presence/windows.rs"]
mod os;
#[cfg(not(windows))]
#[path = "presence/linux.rs"]
mod os;

/// Public id of the Discord application that gives the activity its name and icon.
const APP: &str = "1586390890342121495";
/// Discord accepts five changes every 20 s.
const GAP: Duration = Duration::from_millis(4_200);
const RETRY: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Shown,
    /// Discord is not open.
    Closed,
    Refused,
}

impl Status {
    pub fn text(self) -> &'static str {
        match self {
            Status::Shown => t("Aparecendo no Discord agora.", "Showing on Discord now.", "Discordに表示中です。"),
            Status::Closed => t("O Discord não está aberto.", "Discord is not open.", "Discordが起動していません。"),
            Status::Refused => t("O Discord recusou a conexão.", "Discord refused the connection.", "Discordに接続を拒否されました。"),
        }
    }
}

/// Where Discord can fetch the jacket of a chart. It only accepts pictures that are on the internet.
fn jacket(id: u32, key: Option<&str>) -> Option<String> {
    let mut lines = include_str!("../assets/jackets.txt").lines();
    let top: u32 = lines.next()?.parse().ok()?;
    // Songs that the first site does not have.
    if let Some((_, pic)) = lines.filter_map(|l| l.split_once(' ')).find(|l| l.0.parse() == Ok(id)) {
        return (pic != "-").then(|| format!("https://p.eagate.573.jp/game/sdvx/vii/common/jacket.html?img={pic}"));
    }
    let name = match key.unwrap_or("nov") {
        "adv" => "ADVANCED",
        "exh" => "EXHAUST",
        "inf" => "INFINITE",
        "grv" => "GRAVITY",
        "hvn" => "HEAVENLY",
        "vvd" => "VIVID",
        "xcd" => "EXCEED",
        "mxm" => "MAXIMUM",
        "ult" => "ULTIMATE",
        _ => "NOVICE",
    };
    (id <= top).then(|| format!("https://fairyjoke.net/api/games/sdvx/musics/{id}/{name}.png"))
}

/// Discord wants between 2 and 128 characters.
fn fit(s: &str) -> String {
    let mut s: String = s.chars().take(128).collect();
    while s.chars().count() < 2 {
        s.push('\u{200b}');
    }
    s
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Now {
    screen: Screen,
    song: Option<u32>,
    /// Number of the jacket on the screen: some difficulties have their own.
    art: u8,
    /// In seconds since 1970.
    since: i64,
}

fn activity(now: Now, game: Option<&Game>) -> Value {
    let shows_song = matches!(now.screen, Screen::Select | Screen::Song | Screen::Result);
    let song = now.song.filter(|_| shows_song).and_then(|id| game?.song(id));
    let what = match now.screen {
        Screen::Boot => t("Abrindo o jogo", "Starting the game", "ゲーム起動中"),
        Screen::Title => t("Na tela de título", "On the title screen", "タイトル画面"),
        Screen::Entry => t("Entrando no jogo", "Logging in", "エントリー中"),
        Screen::Mode => t("Escolhendo o modo", "Choosing a mode", "モード選択中"),
        Screen::Select => t("Escolhendo a música", "Choosing a song", "選曲中"),
        Screen::Song => t("Jogando", "Playing", "プレー中"),
        Screen::Result => t("Vendo o resultado", "Looking at the result", "リザルト画面"),
        Screen::Megamix => "MEGAMIX BATTLE",
        Screen::Arena => "ARENA BATTLE",
        Screen::MyRoom => t("No My Room", "In My Room", "マイルーム"),
        Screen::End => t("Terminando a partida", "Finishing the game", "ゲーム終了画面"),
        Screen::Test => t("No menu de teste", "In the test menu", "テストモード"),
    };
    let mut a = json!({ "type": 0, "instance": false, "timestamps": { "start": now.since } });
    let Some(s) = song else {
        a["details"] = fit(what).into();
        return a;
    };
    a["details"] = fit(&s.title).into();
    a["state"] = fit(if now.screen == Screen::Song { &s.artist } else { what }).into();
    let drawn = s.chart(now.art.saturating_sub(1));
    if let Some(url) = jacket(s.id, drawn.map(|c| c.key)) {
        a["assets"] = json!({ "large_image": url, "large_text": fit(&format!("{} / {}", s.title, s.artist)) });
    }
    a
}

/// The conversation with Discord: messages in JSON, preceded by their kind and size.
struct Link<S> {
    io: S,
    count: u64,
}

impl<S: Read + Write> Link<S> {
    fn send(&mut self, kind: u32, body: &[u8]) -> io::Result<()> {
        // In a single write: Discord does not put the pieces together.
        let mut b = Vec::with_capacity(8 + body.len());
        b.extend(kind.to_le_bytes());
        b.extend((body.len() as u32).to_le_bytes());
        b.extend(body);
        self.io.write_all(&b)
    }

    fn answer(&mut self) -> io::Result<Value> {
        loop {
            let mut head = [0; 8];
            self.io.read_exact(&mut head)?;
            let [kind, len] = [0, 4].map(|i| u32::from_le_bytes(head[i..i + 4].try_into().unwrap()));
            if len > 1 << 20 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut body = vec![0; len as usize];
            self.io.read_exact(&mut body)?;
            match kind {
                1 => return Ok(serde_json::from_slice(&body)?),
                3 => self.send(4, &body)?,
                2 => return Err(io::Error::new(io::ErrorKind::PermissionDenied, String::from_utf8_lossy(&body))),
                _ => {}
            }
        }
    }

    fn open(io: S, app: &str) -> io::Result<Self> {
        let mut l = Self { io, count: 0 };
        l.send(0, json!({ "v": 1, "client_id": app }).to_string().as_bytes())?;
        l.answer()?;
        Ok(l)
    }

    /// `false` if Discord did not like the content.
    fn set(&mut self, pid: u32, activity: &Value) -> io::Result<bool> {
        self.count += 1;
        let nonce = self.count.to_string();
        let msg = json!({ "cmd": "SET_ACTIVITY", "nonce": nonce, "args": { "pid": pid, "activity": activity } });
        self.send(1, msg.to_string().as_bytes())?;
        loop {
            let a = self.answer()?;
            if a["nonce"] == nonce.as_str() {
                return Ok(a["evt"] != "ERROR");
            }
        }
    }
}

/// Follows one run of the game.
struct Follow {
    pid: u32,
    tail: Tail,
    now: Now,
}

impl Follow {
    fn new(pid: u32, dir: &Path, opened: i64) -> Self {
        let now = Now { screen: Screen::Boot, song: None, art: 1, since: opened / 1000 };
        Self { pid, tail: Tail::new(dir.join("log.txt")), now }
    }

    fn step(&mut self) -> Now {
        let events = self.tail.poll();
        let screen = self.tail.scan.screen;
        // The clock starts over with each song and each retry; in the menus it keeps counting.
        let again = screen == Screen::Song && events.iter().any(|e| matches!(e, crate::scene::Scene::Start(_) | crate::scene::Scene::Restart));
        if again || (screen == Screen::Song) != (self.now.screen == Screen::Song) {
            self.now.since = chrono::Local::now().timestamp();
        }
        self.now.screen = screen;
        self.now.art = self.tail.scan.art;
        self.now.song = self.tail.scan.song;
        self.now
    }
}

pub fn spawn(shared: Arc<Shared>) {
    let app = std::env::var("NABLA_DISCORD_APP").unwrap_or_else(|_| APP.into());
    if app.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let mut game: Option<Follow> = None;
        let mut link: Option<Link<os::Pipe>> = None;
        let mut shown = Value::Null;
        let mut next = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let pid = shared.pid.load(Relaxed);
            let (on, dir) = {
                let s = shared.store();
                (s.cfg.discord, s.cfg.game_dir.clone())
            };
            if pid == 0 || !on {
                // Discord takes the activity down when the connection ends.
                (game, link, shown) = (None, None, Value::Null);
                continue;
            }
            if game.as_ref().is_none_or(|g| g.pid != pid) {
                game = Some(Follow::new(pid, &dir, shared.opened.load(Relaxed)));
            }
            let now = game.as_mut().unwrap().step();
            let songs = shared.songs().clone();
            let want = activity(now, songs.as_deref());
            if want == shown || Instant::now() < next {
                continue;
            }
            let mut attempt = || -> io::Result<bool> {
                if link.is_none() {
                    link = Some(Link::open(os::connect()?, &app)?);
                }
                link.as_mut().unwrap().set(pid, &want)
            };
            let status = match attempt() {
                Ok(ok) => {
                    // Something it refused would be refused again.
                    shown = want;
                    next = Instant::now() + GAP;
                    if ok { Status::Shown } else { Status::Refused }
                }
                Err(e) => {
                    (link, shown) = (None, Value::Null);
                    next = Instant::now() + RETRY;
                    if e.kind() == io::ErrorKind::PermissionDenied { Status::Refused } else { Status::Closed }
                }
            };
            shared.state().discord = Some(status);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct Fake {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Read for Fake {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            // A little at a time, as it may really arrive.
            let n = b.len().min(5);
            self.input.read(&mut b[..n])
        }
    }

    impl Write for Fake {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.output.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn fake(msgs: &[(u32, &str)]) -> Fake {
        let mut v = vec![];
        for (kind, body) in msgs {
            v.extend(kind.to_le_bytes());
            v.extend((body.len() as u32).to_le_bytes());
            v.extend(body.as_bytes());
        }
        Fake { input: Cursor::new(v), output: vec![] }
    }

    #[test]
    fn talks_to_discord() {
        let io = fake(&[(1, r#"{"evt":"READY"}"#), (3, "ping"), (1, r#"{"nonce":"1","evt":null}"#), (1, r#"{"nonce":"2","evt":"ERROR"}"#)]);
        let mut l = Link::open(io, "123").unwrap();
        assert!(l.set(7, &json!({})).unwrap());
        assert!(!l.set(7, &json!({})).unwrap());
        assert!(l.set(7, &json!({})).is_err());
        let out = String::from_utf8_lossy(&l.io.output).into_owned();
        assert!(out.contains(r#""client_id":"123""#) && out.contains("SET_ACTIVITY") && out.contains("ping"));
        let refused = Link::open(fake(&[(2, r#"{"code":4000}"#)]), "x").err().unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn every_jacket_has_an_address() {
        assert_eq!(jacket(1474, Some("mxm")).unwrap(), "https://fairyjoke.net/api/games/sdvx/musics/1474/MAXIMUM.png");
        assert!(jacket(2419, Some("exh")).unwrap().starts_with("https://p.eagate.573.jp/"));
        assert_eq!(jacket(99_999, None), None);
        for l in include_str!("../assets/jackets.txt").lines().skip(1) {
            let (id, pic) = l.split_once(' ').unwrap();
            assert!(id.parse::<u32>().is_ok() && (pic == "-" || pic.len() == 22), "{l}");
        }
    }

    #[test]
    fn texts_fit_what_discord_accepts() {
        assert_eq!(fit("ボ").chars().count(), 2);
        assert_eq!(fit(&"あ".repeat(300)).chars().count(), 128);
        let a = activity(Now { screen: Screen::Select, song: Some(1), art: 1, since: 5 }, None);
        assert!(a["details"].is_string() && a.get("assets").is_none());
    }
}
