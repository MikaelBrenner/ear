use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
    time::Duration,
};

use crate::domain::AudioLevelEvent;

pub(crate) const LEVEL_INTERVAL: Duration = Duration::from_millis(33);
const LEVEL_BAR_COUNT: usize = 16;

/// Real-time-safe telemetry: only lock-free atomics are touched by cpal callbacks.
#[derive(Debug, Default)]
pub(crate) struct AudioLevelMeter {
    rms_bits: AtomicU32,
    peak_bits: AtomicU32,
    frame_count: AtomicU64,
}

impl AudioLevelMeter {
    pub(crate) fn publish(&self, sum_squares: f32, peak: f32, frames: usize) {
        let rms = if frames == 0 {
            0.0
        } else {
            (sum_squares / frames as f32).sqrt()
        };
        self.rms_bits.store(normalize(rms), Ordering::Release);
        self.peak_bits.store(normalize(peak), Ordering::Release);
        self.frame_count.fetch_add(frames as u64, Ordering::Release);
    }

    pub(crate) fn reset(&self) {
        self.rms_bits.store(0, Ordering::Release);
        self.peak_bits.store(0, Ordering::Release);
        self.frame_count.store(0, Ordering::Release);
    }

    pub(crate) fn snapshot(&self) -> MeterSnapshot {
        MeterSnapshot {
            rms: f32::from_bits(self.rms_bits.load(Ordering::Acquire)),
            peak: f32::from_bits(self.peak_bits.load(Ordering::Acquire)),
            frame_count: self.frame_count.load(Ordering::Acquire),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct MeterSnapshot {
    rms: f32,
    peak: f32,
    frame_count: u64,
}

fn normalize(value: f32) -> u32 {
    if value.is_nan() {
        0.0_f32.to_bits()
    } else {
        // Infinity is clamped to the nearest full-scale boundary; NaN above
        // becomes silence. Every published value is finite and normalized.
        value.clamp(0.0, 1.0).to_bits()
    }
}

/// Smooths recent callback meters into a stable multi-bar waveform at 30Hz.
pub(crate) struct WaveformLevels {
    history: VecDeque<f32>,
    last_frame_count: Option<u64>,
}

impl WaveformLevels {
    pub(crate) fn new() -> Self {
        Self {
            history: VecDeque::from(vec![0.0; LEVEL_BAR_COUNT]),
            last_frame_count: None,
        }
    }

    pub(crate) fn tick(&mut self, snapshot: MeterSnapshot) -> AudioLevelEvent {
        let stalled = self.last_frame_count == Some(snapshot.frame_count);
        self.last_frame_count = Some(snapshot.frame_count);
        let (rms, peak) = if stalled {
            (0.0, 0.0)
        } else {
            (snapshot.rms, snapshot.peak)
        };

        self.history.pop_front();
        self.history.push_back(rms);
        AudioLevelEvent {
            rms,
            peak,
            // Square-root scaling keeps quiet speech visible without changing
            // the normalized RMS/peak values exposed to consumers.
            bars: self.history.iter().map(|value| value.sqrt()).collect(),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.history = VecDeque::from(vec![0.0; LEVEL_BAR_COUNT]);
        self.last_frame_count = None;
    }
}

pub(crate) fn silent_level() -> AudioLevelEvent {
    AudioLevelEvent {
        rms: 0.0,
        peak: 0.0,
        bars: vec![0.0; LEVEL_BAR_COUNT],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_publishes_normalized_finite_values() {
        let meter = AudioLevelMeter::default();
        meter.publish(0.25, 0.75, 4);
        let snapshot = meter.snapshot();
        assert_eq!(snapshot.rms, 0.25);
        assert_eq!(snapshot.peak, 0.75);
        assert_eq!(snapshot.frame_count, 4);

        meter.publish(f32::NAN, f32::INFINITY, 1);
        let snapshot = meter.snapshot();
        assert_eq!(snapshot.rms, 0.0);
        assert_eq!(snapshot.peak, 1.0);
    }

    #[test]
    fn waveform_has_multiple_smoothed_bars_and_decays_when_stalled() {
        let meter = AudioLevelMeter::default();
        let mut waveform = WaveformLevels::new();
        meter.publish(0.25, 0.5, 4);
        let event = waveform.tick(meter.snapshot());

        assert_eq!(event.bars.len(), LEVEL_BAR_COUNT);
        assert_eq!(event.rms, 0.25);
        assert_eq!(event.peak, 0.5);
        assert_eq!(event.bars[LEVEL_BAR_COUNT - 1], 0.5);
        assert!(event.bars[..LEVEL_BAR_COUNT - 1]
            .iter()
            .all(|bar| *bar == 0.0));

        let stalled = waveform.tick(meter.snapshot());
        assert_eq!(stalled.rms, 0.0);
        assert_eq!(stalled.peak, 0.0);
        assert!(stalled.bars.iter().all(|bar| bar.is_finite()));
        assert!(stalled.bars.iter().any(|bar| *bar > 0.0));
    }

    #[test]
    fn reset_clears_waveform_history() {
        let mut waveform = WaveformLevels::new();
        let meter = AudioLevelMeter::default();
        meter.publish(1.0, 1.0, 1);
        let _ = waveform.tick(meter.snapshot());
        waveform.reset();
        meter.reset();
        let event = waveform.tick(meter.snapshot());
        assert!(event.bars.iter().all(|bar| *bar == 0.0));
    }
}
