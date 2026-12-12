//! Exclusive ownership of a native input. Only the audio thread touches the
//! handle. Core Audio writes to a fixed buffer, drained in batches here.
use anyhow::{bail, ensure, Result};
use std::{
    ffi::c_void,
    ptr::NonNull,
    time::{Duration, Instant},
};

extern "C" {
    fn meety_mic_access(request: bool) -> i32;
    fn meety_open(playback: bool, rate: *mut f64, error: *mut i32) -> *mut c_void;
    fn meety_read(handle: *mut c_void, out: *mut f32, max: u32, check: bool) -> i32;
    fn meety_close(handle: *mut c_void);
}

pub async fn authorize() -> Result<()> {
    let mut state = unsafe { meety_mic_access(true) };
    for _ in 0..400 {
        match state {
            3 => return Ok(()),
            0 => tokio::time::sleep(Duration::from_millis(100)).await,
            _ => bail!(
                "Allow microphone access under System Settings → Privacy & Security → Microphone"
            ),
        }
        state = unsafe { meety_mic_access(false) };
    }
    bail!("Microphone permission timed out")
}

pub struct Input {
    handle: NonNull<c_void>,
    pub rate: f64,
    last_check: Instant,
    last_audio: Instant,
    playback: bool,
    buffer: Vec<f32>,
}

impl Input {
    pub fn open(playback: bool) -> Result<Self> {
        let mut rate = 0.;
        let mut error = 0;
        let ptr = unsafe { meety_open(playback, &mut rate, &mut error) };
        let source = if playback {
            "system audio"
        } else {
            "microphone"
        };
        let handle = NonNull::new(ptr).ok_or_else(|| {
            anyhow::anyhow!(
                "Cannot start {source} ({error}). Check audio permissions and device settings."
            )
        })?;
        Ok(Self {
            handle,
            rate,
            playback,
            last_check: Instant::now(),
            last_audio: Instant::now(),
            buffer: vec![0.; 16384],
        })
    }

    pub fn read(&mut self) -> Result<&[f32]> {
        let check = self.last_check.elapsed() >= Duration::from_millis(500);
        if check {
            self.last_check = Instant::now();
        }
        let n = unsafe {
            meety_read(
                self.handle.as_ptr(),
                self.buffer.as_mut_ptr(),
                self.buffer.len() as u32,
                check,
            )
        };
        match n {
            -1 => bail!("Audio buffer overflow"),
            -2 => bail!("Audio input format changed. Start a new recording."),
            n if n < 0 => bail!("Audio input failed ({n})"),
            0 => ensure!(
                self.playback || self.last_audio.elapsed() < Duration::from_secs(4),
                "Microphone stopped delivering audio"
            ),
            _ => self.last_audio = Instant::now(),
        }
        Ok(&self.buffer[..n as usize])
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        unsafe { meety_close(self.handle.as_ptr()) }
    }
}
