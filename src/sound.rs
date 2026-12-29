//! Plays the sounds of themes, with the player of the sound server.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use rustix::process::Signal;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

/// Players of PipeWire and PulseAudio, with a short buffer: sounds must follow
/// the click. Both decode the compressed formats that themes use, unlike
/// `aplay`.
const PLAYERS: [[&str; 2]; 2] = [
    ["pw-play", "--latency=20ms"],
    ["paplay", "--latency-msec=20"],
];

/// A sound being played. It stops when dropped, or with this program.
pub struct Playing(Child);

impl Playing {
    /// Starts a WAVE file.
    pub fn start(bytes: Vec<u8>) -> Result<Self, String> {
        // Players need a real file, which does not have to keep its name.
        let directory = runtime_directory();
        let path = directory.join(format!("xfce-plus-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| {
                let written = file.write_all(&repair(bytes));
                std::fs::remove_file(&path).and(written).map(|()| file)
            })
            .map_err(|error| format!("{}: {error}", path.display()))?;
        spawn(&PLAYERS, &file).map(Self)
    }

    /// Whether the sound is over, or why it could not be played.
    pub fn poll(&mut self) -> Result<bool, String> {
        match self.0.try_wait() {
            Ok(None) => Ok(false),
            Ok(Some(status)) if status.success() => Ok(true),
            Ok(Some(status)) => Err(status.to_string()),
            Err(error) => Err(error.to_string()),
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Where the sound server is, even if a screen locker does not tell it.
pub fn runtime_directory() -> PathBuf {
    let usual = || {
        let user = std::fs::metadata("/proc/self").ok()?.uid();
        Some(PathBuf::from(format!("/run/user/{user}"))).filter(|folder| folder.is_dir())
    };
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .or_else(usual)
        .unwrap_or_else(std::env::temp_dir)
}

/// Corrects the block length of IMA ADPCM sounds in stereo. Some themes give the
/// one of mono sounds, which Windows ignores but players refuse.
pub fn repair(mut bytes: Vec<u8>) -> Vec<u8> {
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
fn spawn(players: &[[&str; 2]], file: &File) -> Result<Child, String> {
    for [player, latency] in players {
        let mut command = Command::new(player);
        command
            .arg(latency)
            .arg("/dev/stdin")
            .env("XDG_RUNTIME_DIR", runtime_directory())
            .stdin(file.try_clone().map_err(|error| error.to_string())?)
            .stdout(Stdio::null());
        // SAFETY: this only makes a system call.
        unsafe {
            command.pre_exec(|| {
                rustix::process::set_parent_process_death_signal(Some(Signal::TERM))?;
                Ok(())
            });
        }
        match command.spawn() {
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

    #[test]
    fn missing_players_are_skipped() {
        let file = &File::open("/dev/null").unwrap();
        assert!(spawn(&[["xfce-plus-no-such-player", ""]], file).is_err());
        let mut child = spawn(&[["xfce-plus-no-such-player", ""], ["true", ""]], file).unwrap();
        assert!(child.wait().unwrap().success());
    }
}
