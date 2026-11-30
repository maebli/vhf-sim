mod backend;
mod radio_voice;
mod recording;

pub use backend::SpeechSettings;
use backend::{AudioApi, Exchange, RadioContext, SpeechBackend};
use eframe::egui::{self, Ui};
use recording::{MAX_DURATION, Recording};
use rodio::{OutputStream, Sink};
use std::sync::mpsc::{self, Receiver, TryRecvError};

enum Output {
    Audio(radio_voice::Voice),
    Transcript(String),
    Heard(String),
    Answer(Exchange),
}

enum Transmission {
    Text(String),
    Recording(Vec<u8>),
}

enum Request {
    Speak {
        text: String,
        radio: bool,
    },
    Transcribe(Vec<u8>),
    Call {
        input: Transmission,
        context: RadioContext,
        voiced: bool,
    },
}

type Updates = mpsc::Sender<Result<Output, String>>;

impl Request {
    fn run(self, backend: &dyn SpeechBackend, updates: &Updates) -> Result<(), String> {
        let (text, radio) = match self {
            Self::Speak { text, radio } => (text, radio),
            Self::Transcribe(wav) => {
                let text = backend.transcribe(wav)?;
                let _ = updates.send(Ok(Output::Transcript(text)));
                return Ok(());
            }
            Self::Call {
                input,
                context,
                voiced,
            } => {
                let call = match input {
                    Transmission::Text(text) => text,
                    Transmission::Recording(wav) => backend.transcribe(wav)?,
                };
                let call: String = call.trim().chars().take(4000).collect();
                if call.is_empty() {
                    return Err("No speech detected. Try your call again.".into());
                }
                if updates.send(Ok(Output::Heard(call.clone()))).is_err() {
                    return Ok(());
                }
                let reply = backend.reply(&call, &context)?;
                let exchange = Exchange {
                    channel: context.channel,
                    call,
                    reply: reply.clone(),
                };
                if updates.send(Ok(Output::Answer(exchange))).is_err() || !voiced {
                    return Ok(());
                }
                (reply, true)
            }
        };
        let audio = radio_voice::decode(backend.synthesize(&text)?, radio)?;
        let _ = updates.send(Ok(Output::Audio(audio)));
        Ok(())
    }
}

#[derive(Default)]
pub struct Speech {
    recording: Option<Recording>,
    clip: Option<Vec<u8>>,
    pending: Option<Receiver<Result<Output, String>>>,
    playback: Option<(OutputStream, Sink)>,
    text: String,
    status: String,
    history: Vec<Exchange>,
}

impl SpeechSettings {
    pub fn can_call_station(&self) -> bool {
        self.enabled && !self.base_url().is_empty() && !self.chat_model().is_empty()
    }

    pub fn settings_ui(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.enabled, "Enable speech practice");
        if !self.enabled {
            return;
        }
        ui.label("Use oMLX or another server with compatible audio endpoints. Blank fields use the named environment variables.");
        egui::Grid::new("speech-settings")
            .num_columns(2)
            .show(ui, |ui| {
                for (label, value, variable) in [
                    (
                        "API base URL (including /v1)",
                        &mut self.base_url,
                        "VHF_SPEECH_BASE_URL",
                    ),
                    ("Text-to-speech model", &mut self.tts_model, "VHF_TTS_MODEL"),
                    ("Speech-to-text model", &mut self.stt_model, "VHF_STT_MODEL"),
                    (
                        "Station reply model",
                        &mut self.chat_model,
                        "VHF_CHAT_MODEL",
                    ),
                    ("Voice (optional)", &mut self.voice, "VHF_TTS_VOICE"),
                ] {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(value).hint_text(variable));
                    ui.end_row();
                }
            });
        ui.checkbox(
            &mut self.authenticated,
            "Use bearer token from VHF_SPEECH_API_KEY",
        );
    }
}

impl Speech {
    fn request(&mut self, settings: &SpeechSettings, request: Request) {
        let settings = settings.clone();
        let (tx, rx) = mpsc::channel();
        self.playback = None;
        self.status = match &request {
            Request::Speak { .. } => "Generating speech…",
            Request::Transcribe(_) => "Transcribing…",
            Request::Call {
                input: Transmission::Recording(_),
                ..
            } => "Receiving your call…",
            Request::Call { .. } => "Station is replying…",
        }
        .into();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            if let Err(error) = AudioApi::new(&settings).and_then(|api| request.run(&api, &tx)) {
                let _ = tx.send(Err(error));
            }
        });
    }

    fn finish_recording(&mut self) {
        if let Some(recording) = self.recording.take() {
            match recording.finish() {
                Ok(wav) => {
                    self.clip = Some(wav);
                    self.status = "Recording ready to send or transcribe.".into();
                }
                Err(message) => self.status = message,
            }
        }
    }

    pub fn update(&mut self) {
        if self
            .recording
            .as_ref()
            .is_some_and(|r| r.started.elapsed() >= MAX_DURATION)
        {
            self.finish_recording();
        }
        if self.playback.as_ref().is_some_and(|(_, sink)| sink.empty()) {
            self.playback = None;
            self.status.clear();
        }
        while let Some(pending) = &self.pending {
            match pending.try_recv() {
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.pending = None,
                Ok(Err(error)) => self.status = error,
                Ok(Ok(Output::Transcript(text))) => {
                    self.text = text;
                    self.clip = None;
                    self.status = if self.text.trim().is_empty() {
                        "No speech detected."
                    } else {
                        "Transcription ready."
                    }
                    .into();
                }
                Ok(Ok(Output::Heard(call))) => {
                    self.text = call;
                    self.clip = None;
                    self.status = "Station is replying…".into();
                }
                Ok(Ok(Output::Answer(exchange))) => {
                    if self.history.len() == 6 {
                        self.history.remove(0);
                    }
                    self.history.push(exchange);
                    self.text.clear();
                    self.status.clear();
                }
                Ok(Ok(Output::Audio(source))) => match play(source) {
                    Ok(playback) => {
                        self.playback = Some(playback);
                        self.status = "Playing speech…".into();
                    }
                    Err(error) => self.status = error.into(),
                },
            }
        }
    }

    fn call_station(
        &mut self,
        settings: &SpeechSettings,
        input: Transmission,
        channel: u16,
        exercise: Option<&str>,
    ) {
        let context = RadioContext {
            channel,
            exercise: exercise.map(str::to_owned),
            history: self.history.clone(),
        };
        self.request(
            settings,
            Request::Call {
                input,
                context,
                voiced: !settings.tts_model().is_empty(),
            },
        );
    }

    fn send_clip(&mut self, settings: &SpeechSettings, channel: u16, exercise: Option<&str>) {
        if let Some(wav) = self.clip.clone() {
            self.call_station(settings, Transmission::Recording(wav), channel, exercise);
        }
    }

    pub fn finished_call_on(&self, channel: u16) -> bool {
        self.pending.is_none()
            && self.playback.is_none()
            && self
                .history
                .last()
                .is_some_and(|exchange| exchange.channel == channel)
    }

    pub fn speaking_guide_ui(&mut self, ui: &mut Ui, notice: &mut String) {
        if self.playback.is_some() {
            if ui.button("Stop audio").clicked() {
                self.playback = None;
                self.status.clear();
            }
        } else if ui
            .add_enabled(
                self.recording.is_none() && self.pending.is_none(),
                egui::Button::new("Play speaking guide"),
            )
            .clicked()
        {
            let wav = include_bytes!("../data/harbour-speaking-guide.wav");
            match radio_voice::decode(wav.to_vec(), false)
                .and_then(|source| play(source).map_err(str::to_owned))
            {
                Ok(playback) => self.playback = Some(playback),
                Err(error) => *notice = error,
            }
        }
    }

    pub fn read_step_ui(&mut self, ui: &mut Ui, settings: &SpeechSettings, prompt: &str) {
        if settings.enabled
            && !settings.base_url().is_empty()
            && !settings.tts_model().is_empty()
            && ui
                .add_enabled(
                    self.pending.is_none() && self.playback.is_none(),
                    egui::Button::new("Read step aloud"),
                )
                .clicked()
        {
            self.request(
                settings,
                Request::Speak {
                    text: prompt.into(),
                    radio: false,
                },
            );
        }
    }

    pub fn practice_ui(
        &mut self,
        ui: &mut Ui,
        settings: &SpeechSettings,
        channel: u16,
        exercise: Option<&str>,
        prompt: Option<&str>,
    ) {
        if !settings.enabled {
            return;
        }
        let conversational = !settings.chat_model().is_empty();
        if settings.base_url().is_empty()
            || (!conversational
                && settings.tts_model().is_empty()
                && settings.stt_model().is_empty())
        {
            ui.label("Set an audio API base URL and a speech model in File → Settings.");
            return;
        }
        if let Some(exchange) = self.history.last() {
            ui.label(format!("You · {}", exchange.call));
            ui.strong(format!(
                "Station · CH {} · {}",
                exchange.channel, exchange.reply
            ));
        } else if !conversational {
            ui.small("Set a station reply model in File → Settings for two-way radio practice.");
        }
        ui.add_enabled(
            self.pending.is_none(),
            egui::TextEdit::multiline(&mut self.text)
                .hint_text("Practice message or transcript")
                .desired_rows(2)
                .char_limit(4000),
        );
        ui.horizontal_wrapped(|ui| {
            if self.pending.is_some() {
                ui.spinner();
            } else if let Some(recording) = &self.recording {
                ui.label(format!(
                    "Recording · {} s",
                    recording.started.elapsed().as_secs()
                ));
                if conversational && ui.button("Send call").clicked() {
                    self.finish_recording();
                    self.send_clip(settings, channel, exercise);
                }
                if ui.button("Stop and review").clicked() {
                    self.finish_recording();
                }
                if ui.button("Discard").clicked() {
                    self.recording = None;
                    self.clip = None;
                    self.status.clear();
                }
            } else if self.clip.is_some() {
                if conversational && ui.button("Send call").clicked() {
                    self.send_clip(settings, channel, exercise);
                }
                if ui.button("Transcribe recording").clicked() {
                    let clip = self.clip.as_ref().unwrap();
                    self.request(settings, Request::Transcribe(clip.clone()));
                }
                if ui.button("Discard recording").clicked() {
                    self.clip = None;
                    self.status.clear();
                }
            } else if self.playback.is_some() {
                if ui.button("Stop playback").clicked() {
                    self.playback = None;
                    self.status.clear();
                }
            } else {
                if conversational
                    && ui
                        .add_enabled(
                            !self.text.trim().is_empty(),
                            egui::Button::new("Call station"),
                        )
                        .clicked()
                {
                    self.call_station(
                        settings,
                        Transmission::Text(self.text.clone()),
                        channel,
                        exercise,
                    );
                }
                if !settings.tts_model().is_empty() {
                    if let Some(prompt) = prompt {
                        self.read_step_ui(ui, settings, prompt);
                    }
                    if ui
                        .add_enabled(
                            !self.text.trim().is_empty(),
                            egui::Button::new("Speak message"),
                        )
                        .clicked()
                    {
                        self.request(
                            settings,
                            Request::Speak {
                                text: self.text.clone(),
                                radio: true,
                            },
                        );
                    }
                }
                if !settings.stt_model().is_empty()
                    && ui.button("Record call (up to 30 s)").clicked()
                {
                    self.status.clear();
                    match Recording::start() {
                        Ok(recording) => self.recording = Some(recording),
                        Err(message) => self.status = message,
                    }
                }
            }
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
    }
}

fn play(source: radio_voice::Voice) -> Result<(OutputStream, Sink), &'static str> {
    let (stream, handle) =
        OutputStream::try_default().map_err(|_| "No audio output device is available.")?;
    let sink = Sink::try_new(&handle).map_err(|_| "Could not open the audio output.")?;
    sink.append(source);
    Ok((stream, sink))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires configured local transcription, conversation, and speech models"]
    fn configured_station_answers_a_spoken_call_and_remembers_the_vessel() {
        let settings = SpeechSettings {
            authenticated: std::env::var_os("VHF_SPEECH_API_KEY").is_some(),
            ..Default::default()
        };
        let api = AudioApi::new(&settings).unwrap();
        let wav = api
            .synthesize("Harbour Radio, this is Silver Moon. Radio check, over.")
            .unwrap();
        let mut context = RadioContext {
            channel: 16,
            exercise: None,
            history: Vec::new(),
        };
        let (tx, rx) = mpsc::channel();
        Request::Call {
            input: Transmission::Recording(wav),
            context: context.clone(),
            voiced: true,
        }
        .run(&api, &tx)
        .unwrap();
        match rx.try_recv().unwrap().unwrap() {
            Output::Heard(call) => assert!(call.to_lowercase().contains("moon")),
            _ => panic!("expected a transcription"),
        }
        match rx.try_recv().unwrap().unwrap() {
            Output::Answer(exchange) => {
                assert!(!exchange.reply.is_empty());
                context.history.push(exchange);
            }
            _ => panic!("expected a reply"),
        }
        match rx.try_recv().unwrap().unwrap() {
            Output::Audio(voice) => {
                assert_eq!(voice.sample_rate(), 16_000);
                assert!(voice.count() > 16_000);
            }
            _ => panic!("expected radio audio"),
        }
        let readback = api
            .reply("Please read back my vessel name. Over.", &context)
            .unwrap();
        assert!(
            readback.to_lowercase().contains("moon"),
            "Station did not recall the vessel."
        );
    }
}
