use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

pub type Pipe = UnixStream;

/// Discord's socket is in the session's folder; the Flatpak and Snap versions put it one level down.
pub fn connect() -> io::Result<Pipe> {
    let vars = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"];
    let roots = vars.iter().filter_map(std::env::var_os).map(PathBuf::from).chain([PathBuf::from("/tmp")]);
    for root in roots {
        for sub in ["", "app/com.discordapp.Discord", "snap.discord"] {
            for n in 0..10 {
                if let Ok(s) = UnixStream::connect(root.join(sub).join(format!("discord-ipc-{n}"))) {
                    s.set_read_timeout(Some(Duration::from_secs(10)))?;
                    s.set_write_timeout(Some(Duration::from_secs(10)))?;
                    return Ok(s);
                }
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}
