use std::collections::VecDeque;

use cpal::Sample;
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use super::{AudioClip, PRE_ROLL_SAMPLES, TARGET_SAMPLE_RATE};
use crate::error::{EarError, EarResult};

const RESAMPLER_CHUNK_SIZE: usize = 512;

pub(crate) fn mixdown_frame<T: Sample>(frame: &[T]) -> f32
where
    f32: cpal::FromSample<T>,
{
    if frame.is_empty() {
        return 0.0;
    }

    let sum = frame
        .iter()
        .map(|sample| sample.to_sample::<f32>())
        .sum::<f32>();
    let mono = sum / frame.len() as f32;
    if mono.is_finite() {
        mono.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

#[derive(Debug)]
struct PreRollBuffer {
    samples: VecDeque<f32>,
}

impl PreRollBuffer {
    fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(PRE_ROLL_SAMPLES),
        }
    }

    fn push(&mut self, samples: &[f32]) {
        if samples.len() >= PRE_ROLL_SAMPLES {
            self.samples.clear();
            self.samples
                .extend(samples[samples.len() - PRE_ROLL_SAMPLES..].iter().copied());
            return;
        }

        let overflow = (self.samples.len() + samples.len()).saturating_sub(PRE_ROLL_SAMPLES);
        self.samples.drain(..overflow);
        self.samples.extend(samples.iter().copied());
    }

    fn take(&mut self) -> Vec<f32> {
        self.samples.drain(..).collect()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.samples.len()
    }
}

enum ResamplerKind {
    Passthrough,
    Sinc(Box<SincFixedIn<f32>>),
}

/// Incremental single-channel resampler. Rubato never runs on the cpal callback thread.
pub(crate) struct StreamingResampler {
    input_rate: u32,
    resampler: ResamplerKind,
    pending: Vec<f32>,
    delay_remaining: usize,
    total_input_frames: u64,
    emitted_frames: u64,
}

impl StreamingResampler {
    pub(crate) fn new(input_rate: u32) -> EarResult<Self> {
        if input_rate == 0 {
            return Err(EarError::Audio(
                "input device reported a zero sample rate".to_string(),
            ));
        }

        if input_rate == TARGET_SAMPLE_RATE {
            return Ok(Self {
                input_rate,
                resampler: ResamplerKind::Passthrough,
                pending: Vec::new(),
                delay_remaining: 0,
                total_input_frames: 0,
                emitted_frames: 0,
            });
        }

        let parameters = SincInterpolationParameters {
            sinc_len: 128,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 128,
            window: WindowFunction::BlackmanHarris2,
        };
        let resampler = SincFixedIn::<f32>::new(
            f64::from(TARGET_SAMPLE_RATE) / f64::from(input_rate),
            1.0,
            parameters,
            RESAMPLER_CHUNK_SIZE,
            1,
        )
        .map_err(|error| EarError::Audio(format!("failed to create resampler: {error}")))?;
        let delay_remaining = resampler.output_delay();

        Ok(Self {
            input_rate,
            resampler: ResamplerKind::Sinc(Box::new(resampler)),
            pending: Vec::with_capacity(RESAMPLER_CHUNK_SIZE * 2),
            delay_remaining,
            total_input_frames: 0,
            emitted_frames: 0,
        })
    }

    pub(crate) fn push(&mut self, samples: &[f32]) -> EarResult<Vec<f32>> {
        self.total_input_frames += samples.len() as u64;
        if matches!(self.resampler, ResamplerKind::Passthrough) {
            self.emitted_frames += samples.len() as u64;
            return Ok(samples.to_vec());
        }

        self.pending.extend_from_slice(samples);
        let mut output = Vec::new();
        while self.pending.len() >= RESAMPLER_CHUNK_SIZE {
            let input = vec![self.pending[..RESAMPLER_CHUNK_SIZE].to_vec()];
            let processed = match &mut self.resampler {
                ResamplerKind::Sinc(resampler) => resampler
                    .process(&input, None)
                    .map_err(|error| EarError::Audio(format!("resampling failed: {error}")))?,
                ResamplerKind::Passthrough => unreachable!("passthrough returned above"),
            };
            self.pending.drain(..RESAMPLER_CHUNK_SIZE);
            self.append_processed(processed, &mut output, None);
        }
        Ok(output)
    }

    pub(crate) fn finish(mut self) -> EarResult<Vec<f32>> {
        if matches!(self.resampler, ResamplerKind::Passthrough) {
            return Ok(Vec::new());
        }

        let expected_frames = self.expected_output_frames();
        let mut output = Vec::new();
        let pending = std::mem::take(&mut self.pending);
        let input = vec![pending];
        let processed = match &mut self.resampler {
            ResamplerKind::Sinc(resampler) => resampler
                .process_partial(Some(&input), None)
                .map_err(|error| EarError::Audio(format!("failed to flush resampler: {error}")))?,
            ResamplerKind::Passthrough => unreachable!("passthrough returned above"),
        };
        self.append_processed(processed, &mut output, Some(expected_frames));

        // One empty chunk is sufficient to flush the 128-tap filter because the
        // processing chunk is 512 frames. Trim padded zeros to the source duration.
        let processed = match &mut self.resampler {
            ResamplerKind::Sinc(resampler) => resampler
                .process_partial::<Vec<f32>>(None, None)
                .map_err(|error| {
                    EarError::Audio(format!("failed to drain resampler delay: {error}"))
                })?,
            ResamplerKind::Passthrough => unreachable!("passthrough returned above"),
        };
        self.append_processed(processed, &mut output, Some(expected_frames));
        Ok(output)
    }

    fn expected_output_frames(&self) -> u64 {
        (self.total_input_frames * u64::from(TARGET_SAMPLE_RATE) + u64::from(self.input_rate) / 2)
            / u64::from(self.input_rate)
    }

    fn append_processed(
        &mut self,
        processed: Vec<Vec<f32>>,
        output: &mut Vec<f32>,
        expected_total: Option<u64>,
    ) {
        let Some(channel) = processed.into_iter().next() else {
            return;
        };

        let delay = self.delay_remaining.min(channel.len());
        self.delay_remaining -= delay;
        let remaining = &channel[delay..];
        let allowed = expected_total
            .map(|expected| expected.saturating_sub(self.emitted_frames) as usize)
            .unwrap_or(usize::MAX);
        let count = allowed.min(remaining.len());
        output.extend_from_slice(&remaining[..count]);
        self.emitted_frames += count as u64;
    }
}

/// Owns resampled audio and swaps the armed pre-roll into a recording atomically
/// from the controller's perspective (never from the real-time callback).
pub(crate) struct CaptureProcessor {
    resampler: StreamingResampler,
    pre_roll: PreRollBuffer,
    recorded: Vec<f32>,
    recording: bool,
}

impl CaptureProcessor {
    pub(crate) fn new(input_rate: u32) -> EarResult<Self> {
        Ok(Self {
            resampler: StreamingResampler::new(input_rate)?,
            pre_roll: PreRollBuffer::new(),
            recorded: Vec::new(),
            recording: false,
        })
    }

    pub(crate) fn start_recording(&mut self) {
        self.recorded = self.pre_roll.take();
        self.recording = true;
    }

    pub(crate) fn push_native(&mut self, samples: &[f32]) -> EarResult<()> {
        let output = self.resampler.push(samples)?;
        if self.recording {
            self.recorded.extend_from_slice(&output);
        } else {
            self.pre_roll.push(&output);
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> EarResult<AudioClip> {
        let tail = self.resampler.finish()?;
        if self.recording {
            self.recorded.extend_from_slice(&tail);
        } else {
            self.pre_roll.push(&tail);
        }
        Ok(AudioClip::new(self.recorded))
    }

    #[cfg(test)]
    fn pre_roll_len(&self) -> usize {
        self.pre_roll.len()
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    #[test]
    fn mixdown_handles_arbitrary_channel_counts_and_invalid_samples() {
        let stereo = [16_000_i16, -16_000_i16];
        assert!(mixdown_frame(&stereo).abs() < 0.0001);

        let six_channels = [0.25_f32; 6];
        assert!((mixdown_frame(&six_channels) - 0.25).abs() < f32::EPSILON);
        assert_eq!(mixdown_frame(&[f32::NAN, f32::NAN]), 0.0);
        assert_eq!(mixdown_frame::<f32>(&[]), 0.0);
    }

    #[test]
    fn resamples_arbitrary_rates_to_clean_16khz_mono() {
        for input_rate in [8_000, 44_100, 48_000, 96_000] {
            let input: Vec<f32> = (0..input_rate)
                .map(|index| 0.4 * (TAU * 440.0 * index as f32 / input_rate as f32).sin())
                .collect();
            let mut resampler = StreamingResampler::new(input_rate).expect("create resampler");
            let mut output = Vec::new();
            for chunk in input.chunks(317) {
                output.extend(resampler.push(chunk).expect("resample chunk"));
            }
            output.extend(resampler.finish().expect("flush resampler"));

            assert_eq!(
                output.len(),
                TARGET_SAMPLE_RATE as usize,
                "rate {input_rate}"
            );
            assert!(output.iter().all(|sample| sample.is_finite()));
            assert!(output.iter().all(|sample| sample.abs() <= 1.0));
            let middle = &output[2_000..14_000];
            let rms = (middle.iter().map(|sample| sample * sample).sum::<f32>()
                / middle.len() as f32)
                .sqrt();
            assert!(rms > 0.2 && rms < 0.4, "rate {input_rate}, RMS {rms}");
        }
    }

    #[test]
    fn recording_prepends_exactly_250ms_of_pre_roll() {
        let mut processor = CaptureProcessor::new(TARGET_SAMPLE_RATE).expect("create processor");
        let armed: Vec<f32> = (0..5_000).map(|index| index as f32 / 10_000.0).collect();
        processor.push_native(&armed).expect("buffer armed audio");
        assert_eq!(processor.pre_roll_len(), PRE_ROLL_SAMPLES);

        processor.start_recording();
        processor.push_native(&[0.75; 100]).expect("record audio");
        let clip = processor.finish().expect("finish clip");

        assert_eq!(clip.samples.len(), PRE_ROLL_SAMPLES + 100);
        assert_eq!(clip.samples[0], 0.1);
        assert_eq!(clip.samples[PRE_ROLL_SAMPLES - 1], 0.4999);
        assert_eq!(clip.samples[PRE_ROLL_SAMPLES], 0.75);
    }

    #[test]
    fn device_loss_finalizes_partial_recording() {
        let mut processor = CaptureProcessor::new(TARGET_SAMPLE_RATE).expect("create processor");
        processor.push_native(&[0.1; 800]).expect("arm audio");
        processor.start_recording();
        processor.push_native(&[0.4; 800]).expect("record audio");

        // The controller uses this same finish path for cpal stream errors/hot-unplug.
        let clip = processor.finish().expect("finalize disconnected stream");
        assert_eq!(clip.sample_rate, TARGET_SAMPLE_RATE);
        assert_eq!(clip.samples.len(), 1_600);
        assert_eq!(clip.duration_ms, 100);
        assert_eq!(&clip.samples[800..], &[0.4; 800]);
    }
}
