use std::fs::{File, OpenOptions};
use std::io;

pub type Pipe = File;

pub fn connect() -> io::Result<Pipe> {
    let mut last = io::ErrorKind::NotFound.into();
    // Tests talk to a pretend Discord.
    let name = std::env::var("NABLA_DISCORD_PIPE").ok().filter(|_| cfg!(feature = "shots"));
    let name = name.as_deref().unwrap_or("discord-ipc");
    for n in 0..10 {
        match OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\{name}-{n}")) {
            Ok(f) => return Ok(f),
            Err(e) => last = e,
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, last))
}
