use std::{fs, io::Cursor, path::Path};

use super::{AudioClip, TARGET_SAMPLE_RATE};
use crate::error::{EarError, EarResult};

impl AudioClip {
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

        let mut reader = hound::WavReader::open(path).expect("open WAV");
        assert_eq!(reader.duration(), TARGET_SAMPLE_RATE / 10);
        assert_eq!(clip.duration_ms, 100);
        assert_eq!(reader.samples::<i16>().count(), 1_600);
    }
}
