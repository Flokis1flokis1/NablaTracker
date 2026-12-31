# Nabla Tracker

A program to monitor your progress on SOUND VOLTEX NABLA. It is a song and asset database for your own copy
of the game, and it shows how you are improving by day, week and month. Leave it open while you play and it
updates your scores by itself every time the game closes.

It runs on **Windows** and **Linux**, in English (default), Portuguese and Japanese.

- [What it does](#what-it-does)
- [What you need](#what-you-need)
- [Installation](#installation)
- [First use](#first-use)
- [Building it yourself](#building-it-yourself)
- [Dependencies](#dependencies)
- [How it works](#how-it-works)
- [Troubleshooting](#troubleshooting)
- [Credits](#credits)
- [License](#license)

## What it does

| Tab | What is there | Windows | Linux |
|---|---|:---:|:---:|
| **Home** | Profile, equipped navigator, hours played, clear marks and your top 50 VOLFORCE | ✔ | ✔ |
| **Songs** | Every song with title, artist, jacket, charts, radar and your scores, with search and filters. Right-click a song to copy its title or artist | ✔ | ✔ |
| **Progress** | Plays, new bests and VOLFORCE by day, week, month or since the beginning | ✔ | ✔ |
| **For you** | Your most played songs and new songs similar to the ones you like | ✔ | ✔ |
| **Training** | What got better and worse this week, your weak points and charts to practice them | ✔ | ✔ |
| **Look** | Changes navigator (with alternative versions), appeal card, title, frame, NEMSYS, backgrounds, music and stamps | ✔ | ✔ |
| **Options** | Changes the options of the game's second screen: judgment, timing, lane speed, gauge, mirror, colors and more | ✔ | ✔ |
| **Record** | Records each play to a video by itself | ✔ | – |
| **Discord** | Shows the game screen, song and jacket on your Discord profile (Settings turns it off) | ✔ | ✔ |
| **Assets** | Gallery of the images in your game folder | ✔ | ✔ |
| **Settings** | Language, game folder, syncing and profile | ✔ | ✔ |

Recording relies on capture and encoding features that are part of Windows, so the Linux version does not
have that tab. Everything else is the same.

## What you need

**Both systems**

- Your own SOUND VOLTEX NABLA folder, run with [spice2x](https://spice2x.github.io). The game is not included.
- [Asphyxia CORE](https://asphyxia-core.github.io) with the `sdvx@asphyxia` plugin, with its `savedata`
  folder **inside the game folder**. The scores are read from `savedata/sdvx@asphyxia.db`.
- A graphics driver with OpenGL 2.1 or newer.

The program looks for these files inside the game folder:

```
data/others/music_db.xml        songs (this is how the folder is recognized)
data/music/                     jackets
data/graphics/                  cards, navigators, interface images and others
savedata/sdvx@asphyxia.db       your scores
plugins/sdvx@asphyxia/          item names for the Look tab, level and skill badges
```

No game image comes with the program: it reads them from your folder while it runs. If one is missing, it
draws something simple of its own in its place, and everything keeps working.

**Windows**: Windows 10 version 2004 or newer, or Windows 11, 64-bit. Nothing else to install.

**Linux**: a 64-bit x86 distribution with a graphical session (X11 or Wayland). The game itself runs through
Wine or Proton; the tracker is a native program and does not need them.

| Download | For |
|---|---|
| `NablaTracker-x86_64.AppImage` | Any distribution with glibc 2.17 or newer, which is nearly all of them. One file, nothing to install |
| `nabla-tracker_<version>_amd64.deb` | Ubuntu 20.04, Debian 11, Mint 20 or newer, and others based on them |
| `nabla-tracker-linux-x86_64.tar.gz` | The same reach as the AppImage, with an installer for your user |
| `nabla-tracker-linux-x86_64-musl.tar.gz` | Distributions with musl: Alpine, Void (musl) and similar |

The AppImage brings the libraries that may be missing, and the `.deb` installs what it needs. For the
`.tar.gz` files, a desktop installation normally has every library already. If something is missing:

| Distribution | Command |
|---|---|
| Ubuntu, Debian, Mint | `sudo apt install libgl1 libegl1 libgl1-mesa-dri libx11-xcb1 libxcursor1 libxi6 libxkbcommon0 libxkbcommon-x11-0 libwayland-egl1 fontconfig xdg-utils` |
| Fedora, RHEL, AlmaLinux | `sudo dnf install mesa-libGL mesa-libEGL mesa-dri-drivers libX11-xcb libXcursor libXi libxkbcommon libxkbcommon-x11 libwayland-egl fontconfig xdg-utils` |
| Arch, Manjaro | `sudo pacman -S --needed mesa libglvnd libx11 libxcursor libxi libxkbcommon libxkbcommon-x11 wayland fontconfig xdg-utils` |
| openSUSE | `sudo zypper install Mesa-dri Mesa-libGL1 Mesa-libEGL1 libX11-xcb1 libXcursor1 libXi6 libxkbcommon0 libxkbcommon-x11-0 libwayland-egl1 fontconfig xdg-utils` |
| Alpine | `sudo apk add mesa-gl mesa-egl mesa-dri-gallium libx11 libxcb libxcursor libxi libxkbcommon libxkbcommon-x11 libgcc wayland-libs-egl fontconfig xdg-utils` |

Optional, for any of them: a desktop portal (`xdg-desktop-portal`, present in GNOME, KDE and others) or `zenity` for
the "Choose folder" window. Without them, type the path in the field right above the button. Noto CJK fonts
complete the few song titles with Korean letters or unusual symbols.

## Installation

Download the files from the [Releases](https://github.com/Flokis1flokis1/NablaTracker/releases) page.

### Windows

1. Create a folder for the program, for example `nabla-tracker` inside the game folder. There it finds the
   game by itself.
2. Put `NablaTracker.exe` in it and open it. Your history is kept in a `userdata` folder next to it.

Windows may warn that the program is from an unknown publisher, because it is not signed: click
**More info → Run anyway**.

To update, close the program and replace the `.exe`. To remove it, delete the folder; `userdata` has your
history, so keep a copy if you want it.

### Linux

**AppImage**: allow it to run and open it. Keep it wherever you like; inside the game folder it finds the game
by itself. To update, replace the file. To remove it, delete it.

```sh
chmod +x NablaTracker-x86_64.AppImage
./NablaTracker-x86_64.AppImage
```

If it complains about FUSE, install `fuse3`, or run it with `APPIMAGE_EXTRACT_AND_RUN=1` in front.

**.deb** (Ubuntu, Debian, Mint): installs the program and its entry in the applications menu. To update,
install the new file the same way. To remove it, run `sudo apt remove nabla-tracker`.

```sh
sudo apt install ./nabla-tracker_*_amd64.deb
```

**.tar.gz**: installs for your user only, without root, in `~/.local/bin` and the applications menu. To update,
run the `install.sh` of the new version. To remove it, run `./install.sh --uninstall`.

```sh
tar xzf nabla-tracker-linux-x86_64.tar.gz
cd nabla-tracker-linux-x86_64
./install.sh
```

Your history is kept in `~/.local/share/nabla-tracker` (or in `$XDG_DATA_HOME/nabla-tracker`), and
uninstalling does not delete it. If there is a `userdata` folder next to the program, that one is used.

NixOS does not run programs made for other distributions directly: use `appimage-run` with the AppImage, or
build from source.

## First use

1. If the game folder was not found, choose it in **Settings → Game folder**. On Linux it is the real folder,
   for example `/home/you/Games/sdvx`, not the `C:` or `Z:` path seen inside Wine.
2. Your current scores are imported at once.
3. Leave the tracker open, minimized if you like, while you play. When the game closes, the scores are updated
   and a summary of the session appears. If the tracker was closed, it catches up the next time you open it.

### Changing the look and the game options

Asphyxia only accepts changes to its save while it is closed. If the game or Asphyxia is open, your change
waits in a queue and is written when both close. Before each write the save is copied to `backups`, inside the
data folder (the 10 most recent copies are kept). To go back, close everything and copy one of them over
`savedata/sdvx@asphyxia.db`; plays made after that copy are lost from the save.

The **Options** tab has everything on the second screen's 各種設定 page, except the headphone volume, which the
game does not read from the save, and the lane preview. The cabinet lights are not there either. The game
reads the options when you card in, so changes show up from the next session on. ARS and S-CRITICAL do nothing
in LIGHT START, and the challenge option only exists in PREMIUM TIME.

### Recording (Windows)

Choose the video folder in the **Record** tab; without it, nothing is recorded. Recording starts when the
track appears and stops 30 seconds after the result opens, or earlier if you leave it. If you restart the
song, the video stops at once and another one begins. File names carry the date, song, difficulty and score.

- Encoding is done by the graphics card. If it cannot keep up, the tab tells you.
- Only the game window is recorded, even with another one on top. In exclusive fullscreen, use
  "The whole screen".
- The game's sound can only be recorded in shared mode (spice's `-wasapishared` option).
- With a space limit, the tracker deletes the oldest videos that it recorded itself, and no other file.

## Building it yourself

You need [Rust](https://rustup.rs) 1.95 or newer and Git.

```sh
git clone https://github.com/Flokis1flokis1/NablaTracker.git
cd NablaTracker
```

### Windows

1. Install Rust with the GNU toolchain, and [MinGW-w64](https://winlibs.com), which provides the linker and
   the tool that embeds the icon:

   ```powershell
   rustup default stable-x86_64-pc-windows-gnu
   winget install --id BrechtSanders.WinLibs.POSIX.UCRT -e
   ```

2. Open a new terminal in the project folder and run:

   ```powershell
   powershell -ExecutionPolicy Bypass -File build.ps1
   ```

The result is `NablaTracker.exe` in the project folder.

### Linux

1. Install a C linker: `build-essential` (Ubuntu, Debian), `gcc` (Fedora, openSUSE), `base-devel` (Arch) or
   `build-base` (Alpine). No development packages of other libraries are needed.
2. Build and install:

   ```sh
   cargo build --release
   tools/pack_linux.sh target/release/nabla-tracker nabla-tracker-local
   nabla-tracker-local/install.sh
   ```

On musl distributions, build with `RUSTFLAGS="-C target-feature=-crt-static" cargo build --release`; a fully
static program cannot load the graphics driver.

A program built this way runs on distributions as new as yours or newer. The published one is linked against
glibc 2.17 with [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild):

```sh
cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.17
```

To make the packages from the resulting executable:

```sh
tools/pack_deb.sh <executable>         # needs dpkg-deb
tools/pack_appimage.sh <executable>    # needs curl; downloads appimagetool
```

### Tests

```sh
cargo test                                  # unit tests
python3 tools/demo_game.py /tmp/demo        # fake game folder with made-up songs, to try the program
```

The [build workflow](.github/workflows/build.yml) builds both versions, runs the program on several
distributions and checks score updates with a stand-in for the game in Wine. Start it from the Actions tab;
pushing a `v*` tag also prepares a draft release.

## Dependencies

Cargo downloads all of these when building; there is nothing to install by hand. Exact versions are in
`Cargo.lock`.

| Crate | Used for | System |
|---|---|---|
| [eframe / egui](https://github.com/emilk/egui) | Window and interface (OpenGL) | both |
| [image](https://crates.io/crates/image) | Reading PNG images | both |
| [rfd](https://crates.io/crates/rfd) | "Choose folder" window | both |
| [roxmltree](https://crates.io/crates/roxmltree) | Reading the game's XML files | both |
| [encoding_rs](https://crates.io/crates/encoding_rs) | Shift-JIS text | both |
| [serde](https://serde.rs), [serde_json](https://crates.io/crates/serde_json) | Save, history and settings | both |
| [md5](https://crates.io/crates/md5) | Finding images inside the game's `.ifs` packages | both |
| [chrono](https://crates.io/crates/chrono) | Dates and time zones | both |
| [memmap2](https://crates.io/crates/memmap2) | System fonts without copying them to memory | both |
| [windows-sys](https://github.com/microsoft/windows-rs) | Noticing when the game opens and closes | Windows |
| [windows, windows-core](https://github.com/microsoft/windows-rs) | Recording: screen capture, encoding and sound | Windows |

Embedded fonts: Michroma and M PLUS 1p (SIL Open Font License, texts in `assets/fonts`). The licenses of every
library that ends up in the programs are in [THIRD_PARTY.txt](THIRD_PARTY.txt), generated by
`tools/third_party.py`.

## How it works

- Game files are only read. The only game-side file ever written is the Asphyxia save, when you apply a change
  in the Look tab. The program does not connect to the internet.
- For the Discord activity, it talks to the Discord app on the same computer. Discord itself fetches the
  jackets, from [fairyjoke.net](https://fairyjoke.net) and from the official game site; `tools/jackets.py`
  updates the list of the ones that come from the latter.
- Asphyxia keeps only the best result of each chart, with the dates of the first and last play. So what
  happened before you installed the tracker is approximate, and the score of an attempt that did not beat your
  best is not available (the play is counted, without its score).
- Play time is not in the save either. The tracker measures each session while it is open and estimates the
  rest: plays less than 20 minutes apart count as one session.
- On Linux the game is recognized by looking in `/proc` for the `spice` process running from your game folder.

| File | Contents |
|---|---|
| `game.rs`, `images.rs` | Song catalog, assets and image loading |
| `ifs.rs` | Reading images from the game's `.ifs` packages |
| `store.rs` | Save reading, history and statistics |
| `watcher.rs`, `procs.rs`, `procs/` | Noticing the game, for each system |
| `coach.rs`, `period.rs` | Recommendations, training and time ranges |
| `custom.rs`, `crew.rs` | Look options, navigators, and writing changes to the save |
| `options.rs` | Options of the second screen: where each one is saved, and the tab |
| `scene.rs`, `presence.rs` | What the game is showing, from its log, and the Discord activity |
| `record.rs`, `capture.rs`, `sound.rs`, `film.rs` | Recording (Windows only) |
| `i18n.rs` | Languages: each text is written in all three where it is used |
| `app.rs`, `pages.rs`, `more.rs`, `charts.rs`, `theme.rs` | Interface |

## Troubleshooting

- **"Game folder not found"**: choose the folder that contains `data`, not `data` itself or the one above.
- **Scores do not show up**: check that `savedata/sdvx@asphyxia.db` is inside the game folder. If Asphyxia
  lives elsewhere, link its `savedata` folder there.
- **Linux: the window does not open**: run `nabla-tracker` in a terminal to see the message; it is usually a
  missing package from the table above. `LIBGL_ALWAYS_SOFTWARE=1 nabla-tracker` tells whether the graphics
  driver is the problem.
- **Linux: scores only update when I click "Update now"**: the game may be running as another user or inside
  a sandbox that hides its process.
- **Recording never starts after a game update**: the tracker follows the game through spice's `log.txt`. If
  the messages changed, the file to adjust is `src/scene.rs`.

## Credits

Made by [Flokis1flokis1](https://github.com/Flokis1flokis1) with
[Claude](https://claude.com/claude-code), which contributes to the code.

The `.ifs` and binary XML formats were understood with the help of
[ifstools](https://github.com/mon/ifstools) and [kbinxml](https://github.com/mon/kbinxml).

This is an unofficial project, not affiliated with Konami. SOUND VOLTEX, its images and music belong to Konami
Arcade Games. None of them are included in the repository or in the downloads.

## License

The code is under the [MIT license](LICENSE): you may use, change and share it, keeping the copyright notice.
The embedded fonts and the libraries keep their own licenses, listed under [Dependencies](#dependencies).
