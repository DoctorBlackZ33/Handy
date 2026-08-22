//! One-shot smoke test: load whisper-large-v3-F16.gguf through transcribe-cpp
//! (the same API path the app's TranscriptionManager uses) and transcribe a
//! known 16 kHz mono WAV. Verifies model + engine end-to-end without the app,
//! a microphone, or any audio device.
//!
//! Run: cargo test --test whisper_smoke -- --nocapture
//! Optional override: WHISPER_SMOKE_MODEL=/path/to/model.gguf

use std::fs;

fn model_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("WHISPER_SMOKE_MODEL") {
        return std::path::PathBuf::from(p);
    }
    let base = std::path::PathBuf::from(
        "/home/black/.cache/huggingface/hub/models--handy-computer--whisper-large-v3-gguf/snapshots",
    );
    let mut candidates = Vec::new();
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            let f = entry.path().join("whisper-large-v3-F16.gguf");
            if f.exists() {
                candidates.push(f);
            }
        }
    }
    assert!(
        !candidates.is_empty(),
        "whisper-large-v3-F16.gguf not found under {:?} (set WHISPER_SMOKE_MODEL)",
        base
    );
    candidates.pop().unwrap()
}

fn wav_to_f32(path: &str) -> Vec<f32> {
    let mut reader = hound::WavReader::open(path).unwrap_or_else(|e| {
        panic!("cannot open {path}: {e} (build it with: ffmpeg -i src -ar 16000 -ac 1 -c:a pcm_s16le {path})")
    });
    let spec = reader.spec();
    assert_eq!(spec.sample_rate, 16000, "test wav must be 16 kHz");
    assert_eq!(spec.channels, 1, "test wav must be mono");
    reader
        .samples::<i16>()
        .map(|s| s.unwrap() as f32 / 32768.0)
        .collect::<Vec<f32>>()
}

#[test]
fn whisper_large_v3_transcribes_speech() {
    transcribe_cpp::init_logging();
    transcribe_cpp::init_backends_default().expect("backend init");

    let wav = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/phrase16k.wav");
    let audio = wav_to_f32(wav.to_str().unwrap());

    let path = model_path();
    println!("loading model: {}", path.display());
    let model = transcribe_cpp::Model::load_with(
        path.to_str().unwrap(),
        &transcribe_cpp::ModelOptions {
            backend: transcribe_cpp::Backend::Cpu,
            device: None,
        },
    )
    .expect("model load");
    println!("bound backend: {:?}", model.backend());
    let mut session = model.session().expect("session");

    let options = transcribe_cpp::RunOptions {
        task: transcribe_cpp::Task::Transcribe,
        language: Some("en".into()),
        ..Default::default()
    };
    let started = std::time::Instant::now();
    let t = session.run(&audio, &options).expect("transcribe");
    let secs = started.elapsed().as_secs_f32();

    println!("transcribed {} samples in {secs:.1}s -> {t:?}", audio.len());
    assert!(!t.text.trim().is_empty(), "expected non-empty transcription");

    // The clip says: "The quick brown fox jumps over the lazy dog. Hello
    // world, this is a test of the dictation system."
    let lower = t.text.to_lowercase();
    let mut hits = 0;
    for word in ["quick", "brown", "fox", "lazy", "dog", "hello", "world", "test", "dictation"] {
        if lower.contains(word) {
            hits += 1;
        }
    }
    assert!(
        hits >= 3,
        "expected at least 3 recognizable words from the known phrase, got {t:?}"
    );
}
