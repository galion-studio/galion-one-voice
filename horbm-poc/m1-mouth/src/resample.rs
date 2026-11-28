//! Model rate to 16 kHz. rubato's fixed FFT resampler, one channel.
//!
//! Henrik Enquist, rubato 0.16.2, MIT OR Apache-2.0.

use rubato::{FftFixedIn, Resampler};

const OUT_HZ: usize = 16_000;
const CHUNK: usize = 1024;

pub fn to_16k(input: &[f32], from_hz: u32) -> Result<Vec<f32>, String> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    if from_hz == OUT_HZ as u32 {
        return Ok(input.to_vec());
    }
    if from_hz == 0 {
        return Err("model sample rate is 0".to_string());
    }
    let mut resampler = FftFixedIn::<f32>::new(from_hz as usize, OUT_HZ, CHUNK, 2, 1)
        .map_err(|err| err.to_string())?;
    let mut out = Vec::with_capacity(input.len() * OUT_HZ / from_hz as usize + CHUNK);
    let mut offset = 0;
    while offset + CHUNK <= input.len() {
        let piece = &input[offset..offset + CHUNK];
        let frames = resampler
            .process(&[piece], None)
            .map_err(|err| err.to_string())?;
        out.extend_from_slice(&frames[0]);
        offset += CHUNK;
    }
    let rest = &input[offset..];
    if !rest.is_empty() {
        let frames = resampler
            .process_partial(Some(&[rest]), None)
            .map_err(|err| err.to_string())?;
        out.extend_from_slice(&frames[0]);
    }
    let flush = resampler
        .process_partial::<&[f32]>(None, None)
        .map_err(|err| err.to_string())?;
    out.extend_from_slice(&flush[0]);
    // The FFT resampler reports a startup delay, and the last partial chunk
    // is zero-padded. Drop the delay, then keep the integer-ratio length.
    let delay = resampler.output_delay();
    if delay > 0 && delay < out.len() {
        out.drain(..delay);
    }
    let expected = (input.len() as u64).saturating_mul(OUT_HZ as u64) / u64::from(from_hz);
    if out.len() > expected as usize {
        out.truncate(expected as usize);
    }
    if out.iter().any(|sample| !sample.is_finite()) {
        return Err("resampler produced a non-finite sample".to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_is_a_copy() {
        let input = [0.25f32, -0.5, 0.0];
        let out = to_16k(&input, 16_000).unwrap();
        assert_eq!(out, input);
    }

    #[test]
    fn a_second_of_tone_lands_near_16k() {
        let from = 22_050usize;
        let mut input = vec![0f32; from];
        for (index, sample) in input.iter_mut().enumerate() {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * (index as f32) / from as f32;
            *sample = 0.5 * phase.sin();
        }
        let out = to_16k(&input, from as u32).unwrap();
        let expected = from * 16_000 / 22_050;
        assert_eq!(out.len(), expected, "len {}", out.len());
        let mean_sq: f32 = out.iter().map(|sample| sample * sample).sum::<f32>() / out.len() as f32;
        assert!(mean_sq.sqrt() > 0.2, "rms {}", mean_sq.sqrt());
    }
}
