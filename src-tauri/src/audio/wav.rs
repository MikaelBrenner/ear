use std::{fs, io::Cursor, path::Path};

use super::{processing::StreamingResampler, AudioClip, TARGET_SAMPLE_RATE};
use crate::error::{EarError, EarResult};

impl AudioClip {
    /// Load a WAV file from disk and normalize it to 16kHz mono float32 samples.
    pub fn from_wav_file(path: impl AsRef<Path>) -> EarResult<Self> {
        let path = path.as_ref();
        let mut reader = hound::WavReader::open(path).map_err(|error| {
            EarError::Audio(format!(
                "failed to open WAV file {}: {error}",
                path.display()
            ))
        })?;
        let spec = reader.spec();
        if spec.channels == 0 || spec.sample_rate == 0 {
            return Err(EarError::Audio(format!(
                "WAV file {} has invalid channel/sample-rate metadata",
                path.display()
            )));
        }
        let channels = usize::from(spec.channels);
        let interleaved: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Int => {
                let bits = spec.bits_per_sample.clamp(1, 32);
                let scale = (1_i64 << (bits - 1)) as f32;
                reader
                    .samples::<i32>()
                    .map(|sample| {
                        sample
                            .map(|value| (value as f32 / scale).clamp(-1.0, 1.0))
                            .map_err(|error| {
                                EarError::Audio(format!(
                                    "failed to decode PCM sample in {}: {error}",
                                    path.display()
                                ))
                            })
                    })
                    .collect::<EarResult<Vec<_>>>()?
            }
            hound::SampleFormat::Float => reader
                .samples::<f32>()
                .map(|sample| {
                    sample
                        .map(|value| {
                            if value.is_finite() {
                                value.clamp(-1.0, 1.0)
                            } else {
                                0.0
                            }
                        })
                        .map_err(|error| {
                            EarError::Audio(format!(
                                "failed to decode float sample in {}: {error}",
                                path.display()
                            ))
                        })
                })
                .collect::<EarResult<Vec<_>>>()?,
        };

        let mut mono = Vec::with_capacity(interleaved.len() / channels + 1);
        for frame in interleaved.chunks(channels) {
            let sum: f32 = frame.iter().copied().sum();
            mono.push((sum / frame.len() as f32).clamp(-1.0, 1.0));
        }

        if spec.sample_rate == TARGET_SAMPLE_RATE {
            return Ok(Self::new(mono));
        }

        let mut resampler = StreamingResampler::new(spec.sample_rate)?;
        let mut resampled = resampler.push(&mono)?;
        resampled.extend(resampler.finish()?);
        Ok(Self::new(resampled))
    }

    /// Encode a RIFF/WAVE file containing 16kHz mono signed 16-bit PCM samples.
    pub fn to_wav_bytes(&self) -> EarResult<Vec<u8>> {
        if self.sample_rate != TARGET_SAMPLE_RATE {
            return Err(EarError::Audio(format!(
                "WAV output requires {TARGET_SAMPLE_RATE}Hz audio, got {}Hz",
                self.sample_rate
            )));
        }

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: TARGET_SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = hound::WavWriter::new(&mut cursor, spec)
                .map_err(|error| EarError::Audio(format!("failed to create WAV: {error}")))?;
            for sample in &self.samples {
                writer
                    .write_sample(float_to_pcm_i16(*sample))
                    .map_err(|error| EarError::Audio(format!("failed to encode WAV: {error}")))?;
            }
            writer
                .finalize()
                .map_err(|error| EarError::Audio(format!("failed to finalize WAV: {error}")))?;
        }
        Ok(cursor.into_inner())
    }

    pub fn write_wav(&self, path: impl AsRef<Path>) -> EarResult<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                EarError::Audio(format!(
                    "failed to create audio directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        fs::write(path, self.to_wav_bytes()?).map_err(|error| {
            EarError::Audio(format!(
                "failed to write WAV file {}: {error}",
                path.display()
            ))
        })
    }
}

fn float_to_pcm_i16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    let sample = sample.clamp(-1.0, 1.0);
    if sample <= -1.0 {
        i16::MIN
    } else {
        (sample * f32::from(i16::MAX)).round() as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_is_valid_16khz_mono_16bit_pcm() {
        let clip = AudioClip::new(vec![-1.0, -0.5, 0.0, 0.5, 1.0, f32::NAN]);
        let bytes = clip.to_wav_bytes().expect("encode WAV");
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");

        let mut reader = hound::WavReader::new(Cursor::new(bytes)).expect("decode WAV");
        assert_eq!(reader.spec().sample_rate, TARGET_SAMPLE_RATE);
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().bits_per_sample, 16);
        assert_eq!(reader.spec().sample_format, hound::SampleFormat::Int);
        let samples: Vec<i16> = reader
            .samples::<i16>()
            .collect::<Result<_, _>>()
            .expect("read PCM samples");
        assert_eq!(samples, vec![i16::MIN, -16_384, 0, 16_384, i16::MAX, 0]);
    }

    #[test]
    fn wav_file_round_trip_and_duration() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("nested/clip.wav");
        let clip = AudioClip::new(vec![0.25; TARGET_SAMPLE_RATE as usize / 10]);
        clip.write_wav(&path).expect("write WAV");

        let mut reader = hound::WavReader::open(&path).expect("open WAV");
        assert_eq!(reader.duration(), TARGET_SAMPLE_RATE / 10);
        assert_eq!(clip.duration_ms, 100);
        assert_eq!(reader.samples::<i16>().count(), 1_600);

        let reloaded = AudioClip::from_wav_file(&path).expect("reload WAV");
        assert_eq!(reloaded.sample_rate, TARGET_SAMPLE_RATE);
        assert_eq!(reloaded.duration_ms, 100);
        assert_eq!(reloaded.samples.len(), 1_600);
        assert!((reloaded.samples[0] - 0.25).abs() < 0.001);
    }
}
