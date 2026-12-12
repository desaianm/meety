//! Exercise the actual subprocess interface without starting AppKit or the mic.
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(bytes: &[u8], home: Option<&std::path::Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_meety-dictate"));
    if let Some(home) = home {
        command.env("HOME", home);
    }
    let mut child = command
        .arg("--nano-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn rejects_malformed_clips_before_model_loading() {
    for bytes in [&[][..], &[1, 2, 3], &vec![0; 120 * 16000 * 4 + 1]] {
        let result = run(bytes, None);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains("Invalid clip"));
    }
}

#[test]
fn refuses_corrupt_weights() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp
        .path()
        .join("Library/Application Support/Meetlocal/models/cohere-transcribe-2.0-nano");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cohere-transcribe-2.0-nano-Q8_0.gguf"), b"broken").unwrap();
    let result = run(&[0; 16000], Some(temp.path()));
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("failed verification"));
}

#[test]
#[ignore = "requires installed Nano and MEETY_JFK_WAV pointing to transcribe.cpp samples/jfk.wav"]
fn local_nano_recognizes_speech() {
    let reader = hound::WavReader::open(std::env::var_os("MEETY_JFK_WAV").unwrap()).unwrap();
    assert_eq!(reader.spec().sample_rate, 16000);
    let bytes = reader
        .into_samples::<i16>()
        .flat_map(|x| (x.unwrap() as f32 / 32768.).to_le_bytes())
        .collect::<Vec<_>>();
    let result = run(&bytes, None);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8(result.stdout)
        .unwrap()
        .contains("what your country can do for you"));
}
