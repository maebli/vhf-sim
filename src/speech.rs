mod backend;
mod recording;

pub use backend::SpeechSettings;
use backend::{AudioApi, SpeechBackend};
use eframe::egui::{self, Ui};
use recording::{MAX_DURATION, Recording};
use rodio::{Decoder, OutputStream, Sink};
use std::io::Cursor;
use std::sync::mpsc::{self, Receiver, TryRecvError};

enum Output {
    Audio(Vec<u8>),
    Transcript(String),
}

enum Request {
    Speak(String),
    Transcribe(Vec<u8>),
}

impl Request {
    fn run(self, backend: &dyn SpeechBackend) -> Result<Output, String> {
        match self {
            Self::Speak(text) => backend.synthesize(&text).map(Output::Audio),
            Self::Transcribe(wav) => backend.transcribe(wav).map(Output::Transcript),
        }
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
}

impl SpeechSettings {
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
            Request::Speak(_) => "Generating speech…",
            Request::Transcribe(_) => "Transcribing…",
        }
        .into();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = AudioApi::new(&settings).and_then(|api| request.run(&api));
            let _ = tx.send(result);
        });
    }

    fn finish_recording(&mut self) {
        if let Some(recording) = self.recording.take() {
            match recording.finish() {
                Ok(wav) => {
                    self.clip = Some(wav);
                    self.status = "Recording ready to transcribe.".into();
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
        let Some(pending) = &self.pending else {
            return;
        };
        let result = match pending.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The speech worker stopped.".into()),
            Ok(result) => result,
        };
        self.pending = None;
        self.status = match result {
            Ok(Output::Transcript(text)) => {
                self.text = text;
                self.clip = None;
                if self.text.trim().is_empty() {
                    "No speech detected.".into()
                } else {
                    "Transcription ready.".into()
                }
            }
            Ok(Output::Audio(bytes)) => match play_wav(bytes) {
                Ok(playback) => {
                    self.playback = Some(playback);
                    "Playing speech…".into()
                }
                Err(error) => error.into(),
            },
            Err(error) => error,
        };
    }

    pub fn practice_ui(&mut self, ui: &mut Ui, settings: &SpeechSettings, prompt: Option<&str>) {
        if !settings.enabled {
            return;
        }
        ui.collapsing("Speech practice", |ui| {
            if settings.base_url().is_empty()
                || (settings.tts_model().is_empty() && settings.stt_model().is_empty())
            {
                ui.label("Set an audio API base URL and a speech model in File → Settings.");
                return;
            }
            ui.add(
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
                    if ui.button("Stop recording").clicked() {
                        self.finish_recording();
                    }
                    if ui.button("Discard").clicked() {
                        self.recording = None;
                        self.clip = None;
                        self.status.clear();
                    }
                } else if let Some(clip) = &self.clip {
                    if ui.button("Transcribe recording").clicked() {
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
                    if !settings.tts_model().is_empty() {
                        if let Some(prompt) = prompt
                            && ui.button("Read step aloud").clicked()
                        {
                            self.request(settings, Request::Speak(prompt.into()));
                        }
                        if ui
                            .add_enabled(
                                !self.text.trim().is_empty(),
                                egui::Button::new("Speak message"),
                            )
                            .clicked()
                        {
                            self.request(settings, Request::Speak(self.text.clone()));
                        }
                    }
                    if !settings.stt_model().is_empty()
                        && ui.button("Record reply (up to 30 s)").clicked()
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
        });
    }
}

fn play_wav(bytes: Vec<u8>) -> Result<(OutputStream, Sink), &'static str> {
    let source = Decoder::new_wav(Cursor::new(bytes))
        .map_err(|_| "The backend returned invalid WAV audio.")?;
    let (stream, handle) =
        OutputStream::try_default().map_err(|_| "No audio output device is available.")?;
    let sink = Sink::try_new(&handle).map_err(|_| "Could not open the audio output.")?;
    sink.append(source);
    Ok((stream, sink))
}
