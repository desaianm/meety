pub const RATE: u32 = 16000;
/// Packet-independent weighted averaging for fractional input sample rates.
#[derive(Default)]
pub struct Resampler {
    phase: f64,
    sum: f64,
}
impl Resampler {
    pub fn process(&mut self, samples: &[f32], rate: f64) -> Vec<f32> {
        let ratio = rate / RATE as f64;
        let mut out = Vec::with_capacity((samples.len() as f64 / ratio).ceil() as usize);
        for &value in samples {
            let mut left = 1.0f64;
            while left > 1e-9 {
                let take = left.min(ratio - self.phase);
                self.sum += value as f64 * take;
                self.phase += take;
                left -= take;
                if self.phase >= ratio - 1e-9 {
                    out.push((self.sum / ratio) as f32);
                    self.sum = 0.0;
                    self.phase = 0.0;
                }
            }
        }
        out
    }
}
