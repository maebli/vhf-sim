use rodio::cpal::{
    self, FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_DURATION: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Samples {
    mono: Vec<i16>,
    failed: bool,
}

pub struct Recording {
    stream: cpal::Stream,
    samples: Arc<Mutex<Samples>>,
    sample_rate: u32,
    pub started: Instant,
}

impl Recording {
    pub fn start() -> Result<Self, String> {
        let input = cpal::default_host()
            .default_input_device()
            .ok_or("No microphone is available.")?;
        let config = input
            .default_input_config()
            .map_err(|_| "Could not open the default microphone.")?;
        let samples = Arc::new(Mutex::new(Samples::default()));
        let rate = config.sample_rate().0;
        if !(8000..=192000).contains(&rate) || config.channels() == 0 {
            return Err("Unsupported microphone sample rate or channel count.".into());
        }
        let stream_config = config.config();
        let stream = match config.sample_format() {
            SampleFormat::F32 => capture::<f32>(&input, &stream_config, &samples),
            SampleFormat::I16 => capture::<i16>(&input, &stream_config, &samples),
            SampleFormat::U16 => capture::<u16>(&input, &stream_config, &samples),
            SampleFormat::I32 => capture::<i32>(&input, &stream_config, &samples),
            _ => return Err("Unsupported microphone sample format.".into()),
        }
        .map_err(|_| "Could not start recording. Check microphone access.")?;
        stream
            .play()
            .map_err(|_| "Could not start the microphone.")?;
        Ok(Self {
            stream,
            samples,
            sample_rate: rate,
            started: Instant::now(),
        })
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        drop(self.stream);
        let mut samples = self.samples.lock().map_err(|_| "Recording interrupted.")?;
        if samples.failed || samples.mono.is_empty() {
            return Err("No usable microphone recording.".into());
        }
        let mut wav = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: self.sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer =
            hound::WavWriter::new(&mut wav, spec).map_err(|_| "Could not create WAV audio.")?;
        for sample in samples.mono.drain(..) {
            writer
                .write_sample(sample)
                .map_err(|_| "Could not write WAV audio.")?;
        }
        writer
            .finalize()
            .map_err(|_| "Could not finish WAV audio.")?;
        Ok(wav.into_inner())
    }
}

fn capture<T: SizedSample + Sample>(
    input: &cpal::Device,
    config: &cpal::StreamConfig,
    samples: &Arc<Mutex<Samples>>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    f32: FromSample<T>,
{
    let output = Arc::clone(samples);
    let on_error = Arc::clone(samples);
    let channels = usize::from(config.channels);
    let limit = config.sample_rate.0 as usize * MAX_DURATION.as_secs() as usize;
    input.build_input_stream(
        config,
        move |data: &[T], _| {
            if let Ok(mut output) = output.lock() {
                let remaining = limit.saturating_sub(output.mono.len());
                output
                    .mono
                    .extend(data.chunks_exact(channels).take(remaining).map(|frame| {
                        let average = frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>()
                            / channels as f32;
                        (average.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
                    }));
            }
        },
        move |_| {
            if let Ok(mut output) = on_error.lock() {
                output.failed = true;
            }
        },
        None,
    )
}
