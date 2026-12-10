pub mod dsp;

#[cfg(target_os = "windows")]
pub mod loopback;

pub use dsp::{BAND_COUNT, SpectrumAnalyzer, SpectrumSnapshot};
#[cfg(target_os = "windows")]
pub use loopback::{AudioCaptureHandle, CaptureSource};
