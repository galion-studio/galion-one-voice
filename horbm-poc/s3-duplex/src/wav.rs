//! 16-bit PCM WAV, read into 16 kHz mono. Nothing here is committed.
//! A stereo file is averaged. Any other rate is resampled linearly.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use crate::SAMPLE_RATE;

const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug)]
pub struct WavError(pub String);

impl std::fmt::Display for WavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WavError {}

pub fn read_wav(path: &Path) -> Result<Vec<i16>, WavError> {
    let mut file =
        File::open(path).map_err(|err| WavError(format!("{}: {err}", path.display())))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|err| WavError(err.to_string()))?;
    if bytes.len() > MAX_BYTES {
        return Err(WavError(format!(
            "{} is {} bytes; the cap is {MAX_BYTES}",
            path.display(),
            bytes.len()
        )));
    }
    decode(&bytes)
}

pub fn write_wav(path: &Path, pcm: &[i16]) -> Result<(), WavError> {
    let mut file =
        File::create(path).map_err(|err| WavError(format!("{}: {err}", path.display())))?;
    let data_bytes = pcm.len().saturating_mul(2);
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(36u32 + data_bytes as u32).to_le_bytes());
    header.extend_from_slice(b"WAVE");
    header.extend_from_slice(b"fmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    header.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    file.write_all(&header)
        .and_then(|_| {
            let mut raw = Vec::with_capacity(data_bytes);
            for sample in pcm {
                raw.extend_from_slice(&sample.to_le_bytes());
            }
            file.write_all(&raw)
        })
        .map_err(|err| WavError(err.to_string()))
}

fn decode(bytes: &[u8]) -> Result<Vec<i16>, WavError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavError("not a RIFF WAVE file".into()));
    }
    let mut channels = 0u16;
    let mut rate = 0u32;
    let mut bits = 0u16;
    let mut format = 0u16;
    let mut data: Option<&[u8]> = None;
    let mut offset = 12usize;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        let end = start.saturating_add(size).min(bytes.len());
        if id == b"fmt " && end >= start + 16 {
            format = u16::from_le_bytes(bytes[start..start + 2].try_into().unwrap());
            channels = u16::from_le_bytes(bytes[start + 2..start + 4].try_into().unwrap());
            rate = u32::from_le_bytes(bytes[start + 4..start + 8].try_into().unwrap());
            bits = u16::from_le_bytes(bytes[start + 14..start + 16].try_into().unwrap());
        } else if id == b"data" {
            data = Some(&bytes[start..end]);
        }
        offset = end + (size % 2);
    }
    if format != 1 {
        return Err(WavError(format!(
            "WAV format {format} is not 16-bit PCM. No samples were invented."
        )));
    }
    if bits != 16 || !(1..=2).contains(&channels) || rate == 0 {
        return Err(WavError(format!(
            "need 16-bit PCM, 1 or 2 channels, got {bits} bits, {channels} ch, {rate} Hz"
        )));
    }
    let data = data.ok_or_else(|| WavError("WAV has no data chunk".into()))?;
    let mut samples = Vec::with_capacity(data.len() / 2);
    let step = channels as usize * 2;
    let mut at = 0usize;
    while at + step <= data.len() {
        let left = i16::from_le_bytes(data[at..at + 2].try_into().unwrap());
        let sample = if channels == 2 {
            let right = i16::from_le_bytes(data[at + 2..at + 4].try_into().unwrap());
            ((i32::from(left) + i32::from(right)) / 2) as i16
        } else {
            left
        };
        samples.push(sample);
        at += step;
    }
    if rate == SAMPLE_RATE {
        Ok(samples)
    } else {
        Ok(resample(&samples, rate, SAMPLE_RATE))
    }
}

fn resample(input: &[i16], from: u32, to: u32) -> Vec<i16> {
    if input.is_empty() {
        return Vec::new();
    }
    let out_len = ((input.len() as u64) * u64::from(to) / u64::from(from)) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * (from as f64) / (to as f64);
        let left = pos.floor() as usize;
        let frac = (pos - left as f64) as f32;
        let a = input[left.min(input.len() - 1)];
        let b = input[(left + 1).min(input.len() - 1)];
        let mixed = f32::from(a) + (f32::from(b) - f32::from(a)) * frac;
        out.push(
            mixed
                .round()
                .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_temp_wav_roundtrips_and_is_not_in_the_repo() {
        let path = std::env::temp_dir().join("horbm-poc-s3-roundtrip.wav");
        let src: Vec<i16> = (0..1_600).map(|i| ((i * 30) % 1000) as i16).collect();
        write_wav(&path, &src).unwrap();
        let got = read_wav(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got, src);
    }
}
