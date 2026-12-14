//! Microphone samples to the 16 kHz mono 16-bit WAV that whisper.cpp reads.

pub const WHISPER_RATE: u32 = 16_000;

/// Averages channels to mono, then picks samples at the new rate (linear blend).
pub fn to_mono_16k(samples: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    let mono: Vec<f32> = samples.chunks(channels.max(1)).map(|frame| frame.iter().sum::<f32>() / frame.len() as f32).collect();
    if rate == WHISPER_RATE || mono.is_empty() {
        return mono;
    }
    let step = f64::from(rate) / f64::from(WHISPER_RATE);
    let count = (mono.len() as f64 / step) as usize;
    (0..count)
        .map(|index| {
            let position = index as f64 * step;
            let left = position as usize;
            let right = (left + 1).min(mono.len() - 1);
            let blend = (position - left as f64) as f32;
            mono[left] * (1.0 - blend) + mono[right] * blend
        })
        .collect()
}

pub fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data_size = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&WHISPER_RATE.to_le_bytes());
    bytes.extend_from_slice(&(WHISPER_RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_size_are_right() {
        let bytes = wav_bytes(&[0.0, 0.5, -0.5]);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(bytes.len(), 44 + 6);
        assert_eq!(i16::from_le_bytes([bytes[48], bytes[49]]), -16383);
    }

    #[test]
    fn stereo_48k_becomes_mono_16k() {
        let stereo = vec![0.2f32; 48_000 * 2];
        let mono = to_mono_16k(&stereo, 2, 48_000);
        assert_eq!(mono.len(), 16_000);
        assert!((mono[100] - 0.2).abs() < 1e-6);
    }
}
