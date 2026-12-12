//! Standalone accessory app. Only the short-lived child loads Metal and Nano.
#[path = "../nano.rs"]
mod nano;
#[path = "../resample.rs"]
mod resample;

use anyhow::{ensure, Context, Result};
#[path = "../capture.rs"]
mod capture;
use resample::{Resampler, RATE};
use std::{
    cell::RefCell,
    ffi::{c_char, CString},
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};
use tokio::sync::oneshot;
use transcribe_cpp::{Backend, Model, ModelOptions, RunOptions, SessionOptions, TranscriptStyle};

const LIMIT: usize = 120 * RATE as usize;

fn weights() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("HOME").context("Missing HOME")?)
            .join("Library/Application Support/Meetlocal/models/cohere-transcribe-2.0-nano")
            .join(nano::NANO_FILE),
    )
}

fn worker() -> Result<()> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .take((LIMIT * 4 + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(
        !bytes.is_empty() && bytes.len() <= LIMIT * 4 && bytes.len() % 4 == 0,
        "Invalid clip"
    );
    let pcm: Vec<_> = bytes
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
        .collect();
    drop(bytes);
    let path = weights()?;
    nano::verify_nano(&path)?;
    let model = Model::load_with(
        path,
        &ModelOptions {
            backend: Backend::Metal,
            no_mmap: true,
            ..Default::default()
        },
    )?;
    let mut session = model.session_with(&SessionOptions {
        n_threads: 4,
        ..Default::default()
    })?;
    let result = session.run(
        &pcm,
        &RunOptions {
            language: Some("en".into()),
            transcript_style: TranscriptStyle::Clean,
            ..Default::default()
        },
    )?;
    print!("{}", result.text.trim());
    Ok(())
}

fn recognize(samples: &[f32]) -> Result<String> {
    ensure!(
        samples.len() >= RATE as usize / 5 && samples.iter().any(|x| x.abs() > 0.003),
        "No speech detected"
    );
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--nano-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let written = {
        let mut pipe = std::io::BufWriter::new(child.stdin.take().unwrap());
        samples
            .iter()
            .try_for_each(|x| pipe.write_all(&x.to_le_bytes()))
            .and_then(|_| pipe.flush())
    };
    let result = child.wait_with_output()?;
    ensure!(
        result.status.success(),
        "Nano failed. Check the installed model."
    );
    written?;
    let text = String::from_utf8(result.stdout)?;
    ensure!(!text.trim().is_empty(), "No speech detected");
    Ok(text)
}

async fn record(mut stop: oneshot::Receiver<bool>) -> Result<Option<Vec<f32>>> {
    tokio::select! {
        _ = &mut stop => return Ok(None),
        permission = capture::authorize() => permission?,
    }
    let mut mic = capture::Input::open(false)?;
    let rate = mic.rate;
    let mut tick = tokio::time::interval(Duration::from_millis(12));
    let mut converter = Resampler::default();
    let mut samples = Vec::new();
    let deadline = tokio::time::sleep(Duration::from_secs(120));
    tokio::pin!(deadline);
    unsafe { listening() };
    while samples.len() < LIMIT {
        tokio::select! {
            biased;
            finish = &mut stop => {
                if !finish.unwrap_or(false) {return Ok(None);}
                samples.extend(converter.process(mic.read()?,rate));
                break;
            },
            _ = &mut deadline => break,
            _ = tick.tick() => {
                let packet=mic.read()?;
                if !packet.is_empty(){samples.extend(converter.process(packet,rate));}
            }
        }
    }
    samples.truncate(LIMIT);
    Ok(Some(samples))
}

// AppKit calls toggle on its main thread. Native status updates copy their
// arguments before dispatching back to that same thread.
extern "C" {
    fn run_menu(toggle: extern "C" fn(bool, bool));
    fn listening();
    fn processing();
    fn completed(text: *const c_char, error: bool);
}
thread_local! {
    static STOP: RefCell<Option<oneshot::Sender<bool>>> = const {RefCell::new(None)};
}

extern "C" fn toggle(start: bool, cancel: bool) {
    STOP.with_borrow_mut(|slot| {
        if !start {
            if let Some(stop) = slot.take() {
                let _ = stop.send(!cancel);
            }
            return;
        }

        let (tx, rx) = oneshot::channel();
        *slot = Some(tx);
        std::thread::spawn(move || {
            let result = (|| -> Result<String> {
                ensure!(
                    weights()?.is_file(),
                    "Open Meetlocal and download Cohere Nano first"
                );
                let Some(samples) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?
                    .block_on(record(rx))?
                else {
                    return Ok(String::new());
                };
                unsafe { processing() };
                recognize(&samples)
            })();
            let failed = result.is_err();
            let message =
                CString::new(result.unwrap_or_else(|e| e.to_string()).replace('\0', "")).unwrap();
            unsafe { completed(message.as_ptr(), failed) };
        });
    });
}

fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--nano-worker") {
        return worker();
    }
    unsafe { run_menu(toggle) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_and_accidental_taps_skip_inference() {
        for pcm in [vec![0.0; RATE as usize], vec![0.4; 800]] {
            assert_eq!(
                recognize(&pcm).unwrap_err().to_string(),
                "No speech detected"
            );
        }
    }
}
