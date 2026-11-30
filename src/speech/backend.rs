use reqwest::blocking::{Client, RequestBuilder, Response, multipart};
use reqwest::{Url, redirect};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::net::IpAddr;
use std::time::Duration;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechSettings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "invalid_base")]
    pub base_url: String,
    pub authenticated: bool,
    pub tts_model: String,
    pub stt_model: String,
    pub voice: String,
}

fn configured(value: &str, variable: &str) -> String {
    if value.trim().is_empty() {
        std::env::var(variable).unwrap_or_default().trim().into()
    } else {
        value.trim().into()
    }
}

impl SpeechSettings {
    pub fn base_url(&self) -> String {
        configured(&self.base_url, "VHF_SPEECH_BASE_URL")
    }
    pub fn tts_model(&self) -> String {
        configured(&self.tts_model, "VHF_TTS_MODEL")
    }
    pub fn stt_model(&self) -> String {
        configured(&self.stt_model, "VHF_STT_MODEL")
    }
}

pub trait SpeechBackend {
    fn synthesize(&self, text: &str) -> Result<Vec<u8>, String>;
    fn transcribe(&self, wav: Vec<u8>) -> Result<String, String>;
}

pub struct AudioApi {
    client: Client,
    base: Url,
    tts_model: String,
    stt_model: String,
    voice: String,
    token: Option<String>,
}

fn invalid_base(base: &str) -> bool {
    endpoint(base).is_err()
}

fn endpoint(base: &str) -> Result<Url, String> {
    let url = Url::parse(base).map_err(|_| "Enter the backend API base URL in Settings.")?;
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let local = host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    if !(url.scheme() == "https" || url.scheme() == "http" && local) {
        return Err("Use HTTPS or a loopback HTTP address for the audio backend.".into());
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Enter a base URL without credentials, query, or fragment.".into());
    }
    Ok(url)
}

impl AudioApi {
    pub fn new(settings: &SpeechSettings) -> Result<Self, String> {
        let base = endpoint(&settings.base_url())?;
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(180))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| "Could not initialize the audio API client.")?;
        Ok(Self {
            client,
            base,
            tts_model: settings.tts_model(),
            stt_model: settings.stt_model(),
            voice: configured(&settings.voice, "VHF_TTS_VOICE"),
            token: if settings.authenticated {
                Some(
                    std::env::var("VHF_SPEECH_API_KEY")
                        .ok()
                        .filter(|key| !key.is_empty())
                        .ok_or("Set VHF_SPEECH_API_KEY before starting the simulator.")?,
                )
            } else {
                None
            },
        })
    }

    fn post(&self, route: &str) -> RequestBuilder {
        let mut url = self.base.clone();
        url.set_path(&format!(
            "{}/audio/{route}",
            self.base.path().trim_end_matches('/')
        ));
        let request = self.client.post(url);
        if let Some(token) = &self.token {
            request.bearer_auth(token)
        } else {
            request
        }
    }
}

fn read_response(request: RequestBuilder, limit: u64) -> Result<Vec<u8>, String> {
    let response: Response = request.send().map_err(|e| {
        if e.is_timeout() {
            "The audio backend timed out."
        } else {
            "Could not reach the audio backend. Check the service and base URL."
        }
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "The audio backend returned HTTP {}. Check the model and access settings.",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the audio response.")?;
    if bytes.len() as u64 > limit {
        return Err("The audio response exceeded the size limit.".into());
    }
    Ok(bytes)
}

impl SpeechBackend for AudioApi {
    fn synthesize(&self, text: &str) -> Result<Vec<u8>, String> {
        let mut body =
            serde_json::json!({"input": text, "model": self.tts_model, "response_format": "wav"});
        if !self.voice.is_empty() {
            body["voice"] = self.voice.clone().into();
        }
        read_response(self.post("speech").json(&body), 32 * 1024 * 1024)
    }

    fn transcribe(&self, wav: Vec<u8>) -> Result<String, String> {
        #[derive(Deserialize)]
        struct Transcript {
            text: String,
        }
        let file = multipart::Part::bytes(wav)
            .file_name("reply.wav")
            .mime_str("audio/wav")
            .expect("valid WAV MIME type");
        let form = multipart::Form::new()
            .part("file", file)
            .text("model", self.stt_model.clone())
            .text("response_format", "json");
        let bytes = read_response(self.post("transcriptions").multipart(form), 256 * 1024)?;
        let reply: Transcript = serde_json::from_slice(&bytes)
            .map_err(|_| "The backend did not return a JSON text field.")?;
        Ok(reply.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn compatible_server_receives_only_the_requested_audio_fields() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let settings = SpeechSettings {
            base_url: format!("http://{}/v1/", listener.local_addr().unwrap()),
            tts_model: "speaker".into(),
            stt_model: "listener".into(),
            voice: "sample".into(),
            ..Default::default()
        };
        let server = std::thread::spawn(move || {
            for route in ["speech", "transcriptions"] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut request = BufReader::new(&socket);
                let mut start = String::new();
                request.read_line(&mut start).unwrap();
                assert_eq!(start, format!("POST /v1/audio/{route} HTTP/1.1\r\n"));
                let mut length = None;
                for header in (&mut request).lines() {
                    let header = header.unwrap().to_ascii_lowercase();
                    if header.is_empty() {
                        break;
                    }
                    assert!(!header.starts_with("authorization:"));
                    if let Some(value) = header.strip_prefix("content-length:") {
                        length = value.trim().parse().ok();
                    }
                }
                let mut body = vec![0; length.unwrap()];
                request.read_exact(&mut body).unwrap();
                let response: &[u8] = if route == "speech" {
                    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(
                        json,
                        serde_json::json!({"input":"Radio check","model":"speaker","voice":"sample","response_format":"wav"})
                    );
                    b"test audio"
                } else {
                    let form = String::from_utf8(body).unwrap();
                    assert!(form.contains("filename=\"reply.wav\"") && form.contains("test audio"));
                    assert!(form.contains("name=\"model\"\r\n\r\nlistener"));
                    br#"{"text":"Radio check"}"#
                };
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    response.len()
                )
                .unwrap();
                socket.write_all(response).unwrap();
            }
        });
        let api = AudioApi::new(&settings).unwrap();
        let audio = api.synthesize("Radio check").unwrap();
        assert_eq!(api.transcribe(audio).unwrap(), "Radio check");
        server.join().unwrap();
    }

    #[test]
    fn credentials_in_a_url_are_neither_used_nor_saved() {
        let settings = SpeechSettings {
            base_url: "https://example.invalid/v1?token=private-value".into(),
            ..Default::default()
        };
        assert!(AudioApi::new(&settings).is_err());
        assert!(
            !serde_json::to_string(&settings)
                .unwrap()
                .contains("private-value")
        );
        assert!(endpoint("http://example.invalid/v1").is_err());
        assert!(endpoint("http://[::1]/v1").is_ok());
    }

    #[test]
    #[ignore = "uses the speech server and model IDs explicitly configured in the environment"]
    fn configured_speech_server_round_trip() {
        let settings = SpeechSettings {
            authenticated: std::env::var_os("VHF_SPEECH_API_KEY").is_some(),
            ..Default::default()
        };
        let api = AudioApi::new(&settings).unwrap();
        let wav = api.synthesize("Harbour radio check.").unwrap();
        let audio = hound::WavReader::new(std::io::Cursor::new(&wav)).unwrap();
        assert!(audio.duration() > 0);
        let text = api.transcribe(wav).unwrap().to_lowercase();
        assert!(
            text.contains("radio"),
            "Transcription did not recognize the synthetic radio check."
        );
    }
}
