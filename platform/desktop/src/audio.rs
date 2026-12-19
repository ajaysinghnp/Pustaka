//! Non-blocking page-turn sound playback.
//!
//! A tiny embedded WAV is played on a dedicated audio thread so page turns
//! never wait on audio initialization. If no output device is available the
//! requests are silently ignored.

use std::io::Cursor;
use std::sync::mpsc::{self, SyncSender};
use std::thread;

use rodio::{Decoder, OutputStream, Sink};

const PAGE_TURN_SOUND: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../shared/assets/sounds/page-turn.wav"
));

#[derive(Debug)]
pub struct PageTurnSound {
    sender: Option<SyncSender<()>>,
}

impl Default for PageTurnSound {
    fn default() -> Self {
        Self::new()
    }
}

impl PageTurnSound {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::sync_channel::<()>(2);
        let spawned = thread::Builder::new()
            .name("pustaka-page-sound".to_string())
            .spawn(move || {
                let Ok((_stream, handle)) = OutputStream::try_default() else {
                    return;
                };
                let Ok(sink) = Sink::try_new(&handle) else {
                    return;
                };

                while receiver.recv().is_ok() {
                    // Coalesce any redundant triggers while a sound is starting.
                    while receiver.try_recv().is_ok() {}
                    sink.stop();
                    if let Ok(source) = Decoder::new(Cursor::new(PAGE_TURN_SOUND)) {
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
            let _ = sender.try_send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    #[test]
    fn embedded_sound_is_valid_wave_audio() {
        assert!(PAGE_TURN_SOUND.starts_with(b"RIFF"));
        let decoder =
            Decoder::new(Cursor::new(PAGE_TURN_SOUND)).expect("embedded WAV should decode");
        assert_eq!(decoder.channels(), 1);
        assert_eq!(decoder.sample_rate(), 44_100);
        let duration = decoder.total_duration().expect("known WAV duration");
        assert!(duration.as_millis() >= 200);
        assert!(duration.as_millis() <= 600);
    }
}
