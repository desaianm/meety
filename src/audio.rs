use crate::capture::{authorize, Input};
use crate::resample::{Resampler, RATE};
use anyhow::{bail, Context, Result};
use std::{
    fs::File,
    io::BufWriter,
    path::Path,
    sync::{Arc, Mutex},
    time::Instant,
};

type Writer = hound::WavWriter<BufWriter<File>>;

struct Track {
    writer: Option<Writer>,
    resampler: Resampler,
    written: u64,
    packets: u64,
    rate: Option<f64>,
    last_flush: Instant,
}
impl Track {
    fn create(path: &Path) -> Result<Self> {
        let writer = hound::WavWriter::create(
            path,
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )?;
        Ok(Self {
            writer: Some(writer),
            resampler: Resampler::default(),
            written: 0,
            packets: 0,
            rate: None,
            last_flush: Instant::now(),
        })
    }
    fn append(&mut self, samples: &[f32], rate: f64, position: f64) -> Result<()> {
        if !rate.is_finite() || !(8000.0..=192000.0).contains(&rate) {
            bail!("Unsupported capture sample rate: {rate}");
        }
        if self.rate.is_some_and(|r| (r - rate).abs() > 1.0) {
            self.resampler = Resampler::default();
        }
        self.rate = Some(rate);
        let writer = self.writer.as_mut().context("Audio track already closed")?;
        let target = (position.max(0.0) * RATE as f64) as u64;
        // Align both sources to the host clock; ignore jitter below 5ms.
        if target > self.written + 80 {
            let gap = target - self.written;
            if gap > RATE as u64 * 60 * 60 * 8 {
                bail!("Capture timestamp outside eight-hour limit");
            }
            for _ in 0..gap {
                writer.write_sample(0.0f32)?;
            }
            self.written = target;
        }
        for v in self.resampler.process(samples, rate) {
            writer.write_sample(if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            })?;
            self.written += 1;
        }
        self.packets += 1;
        if self.last_flush.elapsed().as_secs() >= 1 {
            writer.flush()?;
            self.last_flush = Instant::now();
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<()> {
        if let Some(w) = self.writer.take() {
            w.finalize()?;
        }
        Ok(())
    }
}
fn drain(input: &mut Input, track: &mut Track, started: Instant) -> Result<()> {
    let rate = input.rate;
    loop {
        let packet = input.read()?;
        if packet.is_empty() {
            return Ok(());
        }
        let position = if track.packets == 0 {
            (started.elapsed().as_secs_f64() - packet.len() as f64 / rate).max(0.)
        } else {
            track.written as f64 / RATE as f64
        };
        track.append(packet, rate, position)?;
    }
}

pub fn microphone_permission() -> &'static str {
    extern "C" {
        fn meety_mic_access(request: bool) -> i32;
    }
    match unsafe { meety_mic_access(false) } {
        0 => "not_determined",
        1 => "restricted",
        2 => "denied",
        3 => "authorized",
        _ => "unavailable",
    }
}

pub fn other_microphone_users() -> Result<Vec<u32>> {
    extern "C" {
        fn meety_input_users(out: *mut i32, capacity: u32) -> i32;
    }
    let mut pids = [0; 1024];
    let n = unsafe { meety_input_users(pids.as_mut_ptr(), pids.len() as u32) };
    if n < 0 {
        bail!("Microphone activity unavailable");
    }
    let mut users: Vec<_> = pids[..n as usize].iter().map(|&p| p as u32).collect();
    users.sort_unstable();
    users.dedup();
    Ok(users)
}

struct Tracks {
    microphone: Track,
    system: Track,
    error: Option<String>,
}
pub struct Capture {
    stop: tokio::sync::watch::Sender<bool>,
    thread: Option<std::thread::JoinHandle<Result<()>>>,
    tracks: Arc<Mutex<Tracks>>,
    pub started: Instant,
}
impl Capture {
    pub fn start(directory: &Path) -> Result<Self> {
        let tracks = Arc::new(Mutex::new(Tracks {
            microphone: Track::create(&directory.join("microphone.wav"))?,
            system: Track::create(&directory.join("system.wav"))?,
            error: None,
        }));
        let (stop, mut stopped) = tokio::sync::watch::channel(false);
        let (ready, wait) = std::sync::mpsc::channel();
        let shared = tracks.clone();
        let thread = std::thread::spawn(move || {
            let result = (|| -> Result<()> {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                runtime.block_on(async {
                    tokio::select! {
                        result=authorize()=>result?,
                        _=stopped.changed()=>bail!("Recording startup cancelled"),
                    }
                    if *stopped.borrow() {
                        bail!("Recording startup cancelled");
                    }
                    let mut system = Input::open(true)?;
                    if *stopped.borrow() {
                        bail!("Recording startup cancelled");
                    }
                    let mut mic = Input::open(false)?;
                    let started = Instant::now();
                    let mut tick = tokio::time::interval(std::time::Duration::from_millis(12));
                    let _ = ready.send(Ok(started));
                    loop {
                        let finishing = tokio::select! {
                            biased;
                            _=stopped.changed()=>true,
                            _=tick.tick()=>false,
                        };
                        let mut tracks = shared.lock().unwrap();
                        drain(&mut mic, &mut tracks.microphone, started)
                            .context("Microphone capture failed")?;
                        drain(&mut system, &mut tracks.system, started)
                            .context("System audio capture failed")?;
                        if finishing {
                            break;
                        }
                        if started.elapsed().as_secs() >= 8 * 3600 {
                            bail!("Eight-hour recording limit reached. Audio retained.");
                        }
                    }
                    Ok(())
                })
            })();
            if let Err(e) = &result {
                let message = format!("{e:#}");
                let _ = ready.send(Err(message.clone()));
                shared.lock().unwrap().error = Some(message);
            }
            let mut t = shared.lock().unwrap();
            let mic = t.microphone.finish();
            let system = t.system.finish();
            result?;
            mic?;
            system?;
            Ok(())
        });
        let startup = match wait.recv_timeout(std::time::Duration::from_secs(45)) {
            Ok(result) => result,
            Err(error) => {
                let _ = stop.send(true);
                bail!("Audio startup did not finish: {error}. Check permissions and your default microphone, then retry.");
            }
        };
        match startup {
            Ok(started) => Ok(Self {
                stop,
                thread: Some(thread),
                tracks,
                started,
            }),
            Err(error) => {
                let _ = thread.join();
                bail!("{error}");
            }
        }
    }
    pub fn metrics(&self) -> serde_json::Value {
        let t = self.tracks.lock().unwrap();
        serde_json::json!({"microphone_packets":t.microphone.packets,"system_packets":t.system.packets,"elapsed_seconds":self.started.elapsed().as_secs(),"error":t.error})
    }
    pub fn error(&self) -> Option<String> {
        self.tracks.lock().ok().and_then(|t| t.error.clone())
    }
    pub fn stop(mut self) -> Result<()> {
        let _ = self.stop.send(true);
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| anyhow::anyhow!("Capture thread failed"))??;
        }
        let t = self.tracks.lock().unwrap();
        if t.microphone.packets == 0 {
            bail!("No microphone audio received. Grant Microphone access in macOS Privacy & Security. Audio retained.");
        }
        Ok(())
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
/// Explicit hardware diagnostic. No writer, archive entry, or transcription.
pub fn check_inputs() -> Result<serde_json::Value> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            authorize().await?;
            let mut system = Input::open(true)?;
            let mut mic = Input::open(false)?;
            let mut microphone_frames = 0;
            let mut system_frames = 0;
            let start = Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(3) {
                tokio::time::sleep(std::time::Duration::from_millis(12)).await;
                microphone_frames += mic.read()?.len();
                system_frames += system.read()?.len();
            }
            Ok(
                serde_json::json!({"microphone_frames":microphone_frames,"microphone_rate":mic.rate,
            "system_frames":system_frames,"system_rate":system.rate}),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_resampling_is_packet_independent() {
        let input = vec![0.25f32; 44100];
        let whole = Resampler::default().process(&input, 44100.0);
        let mut r = Resampler::default();
        let mut parts = Vec::new();
        for chunk in input.chunks(137) {
            parts.extend(r.process(chunk, 44100.0));
        }
        assert_eq!(whole.len(), 16000);
        assert_eq!(whole, parts);
        assert!(whole.iter().all(|v| (*v - 0.25).abs() < 1e-6));
    }
    #[test]
    fn source_silence_preserves_timeline() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("track.wav");
        let mut track = Track::create(&file)?;
        track.append(&vec![0.5; 480], 48000.0, 1.0)?;
        track.finish()?;
        let r = hound::WavReader::open(file)?;
        assert_eq!(r.duration(), 16160);
        Ok(())
    }
}
