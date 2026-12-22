//! Non-blocking page-turn sound playback.
//!
//! A small embedded set of paper-foley WAVs is played on a dedicated audio
//! thread so page turns never wait on audio initialization. Each turn picks a
//! random variant (avoiding immediate repeats). If no output device is
//! available the requests are silently ignored.

use std::io::Cursor;
use std::sync::mpsc::{self, SyncSender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use rodio::{Decoder, OutputStream, Sink};

const PAGE_TURN_SOUNDS: [&[u8]; 5] = [
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/assets/sounds/page-turn-1.wav"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/assets/sounds/page-turn-2.wav"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/assets/sounds/page-turn-3.wav"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/assets/sounds/page-turn-4.wav"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/assets/sounds/page-turn-5.wav"
    )),
];

#[derive(Debug)]
enum SoundCommand {
    Play,
    SetVolume(f32),
}

#[derive(Debug)]
pub struct PageTurnSound {
    sender: Option<SyncSender<SoundCommand>>,
}

impl Default for PageTurnSound {
    fn default() -> Self {
        Self::new()
    }
}

impl PageTurnSound {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::sync_channel::<SoundCommand>(4);
        let spawned = thread::Builder::new()
            .name("pustaka-page-sound".to_string())
            .spawn(move || {
                let Ok((_stream, handle)) = OutputStream::try_default() else {
                    return;
                };
                let Ok(sink) = Sink::try_new(&handle) else {
                    return;
                };

                let mut rng = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
                    | 1;
                let mut last_pick: Option<usize> = None;

                while let Ok(mut command) = receiver.recv() {
                    // Coalesce redundant play triggers while draining queued
                    // commands, but always apply volume changes.
                    while let Ok(queued) = receiver.try_recv() {
                        if matches!(queued, SoundCommand::SetVolume(_)) {
                            command = queued;
                        }
                    }
                    if let SoundCommand::SetVolume(volume) = command {
                        sink.set_volume(volume.clamp(0.0, 1.0));
                        continue;
                    }

                    // xorshift64; seeded from the clock so each launch starts at a
                    // different point in the sequence.
                    rng ^= rng << 13;
                    rng ^= rng >> 7;
                    rng ^= rng << 17;
                    let count = PAGE_TURN_SOUNDS.len();
                    let pick = match last_pick {
                        Some(last) => {
                            let r = (rng % (count as u64 - 1)) as usize;
                            if r >= last {
                                r + 1
                            } else {
                                r
                            }
                        }
                        None => (rng % count as u64) as usize,
                    };
                    last_pick = Some(pick);

                    sink.stop();
                    if let Ok(source) = Decoder::new(Cursor::new(PAGE_TURN_SOUNDS[pick])) {
                        sink.append(source);
                    }
                }
            });

        Self {
            sender: spawned.ok().map(|_| sender),
        }
    }

    /// Request a page-turn sound. Never blocks; playback failures are ignored.
    pub fn play(&self) {
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(SoundCommand::Play);
        }
    }

    /// Set playback volume (0.0-1.0). Never blocks; failures are ignored.
    pub fn set_volume(&self, volume: f32) {
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(SoundCommand::SetVolume(volume.clamp(0.0, 1.0)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    #[test]
    fn embedded_sounds_are_valid_wave_audio() {
        assert_eq!(PAGE_TURN_SOUNDS.len(), 5);
        for (index, sound) in PAGE_TURN_SOUNDS.iter().enumerate() {
            assert!(
                sound.starts_with(b"RIFF"),
                "sound {index} should be a WAV file"
            );
            let decoder = Decoder::new(Cursor::new(*sound))
                .unwrap_or_else(|_| panic!("embedded WAV {index} should decode"));
            assert_eq!(decoder.channels(), 1);
            assert_eq!(decoder.sample_rate(), 44_100);
            let duration = decoder.total_duration().expect("known WAV duration");
            assert!(duration.as_millis() >= 300, "sound {index} is too short");
            assert!(duration.as_millis() <= 1_200, "sound {index} is too long");
        }
    }
}
