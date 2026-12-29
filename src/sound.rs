//! Plays the sounds of themes, with the player of the sound server.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

use crate::parse;

/// Players of PipeWire and PulseAudio, with a short buffer: sounds must follow
/// the click. Both decode the compressed formats that themes use, unlike
/// `aplay`.
const PLAYERS: [[&str; 2]; 2] = [
    ["pw-play", "--latency=20ms"],
    ["paplay", "--latency-msec=20"],
];

/// A sound being played. It stops when dropped.
pub struct Playing {
    player: Child,
    copy: PathBuf,
}

impl Playing {
    /// Starts a sound of the theme found at `theme`.
    pub fn start(theme: &Path, file: &str) -> Result<Self, String> {
        let bytes = parse::file(theme, file).map_err(|error| format!("{file}: {error}"))?;
        // Sounds may be inside a pack: players need a real file.
        let directory =
            std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let copy = directory.join(format!("xfce-plus-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&copy);
        let player = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&copy)
            .and_then(|mut output| output.write_all(&repair(bytes)))
            .map_err(|error| format!("{}: {error}", copy.display()))
            .and_then(|()| spawn(&PLAYERS, &copy));
        match player {
            Ok(player) => Ok(Self { player, copy }),
            Err(error) => {
                let _ = std::fs::remove_file(&copy);
                Err(error)
            }
        }
    }

    /// Whether the sound is over, or why it could not be played.
    pub fn poll(&mut self) -> Result<bool, String> {
        match self.player.try_wait() {
            Ok(None) => Ok(false),
            Ok(Some(status)) if status.success() => Ok(true),
            Ok(Some(status)) => Err(status.to_string()),
            Err(error) => Err(error.to_string()),
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        let _ = self.player.kill();
        let _ = self.player.wait();
        let _ = std::fs::remove_file(&self.copy);
    }
}

/// Corrects the block length of IMA ADPCM sounds in stereo. Some themes give the
/// one of mono sounds, which Windows ignores but players refuse.
fn repair(mut bytes: Vec<u8>) -> Vec<u8> {
    const HEADER: usize = 12;
    const IMA_ADPCM: usize = 0x11;
    if !(bytes.starts_with(b"RIFF") && bytes.get(8..HEADER) == Some(b"WAVE")) {
        return bytes;
    }
    let mut at = HEADER;
    while let Some(&[a, b, c, d]) = bytes.get(at + 4..at + 8) {
        let size = u32::from_le_bytes([a, b, c, d]) as usize;
        let content = at + 8;
        if bytes[at..].starts_with(b"fmt ") {
            let Some(format) = bytes.get_mut(content..content + 20) else {
                break;
            };
            let field = |at: usize| usize::from(u16::from_le_bytes([format[at], format[at + 1]]));
            let (kind, channels, block, bits) = (field(0), field(2), field(12), field(14));
            if size >= 20 && kind == IMA_ADPCM && channels > 0 && bits == 4 {
                // Each channel starts with 4 bytes that hold one sample.
                let samples = block.saturating_sub(4 * channels) * 2 / channels + 1;
                if let Ok(samples) = u16::try_from(samples) {
                    format[18..20].copy_from_slice(&samples.to_le_bytes());
                }
            }
            break;
        }
        // Chunks are padded to an even size.
        at = content.saturating_add(size).saturating_add(size % 2);
        if at > bytes.len() {
            break;
        }
    }
    bytes
}

/// Converts a WAVE file to 16-bit samples: libcanberra does not read the
/// compressed formats of themes.
pub fn to_pcm(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let text = |error: Error| error.to_string();
    let source = Box::new(std::io::Cursor::new(repair(bytes)));
    let stream = MediaSourceStream::new(source, Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&Hint::new(), stream, Default::default(), Default::default())
        .map_err(text)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio track")?;
    let (id, parameters) = (track.id, track.codec_params.as_ref());
    let parameters = parameters
        .and_then(|parameters| parameters.audio())
        .ok_or("unknown format")?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(text)?;

    let (mut rate, mut channels) = (0, 0);
    let (mut samples, mut packet_samples) = (Vec::new(), Vec::new());
    // Files cut short are common: keep what comes before the error.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let Ok(audio) = decoder.decode(&packet) else {
            break;
        };
        rate = audio.spec().rate();
        channels = audio.spec().channels().count() as u32;
        audio.copy_bytes_to_vec_interleaved_as::<i16>(&mut packet_samples);
        samples.append(&mut packet_samples);
    }
    if samples.is_empty() {
        return Err("no sound".to_owned());
    }

    let size = samples.len() as u32;
    let frame = channels * 2;
    let mut file = b"RIFF".to_vec();
    file.extend((size + 36).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    file.extend((channels as u16).to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * frame).to_le_bytes());
    file.extend((frame as u16).to_le_bytes());
    file.extend(b"\x10\0data");
    file.extend(size.to_le_bytes());
    file.append(&mut samples);
    Ok(file)
}

/// Name of the player that is installed.
pub fn player() -> &'static str {
    let path = std::env::var_os("PATH").unwrap_or_default();
    PLAYERS
        .into_iter()
        .map(|[name, _]| name)
        .find(|name| std::env::split_paths(&path).any(|folder| folder.join(name).is_file()))
        .unwrap_or(PLAYERS[0][0])
}

/// Runs the first player that is installed.
fn spawn(players: &[[&str; 2]], file: &Path) -> Result<Child, String> {
    for [player, latency] in players {
        let child = Command::new(player)
            .arg(latency)
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn();
        match child {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            result => return result.map_err(|error| format!("{player}: {error}")),
        }
    }
    let names: Vec<&str> = players.iter().map(|[name, _]| *name).collect();
    Err(format!("{}: not installed", names.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_length_is_repaired() {
        let file = |samples: u16| {
            let mut file = b"RIFF\0\0\0\0WAVEfact\x04\0\0\0abcdfmt \x14\0\0\0".to_vec();
            // Stereo, 22050 Hz, blocks of 1024 bytes, 4 bits.
            for value in [0x11, 2, 22050, 0, 11062, 0, 1024, 4, 2, samples] {
                file.extend(value.to_le_bytes());
            }
            file
        };
        assert_eq!(repair(file(2041)), file(1017));
        assert_eq!(repair(file(1017)), file(1017));
        // Truncated or absurd files are left as they are.
        let broken = b"RIFF\0\0\0\0WAVEfact\xff\xff\xff\xffx".to_vec();
        assert_eq!(repair(broken.clone()), broken);
        let cut = file(2041)[..40].to_vec();
        assert_eq!(repair(cut.clone()), cut);
    }

    #[test]
    fn eight_bit_samples_are_widened() {
        let mut file = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        // Mono, 8000 Hz, 1 byte per frame, 8 bits.
        for value in [1_u16, 1, 8000, 0, 8000, 0, 1, 8] {
            file.extend(value.to_le_bytes());
        }
        file.extend(b"data\x04\0\0\0\x80\xff\x00\x80");
        let pcm = to_pcm(file).unwrap();
        assert_eq!(pcm.len(), 44 + 4 * 2);
        assert_eq!(pcm[44..], [0, 0, 0, 0x7f, 0, 0x80, 0, 0]);
        assert!(to_pcm(b"not a sound".to_vec()).is_err());
    }

    /// Writes the sounds of the installed themes in the folder
    /// `XFCE_PLUS_SOUNDS`: as played by this application, and converted.
    #[test]
    #[ignore = "needs installed themes"]
    fn export_sounds() {
        let Some(output) = std::env::var_os("XFCE_PLUS_SOUNDS").map(PathBuf::from) else {
            return;
        };
        let directory = crate::library::directory().unwrap();
        for (number, entry) in crate::library::scan(&directory).iter().enumerate() {
            let Ok(theme) = parse::load(&entry.path, &entry.name) else {
                continue;
            };
            for file in theme.sounds.iter().flatten() {
                let bytes = parse::file(&entry.path, file).unwrap();
                let pcm = to_pcm(bytes.clone()).expect(file);
                let name = format!("{number}-{}", parse::base_name(file));
                std::fs::write(output.join(&name), repair(bytes)).unwrap();
                std::fs::write(output.join(name + ".pcm"), pcm).unwrap();
            }
        }
    }

    #[test]
    fn missing_players_are_skipped() {
        let file = Path::new("/dev/null");
        assert!(spawn(&[["xfce-plus-no-such-player", ""]], file).is_err());
        let mut child = spawn(&[["xfce-plus-no-such-player", ""], ["true", ""]], file).unwrap();
        assert!(child.wait().unwrap().success());
    }
}
