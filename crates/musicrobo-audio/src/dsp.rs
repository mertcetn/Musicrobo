use realfft::{RealFftPlanner, RealToComplex};
use std::f32::consts::PI;
use std::sync::Arc;

/// Number of logarithmic spectrum output bands for Phase 0 visualization.
pub const BAND_COUNT: usize = 64;
const FFT_SIZE: usize = 2048;

/// Thread-safe snapshot shared between the audio capture thread and GPU renderer.
#[derive(Debug, Clone)]
pub struct SpectrumSnapshot {
    pub bands: [f32; BAND_COUNT],
    pub rms: f32,
    pub peak: f32,
    pub is_silent: bool,
    pub sample_rate: u32,
    pub frames_captured: u64,
}

impl Default for SpectrumSnapshot {
    fn default() -> Self {
        Self {
            bands: [0.0; BAND_COUNT],
            rms: 0.0,
            peak: 0.0,
            is_silent: true,
            sample_rate: 48_000,
            frames_captured: 0,
        }
    }
}

/// Real-time Hann-windowed `realfft` analyzer producing 64 smoothed logarithmic bands.
pub struct SpectrumAnalyzer {
    sample_rate: u32,
    fft: Arc<dyn RealToComplex<f32>>,
    ring: Vec<f32>,
    ring_pos: usize,
    window: Vec<f32>,
    scratch_in: Vec<f32>,
    scratch_out: Vec<realfft::num_complex::Complex<f32>>,
    smoothed_bands: [f32; BAND_COUNT],
    band_ranges: [(usize, usize); BAND_COUNT],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let scratch_out = fft.make_output_vec();

        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos()))
            .collect();

        let band_ranges = build_log_band_ranges(sample_rate, FFT_SIZE);

        Self {
            sample_rate: sample_rate.max(8_000),
            fft,
            ring: vec![0.0; FFT_SIZE],
            ring_pos: 0,
            window,
            scratch_in: vec![0.0; FFT_SIZE],
            scratch_out,
            smoothed_bands: [0.0; BAND_COUNT],
            band_ranges,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Pushes mono samples and updates the 64-band smoothed spectrum.
    pub fn push_mono(&mut self, samples: &[f32]) -> SpectrumSnapshot {
        if samples.is_empty() {
            return SpectrumSnapshot {
                bands: self.smoothed_bands,
                rms: 0.0,
                peak: 0.0,
                is_silent: self.smoothed_bands.iter().all(|&b| b < 0.005),
                sample_rate: self.sample_rate,
                frames_captured: 0,
            };
        }

        let mut sum_sq = 0.0f32;
        let mut peak = 0.0f32;
        for &s in samples {
            let clamped = if s.is_finite() { s } else { 0.0 };
            sum_sq += clamped * clamped;
            peak = peak.max(clamped.abs());
            self.ring[self.ring_pos] = clamped;
            self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
        }
        let rms = (sum_sq / samples.len() as f32).sqrt();

        // Linearize ring buffer with Hann window.
        for i in 0..FFT_SIZE {
            let idx = (self.ring_pos + i) % FFT_SIZE;
            self.scratch_in[i] = self.ring[idx] * self.window[i];
        }

        let _ = self.fft.process(&mut self.scratch_in, &mut self.scratch_out);

        let scale = 2.0 / FFT_SIZE as f32;
        for (band_idx, &(bin_start, bin_end)) in self.band_ranges.iter().enumerate() {
            let mut max_mag = 0.0f32;
            let end = bin_end.min(self.scratch_out.len().saturating_sub(1));
            for &c in self.scratch_out.get(bin_start..=end).into_iter().flatten() {
                let mag = (c.re * c.re + c.im * c.im).sqrt() * scale;
                if mag > max_mag {
                    max_mag = mag;
                }
            }

            // Convert magnitude to normalized [0.0, 1.0] perceptual dB range (-60 dB .. 0 dB).
            let db = 20.0 * (max_mag + 1e-6).log10();
            let norm = ((db + 60.0) / 60.0).clamp(0.0, 1.0);

            // Fast attack, smooth decay for natural bar motion.
            let prev = self.smoothed_bands[band_idx];
            let alpha = if norm > prev { 0.55 } else { 0.18 };
            self.smoothed_bands[band_idx] = prev + (norm - prev) * alpha;
        }

        let is_silent = rms < 1e-4 && self.smoothed_bands.iter().all(|&b| b < 0.01);

        SpectrumSnapshot {
            bands: self.smoothed_bands,
            rms,
            peak,
            is_silent,
            sample_rate: self.sample_rate,
            frames_captured: samples.len() as u64,
        }
    }
}

fn build_log_band_ranges(sample_rate: u32, fft_size: usize) -> [(usize, usize); BAND_COUNT] {
    let min_freq = 24.0f32;
    let max_freq = (sample_rate as f32 * 0.45).clamp(1_000.0, 16_000.0);
    let nyquist_bin = fft_size / 2;
    let hz_per_bin = sample_rate as f32 / fft_size as f32;

    let mut ranges = [(1usize, 1usize); BAND_COUNT];
    for (i, slot) in ranges.iter_mut().enumerate() {
        let t0 = i as f32 / BAND_COUNT as f32;
        let t1 = (i + 1) as f32 / BAND_COUNT as f32;
        let f0 = min_freq * (max_freq / min_freq).powf(t0);
        let f1 = min_freq * (max_freq / min_freq).powf(t1);

        let b0 = ((f0 / hz_per_bin).floor() as usize).clamp(1, nyquist_bin);
        let b1 = ((f1 / hz_per_bin).ceil() as usize).clamp(b0, nyquist_bin);
        *slot = (b0, b1);
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_wave_excites_mid_band_and_silence_stays_quiet() {
        let mut analyzer = SpectrumAnalyzer::new(48_000);
        let silence = vec![0.0f32; 4096];
        let quiet = analyzer.push_mono(&silence);
        assert!(quiet.is_silent);

        let freq = 1_000.0f32;
        let sine: Vec<f32> = (0..4096)
            .map(|i| 0.5 * (2.0 * PI * freq * i as f32 / 48_000.0).sin())
            .collect();
        let snap = analyzer.push_mono(&sine);
        assert!(!snap.is_silent);

        let (peak_band, &peak_val) = snap
            .bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert!(peak_val > 0.4, "expected strong 1 kHz peak, got {peak_val}");
        // 1 kHz lies in the upper-middle logarithmic bands (~30..45 out of 64).
        assert!(
            (30..=45).contains(&peak_band),
            "expected 1 kHz peak in band 30..=45, got {peak_band}"
        );
    }
}
