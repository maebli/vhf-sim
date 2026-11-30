use crate::radio::Category;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::io::Cursor;

pub struct Audio {
    _stream: OutputStream,
    device: OutputStreamHandle,
    beep: Sink,
    alarm: Sink,
    noise: Sink,
}

fn sound(bytes: &'static [u8]) -> Decoder<Cursor<&'static [u8]>> {
    Decoder::new(Cursor::new(bytes)).expect("bundled radio sound")
}

impl Audio {
    pub fn open() -> Option<Self> {
        let (stream, device) = OutputStream::try_default().ok()?;
        let beep = Sink::try_new(&device).ok()?;
        let alarm = Sink::try_new(&device).ok()?;
        let noise = Sink::try_new(&device).ok()?;
        noise.pause();
        noise.append(sound(include_bytes!("../data/simrad-rd68/squelch.wav")).repeat_infinite());
        Some(Self {
            _stream: stream,
            device,
            beep,
            alarm,
            noise,
        })
    }

    pub fn levels(&self, volume: f32, static_on: bool) {
        self.beep.set_volume(volume);
        self.alarm.set_volume(volume);
        self.noise.set_volume(volume * 0.4);
        if static_on {
            self.noise.play();
        } else {
            self.noise.pause();
        }
    }

    pub fn key(&self) {
        if self.beep.empty() {
            self.beep
                .append(sound(include_bytes!("../data/simrad-rd68/beep1.wav")));
        }
    }

    pub fn alert(&mut self, category: Category) {
        self.silence();
        let bytes: &[u8] = match category {
            Category::Distress => include_bytes!("../data/simrad-rd68/recv-distress.wav"),
            Category::Urgency => include_bytes!("../data/simrad-rd68/recv-urgency.wav"),
            Category::Safety => include_bytes!("../data/simrad-rd68/recv-safety.wav"),
            _ => include_bytes!("../data/simrad-rd68/beep2.wav"),
        };
        self.alarm.append(sound(bytes).repeat_infinite());
    }

    pub fn silence(&mut self) {
        if let Ok(replacement) = Sink::try_new(&self.device) {
            self.alarm = replacement;
        }
    }
}
