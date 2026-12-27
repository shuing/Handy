//! tinyasr engine adapter for the worker process.
//!
//! tinyasr (<https://github.com/dkaraush/tinyasr>) is a zero-dependency Rust
//! speech recognition engine with its own `.tzf` model format. A `.tzf` file
//! placed in Handy's models directory, next to `silero_vad.onnx`, is loaded
//! through this module instead of transcribe-cpp.
//!
//! V1 scope: whole-clip batch transcription (`Request::Run`) only. tinyasr
//! models are advertised with `supports_streaming = false` and
//! `supports_long_form = true`, so Handy runs them as one batch pass over the
//! recording (and the chunked live path, when it happens, also goes through
//! `Run`).

use std::path::{Path, PathBuf};

use log::{debug, info};
use transcribe_cpp::{Capabilities, RunOptions, TimestampKind, Transcript};

use super::protocol::LoadedInfo;

/// Whether a model path is a tinyasr `.tzf` model (instead of a transcribe-cpp
/// `.bin` / `.gguf`).
pub(super) fn is_tinyasr_model_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tzf"))
}

/// A loaded tinyasr model and the capabilities Handy needs to describe it.
pub(super) struct TinyModel {
    models: tinyasr::Models,
    /// The model's own language codes, e.g. `["zh-Hans", "zh-Hant"]`.
    langs: Vec<String>,
    info: LoadedInfo,
}

impl TinyModel {
    /// Loads `asr_path` (`.tzf`, uncompressed) and the Silero VAD ONNX file
    /// that sits next to it in the models directory.
    pub(super) fn load(asr_path: &Path) -> Result<Self, String> {
        let vad_path = find_vad_path(asr_path).ok_or_else(|| {
            format!(
                "tinyasr model '{}' needs silero_vad.onnx in the same models folder",
                asr_path.display()
            )
        })?;

        let mut models = tinyasr::Models::load_file(asr_path, &vad_path).map_err(|e| {
            format!(
                "Failed to load tinyasr model '{}' (with VAD '{}'): {e}",
                asr_path.display(),
                vad_path.display()
            )
        })?;

        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 4);
        models.set_threads(threads);

        let langs: Vec<String> = models.langs().into_iter().map(str::to_string).collect();
        if langs.is_empty() {
            return Err(format!(
                "tinyasr model '{}' does not name any language",
                asr_path.display()
            ));
        }

        let info = LoadedInfo {
            arch: "tinyasr".to_string(),
            variant: "int4".to_string(),
            backend: "cpu".to_string(),
            device: "CPU".to_string(),
            device_uuid: None,
            on_gpu: false,
            capabilities: Capabilities {
                native_sample_rate: tinyasr::SAMPLE_RATE as i32,
                languages: langs.clone(),
                translate_target_languages: Vec::new(),
                max_timestamp_kind: TimestampKind::Word,
                supports_language_detect: false,
                supports_translate: false,
                supports_streaming: false,
                supports_spec_decode: false,
                max_audio_ms: 0,
            },
            supports_initial_prompt: false,
            supports_long_form: true,
            supports_vocabulary: false,
        };

        info!(
            "Loaded tinyasr model '{}' (languages {:?}, {} threads, VAD '{}')",
            asr_path.display(),
            langs,
            threads,
            vad_path.display()
        );

        Ok(Self {
            models,
            langs,
            info,
        })
    }

    pub(super) fn loaded_info(&self) -> &LoadedInfo {
        &self.info
    }

    /// Transcribe one 16 kHz mono f32 clip. tinyasr decodes in exactly one
    /// language: the hint Handy passed (one of the model's codes), or the
    /// model's first language when Handy runs it on Auto.
    pub(super) fn transcribe(&self, pcm: &[f32], run: &RunOptions) -> Result<Transcript, String> {
        let lang = run
            .language
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .unwrap_or(self.langs[0].as_str());

        debug!(
            "tinyasr transcribe: {} samples, language '{}', beam {}",
            pcm.len(),
            lang,
            tinyasr::DEFAULT_BEAM
        );

        let mut transcription =
            tinyasr::Transcription::new(&self.models, lang, tinyasr::DEFAULT_BEAM)?;
        transcription.push(pcm);
        transcription.finish();

        let mut text = String::new();
        let mut first = true;
        for piece in transcription {
            for word in piece {
                if !first && !word.join {
                    text.push(' ');
                }
                text.push_str(&word.text);
                first = false;
            }
        }

        Ok(Transcript {
            raw_text: text.clone(),
            text,
            language: None,
            timestamp_kind: TimestampKind::Word,
            ..Default::default()
        })
    }
}

/// `silero_vad.onnx` next to the recognizer. Only the plain ONNX is accepted:
/// `Models::load_file` reads the VAD file as raw ONNX bytes (the `.gz` in
/// upstream releases is meant for the browser demo).
fn find_vad_path(asr_path: &Path) -> Option<PathBuf> {
    let dir = asr_path.parent()?;
    let plain = dir.join("silero_vad.onnx");
    plain.is_file().then_some(plain)
}
