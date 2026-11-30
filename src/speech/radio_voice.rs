use rodio::{Decoder, Source, buffer::SamplesBuffer, source::UniformSourceIterator};
use std::{f32::consts::TAU, io::Cursor};

pub type Voice = Box<dyn Source<Item = f32> + Send>;

pub fn decode(wav: Vec<u8>, radio: bool) -> Result<Voice, String> {
    let source = Decoder::new_wav(Cursor::new(wav))
        .map_err(|_| "The backend returned invalid WAV audio.")?;
    if !(8000..=192000).contains(&source.sample_rate()) || !(1..=32).contains(&source.channels()) {
        return Err("The backend returned unsupported WAV parameters.".into());
    }
    if !radio {
        return Ok(Box::new(source.convert_samples::<f32>()));
    }
    let samples = UniformSourceIterator::<_, f32>::new(source, 1, RATE);
    Ok(Box::new(SamplesBuffer::new(1, RATE, filter(samples))))
}

const RATE: u32 = 16_000;

fn filter(samples: impl Iterator<Item = f32>) -> Vec<f32> {
    let high_pass = 1.0 - (-TAU * 340.0 / RATE as f32).exp();
    let low_pass = 1.0 - (-TAU * 2700.0 / RATE as f32).exp();
    let mut bass = 0.0;
    let mut treble = 0.0;
    let mut output = 0.0;
    let mut seed = 0x72a319u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 8388608.0 - 1.0
    };
    let mut voice = Vec::new();
    for sample in samples {
        bass += high_pass * (sample - bass);
        let limited = (2.9 * (sample - bass)).tanh();
        treble += low_pass * (limited - treble);
        output += low_pass * (treble - output);
        voice.push(0.82 * output + 0.008 * noise());
    }
    let tail = RATE as usize * 80 / 1000;
    for i in 0..tail {
        let fade = 1.0 - i as f32 / tail as f32;
        output += low_pass * (0.13 * noise() - output);
        voice.push(fade * fade * output);
    }
    voice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receiver_favors_speech_frequencies_and_releases_squelch() {
        let tone =
            |hz: f32| filter((0..RATE).map(|i| 0.1 * (TAU * hz * i as f32 / RATE as f32).sin()));
        let energy =
            |signal: &[f32]| signal.iter().map(|s| s * s).sum::<f32>() / signal.len() as f32;
        let voice = tone(1000.0);
        let body = RATE as usize;
        assert!(energy(&tone(80.0)[..body]) < 0.25 * energy(&voice[..body]));
        assert!(energy(&tone(7000.0)[..body]) < 0.25 * energy(&voice[..body]));
        assert_eq!(voice.len(), body + body * 80 / 1000);
        assert!(energy(&voice[body..body + 120]) > energy(&voice[voice.len() - 120..]) * 10.0);
        assert!(voice.iter().all(|s| s.abs() <= 1.0));
    }
}
