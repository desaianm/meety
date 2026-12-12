use crate::{
    model::{self, Choice},
    resample::{Resampler, RATE},
    store::{Paths, Segment},
};
use anyhow::{bail, Context, Result};
use fs2::FileExt;
use moonshine_rs::Transcriber;
use std::{collections::BTreeMap, fs, path::Path};

pub fn run(p: &Paths, id: &str) -> Result<()> {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(p.root.join("transcription.lock"))?;
    lock.try_lock_exclusive()
        .context("Another transcription is running; retry after it finishes")?;
    let transcript = p.get(id)?;
    if transcript.meeting.status == "recording" {
        bail!("Stop recording before transcribing");
    }
    let choice = model::selected(p);
    if !model::available(p, choice) {
        bail!(
            "English model missing. Run meetlocal model install {}",
            choice.name()
        );
    }
    let id = &transcript.meeting.id;
    p.set_status(id, "transcribing", None)?;
    let result = (|| -> Result<()> {
        let (mut segments, duration) = if choice == Choice::Nano {
            match run_nano(p, id) {
                Ok(output) => output,
                Err(error) => {
                    let Some(fallback) = model::fallback(p, choice) else {
                        return Err(
                            error.context("Nano failed and no Moonshine fallback is installed")
                        );
                    };
                    eprintln!(
                        "Nano unavailable ({error:#}). Retrying with Moonshine {}.",
                        fallback.name()
                    );
                    moonshine(p, &transcript, fallback).with_context(|| {
                        format!("Nano failed ({error:#}) and Moonshine fallback failed")
                    })?
                }
            }
        } else {
            moonshine(p, &transcript, choice)?
        };
        segments.sort_by_key(|s| s.start_ms);
        p.save_transcript(id, &segments, duration)?;
        // Titling must never turn a successfully saved transcript into a failure.
        // Ownership/revision checks inside this operation protect concurrent edits.
        let _ = crate::titles::after_transcription(p, id, &segments);
        Ok(())
    })();
    if let Err(e) = &result {
        p.set_status(id, "failed", Some(&format!("{e:#}")))?;
    }
    result
}

type Output = (Vec<Segment>, f64);

fn tracks(
    p: &Paths,
    id: &str,
    mut decode: impl FnMut(hound::WavReader<std::io::BufReader<fs::File>>, &str) -> Result<Vec<Segment>>,
) -> Result<Output> {
    let mut segments = Vec::new();
    let mut duration = 0.0_f64;
    let mut found = false;
    for (name, source) in [
        ("microphone.wav", "You"),
        ("system.wav", "Meeting audio"),
        ("import.wav", "Imported audio"),
    ] {
        let file = p.meeting_dir(id).join(name);
        if !file.try_exists()? {
            continue;
        }
        found = true;
        let reader = hound::WavReader::open(file)?;
        let spec = reader.spec();
        if spec.channels != 1
            || spec.sample_rate != RATE
            || spec.sample_format != hound::SampleFormat::Float
            || spec.bits_per_sample != 32
        {
            bail!("Internal audio must be 16kHz mono float32 WAV");
        }
        let seconds = reader.duration() as f64 / RATE as f64;
        if seconds == 0.0 {
            continue;
        }

        duration = duration.max(seconds);
        segments.extend(decode(reader, source)?);
    }
    if !found {
        bail!("No retained audio found for this meeting");
    }
    Ok((segments, duration))
}

// Isolate native Metal failures. Only the parent owns the lock and commits
// results, so a failed second track can never leave a mixed transcript.
fn run_nano(p: &Paths, id: &str) -> Result<Output> {
    if !model::ready(p, Choice::Nano) {
        bail!("Run meetlocal model install nano");
    }
    let worker = std::process::Command::new(std::env::current_exe()?)
        .arg("--data-dir")
        .arg(&p.root)
        .arg("nano-worker")
        .arg(id)
        .output()?;
    if !worker.status.success() {
        let stderr = String::from_utf8_lossy(&worker.stderr);
        let message = stderr
            .lines()
            .rev()
            .find(|s| s.starts_with("meetlocal:"))
            .unwrap_or("Native transcription failed");
        bail!("{message} ({})", worker.status);
    }
    serde_json::from_slice(&worker.stdout).context("Read Nano transcript")
}

pub fn nano_worker(p: &Paths, id: &str) -> Result<Output> {
    use transcribe_cpp::{
        Backend, Model, ModelOptions, RunOptions, SessionOptions, TimestampKind, TranscriptStyle,
    };
    let model = Model::load_with(
        model::verified_nano(p)?,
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
    let options = RunOptions {
        language: Some("en".into()),
        timestamps: TimestampKind::Word,
        transcript_style: TranscriptStyle::Verbatim,
        ..Default::default()
    };
    tracks(p, id, |reader, source| {
        let pcm = reader
            .into_samples::<f32>()
            .collect::<Result<Vec<_>, _>>()?;
        let result = session.run(&pcm, &options)?;
        nano_segments(&result, source)
    })
}

fn nano_segments(result: &transcribe_cpp::Transcript, source: &str) -> Result<Vec<Segment>> {
    let mut lines: Vec<Segment> = Vec::new();
    for word in &result.words {
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(last) = lines.last_mut() {
            if word.t0_ms - last.end_ms < 750
                && word.t1_ms - last.start_ms <= 8000
                && !last.text.ends_with(['.', '?', '!'])
            {
                last.text.push(' ');
                last.text.push_str(text);
                last.end_ms = word.t1_ms;
                continue;
            }
        }
        lines.push(Segment {
            start_ms: word.t0_ms,
            end_ms: word.t1_ms,
            source: source.into(),
            text: text.into(),
        });
    }
    // Alignment can omit words. Prefer the complete decoded text in that case.
    let complete = |lines: &[Segment]| {
        lines
            .iter()
            .flat_map(|l| l.text.split_whitespace())
            .eq(result.text.split_whitespace())
    };
    if !complete(&lines) {
        lines = result
            .segments
            .iter()
            .filter(|s| !s.text.trim().is_empty())
            .map(|s| Segment {
                start_ms: s.t0_ms,
                end_ms: s.t1_ms,
                source: source.into(),
                text: s.text.trim().into(),
            })
            .collect();
        if !complete(&lines) {
            bail!("Incomplete Nano timing data");
        }
    }
    Ok(lines)
}

fn moonshine(p: &Paths, transcript: &crate::store::Transcript, choice: Choice) -> Result<Output> {
    let hints = crate::vocabulary::load(p)?;
    let context = crate::vocabulary::context(&hints, transcript);
    let options = crate::vocabulary::options(&hints, &context);
    let engine = Transcriber::from_files(model::path(p, choice), choice.arch()?, Some(&options))
        .context("Load local English model")?;
    tracks(p, &transcript.meeting.id, |mut reader, source| {
        let mut stream = engine.create_stream()?;
        let mut lines = BTreeMap::new();
        let mut samples = reader.samples::<f32>();
        loop {
            let chunk = samples
                .by_ref()
                .take(RATE as usize)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if chunk.is_empty() {
                break;
            }
            stream.add_audio(&chunk, RATE)?;
            for line in stream.poll(false)?.lines {
                lines.insert(line.id, line);
            }
        }
        for line in stream.finalize()?.lines {
            lines.insert(line.id, line);
        }
        let segments = lines
            .into_values()
            .filter(|l| !l.text.trim().is_empty())
            .map(|l| Segment {
                start_ms: (l.start_time as f64 * 1000.0).round() as i64,
                end_ms: ((l.start_time + l.duration) as f64 * 1000.0).round() as i64,
                source: source.into(),
                text: l.text.trim().into(),
            })
            .collect();
        Ok(segments)
    })
}
pub fn import(p: &Paths, input: &Path, title: &str) -> Result<String> {
    let reader = hound::WavReader::open(input).context("Import accepts PCM WAV files")?;
    let spec = reader.spec();
    if spec.channels == 0
        || spec.channels > 32
        || !(8000..=192000).contains(&spec.sample_rate)
        || !matches!(
            (spec.sample_format, spec.bits_per_sample),
            (hound::SampleFormat::Float, 32) | (hound::SampleFormat::Int, 8 | 16 | 24 | 32)
        )
    {
        bail!("Unsupported WAV format");
    }
    let id = p.create(title, "ready")?;
    let result = (|| -> Result<()> {
        let mut writer = hound::WavWriter::create(
            p.meeting_dir(&id).join("import.wav"),
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )?;
        let channels = spec.channels as usize;
        let mut r = Resampler::default();
        let samples: Box<dyn Iterator<Item = Result<f32>>> = match spec.sample_format {
            hound::SampleFormat::Float => Box::new(reader.into_samples::<f32>().map(|v| Ok(v?))),
            hound::SampleFormat::Int => Box::new(
                reader
                    .into_samples::<i32>()
                    .map(move |v| Ok(v? as f32 / 2f32.powi(spec.bits_per_sample as i32 - 1))),
            ),
        };
        let mut samples = samples;
        loop {
            let interleaved = samples
                .by_ref()
                .take(48000 * channels)
                .collect::<Result<Vec<_>>>()?;
            if interleaved.is_empty() {
                break;
            }
            if interleaved.len() % channels != 0 {
                bail!("Truncated WAV frame");
            }
            let mono: Vec<f32> = interleaved
                .chunks_exact(channels)
                .map(|c| c.iter().sum::<f32>() / channels as f32)
                .collect();
            for v in r.process(&mono, spec.sample_rate as f64) {
                writer.write_sample(v)?;
            }
        }
        writer.finalize()?;
        run(p, &id)
    })();
    if let Err(e) = result {
        p.set_status(&id, "failed", Some(&format!("{e:#}")))?;
        bail!("Import {id} retained for retry: {e:#}");
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use transcribe_cpp::{Transcript, Word};

    #[test]
    fn nano_preserves_text_and_splits_on_pauses() -> Result<()> {
        let mut transcript = Transcript {
            text: "First line. Next".into(),
            words: [(0, 100, "First"), (110, 200, "line."), (1200, 1600, "Next")]
                .into_iter()
                .map(|(t0_ms, t1_ms, text)| Word {
                    t0_ms,
                    t1_ms,
                    text: text.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let lines = nano_segments(&transcript, "You")?;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "First line.");
        assert_eq!(lines[1].start_ms, 1200);
        assert_eq!(lines[1].source, "You");

        transcript.words.pop();
        assert!(nano_segments(&transcript, "You").is_err());
        transcript.segments.push(transcribe_cpp::Segment {
            text: transcript.text.clone(),
            t1_ms: 1600,
            ..Default::default()
        });
        assert_eq!(nano_segments(&transcript, "You")?[0].text, transcript.text);
        Ok(())
    }
}
