//! Minimal client of the PulseAudio protocol, also spoken by PipeWire.
//!
//! The sound server remembers the sounds of events by name. Without tools to
//! make it forget those of the previous theme, this asks for it directly.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const REPLY: u32 = 2;
const AUTH: u32 = 8;
const SET_CLIENT_NAME: u32 = 9;
const REMOVE_SAMPLE: u32 = 19;
/// Last version of the protocol where clients only have a name.
const VERSION: u32 = 12;
const COOKIE_SIZE: usize = 256;
const MAX_ANSWER: usize = 1 << 16;

/// Makes the server forget sounds. Those it does not know are ignored.
pub fn forget_samples<'a>(names: impl Iterator<Item = &'a str>) -> io::Result<()> {
    let mut stream = UnixStream::connect(socket()?)?;
    let timeout = Some(Duration::from_secs(2));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;

    let mut identity = number(VERSION);
    identity.push(b'x');
    identity.extend((COOKIE_SIZE as u32).to_be_bytes());
    identity.extend(cookie());
    for (command, arguments) in [(AUTH, identity), (SET_CLIENT_NAME, string("xfce-plus"))] {
        if !request(&mut stream, command, &arguments)? {
            return Err(io::Error::other("refused by the sound server"));
        }
    }
    for name in names {
        request(&mut stream, REMOVE_SAMPLE, &string(name))?;
    }
    Ok(())
}

fn socket() -> io::Result<PathBuf> {
    let folder = |name| std::env::var_os(name).map(PathBuf::from);
    folder("PULSE_RUNTIME_PATH")
        .or_else(|| Some(folder("XDG_RUNTIME_DIR")?.join("pulse")))
        .map(|folder| folder.join("native"))
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Proves the identity of the user to PulseAudio. PipeWire does not need it.
fn cookie() -> Vec<u8> {
    let read = |path: &Path| std::fs::read(path).ok();
    let mut cookie = super::user_directory("XDG_CONFIG_HOME", ".config")
        .ok()
        .and_then(|config| read(&config.join("pulse/cookie")))
        .unwrap_or_default();
    cookie.resize(COOKIE_SIZE, 0);
    cookie
}

fn number(value: u32) -> Vec<u8> {
    let mut bytes = vec![b'L'];
    bytes.extend(value.to_be_bytes());
    bytes
}

fn string(text: &str) -> Vec<u8> {
    [b"t", text.as_bytes(), b"\0"].concat()
}

/// Sends a command and waits for its answer. Returns whether it succeeded.
fn request(stream: &mut (impl Read + Write), command: u32, arguments: &[u8]) -> io::Result<bool> {
    // Requests are sent one at a time: their tag is not needed.
    let content = [&number(command), &number(0), arguments].concat();
    // Size, then channel (-1 for commands), offset and flags.
    let mut packet = (content.len() as u32).to_be_bytes().to_vec();
    packet.extend(u32::MAX.to_be_bytes());
    packet.extend([0; 12]);
    packet.extend(content);
    stream.write_all(&packet)?;

    let mut header = [0; 20];
    stream.read_exact(&mut header)?;
    let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    if !(5..=MAX_ANSWER).contains(&size) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut answer = vec![0; size];
    stream.read_exact(&mut answer)?;
    Ok(answer.starts_with(&number(REPLY)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_follow_the_protocol() {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        let mut answer = 10_u32.to_be_bytes().to_vec();
        answer.extend([0; 16]);
        answer.extend([number(REPLY), number(0)].concat());
        server.write_all(&answer).unwrap();
        assert!(request(&mut client, REMOVE_SAMPLE, &string("bell")).unwrap());
        let mut sent = [0; 36];
        server.read_exact(&mut sent).unwrap();
        assert_eq!(sent[..8], [0, 0, 0, 16, 255, 255, 255, 255]);
        assert_eq!(sent[20..], *b"L\0\0\0\x13L\0\0\0\0tbell\0");
    }
}
