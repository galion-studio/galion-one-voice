//! 16 kHz <-> 24 kHz with rubato's `FastFixedIn` (cubic).
//! FARGAN and the nonverbal mouth are 16 kHz. Goldfinch emits 24 kHz.
//! Piper voices are often 22050 Hz, which this pair does not accept.
//!
//! One call is a few samples short of `len * out_rate / in_rate`. That is the
//! polynomial delay rubato holds, not a dropped block. On an 80 ms chunk the
//! gap is under a millisecond.

use rubato::{FastFixedIn, PolynomialDegree, Resampler};

const FROM_16_TO_24: f64 = 24_000.0 / 16_000.0;
const FROM_24_TO_16: f64 = 16_000.0 / 24_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResampleError {
    Empty,
    Construct,
    Process,
}

fn convert(input: &[f32], ratio: f64) -> Result<Vec<f32>, ResampleError> {
    if input.is_empty() {
        return Err(ResampleError::Empty);
    }
    let mut resampler =
        FastFixedIn::<f32>::new(ratio, 1.0, PolynomialDegree::Cubic, input.len(), 1)
            .map_err(|_| ResampleError::Construct)?;
    let mut output = vec![vec![0.0; resampler.output_frames_max()]];
    let (_used, written) = resampler
        .process_into_buffer(&[input], &mut output, None)
        .map_err(|_| ResampleError::Process)?;
    output[0].truncate(written);
    Ok(output.into_iter().next().unwrap_or_default())
}

pub fn resample_16_to_24(input: &[f32]) -> Result<Vec<f32>, ResampleError> {
    convert(input, FROM_16_TO_24)
}

pub fn resample_24_to_16(input: &[f32]) -> Result<Vec<f32>, ResampleError> {
    convert(input, FROM_24_TO_16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eighty_ms_maps_near_the_rate_ratio() {
        let chunk = vec![0.2; 1280];
        let up = resample_16_to_24(&chunk).unwrap();
        let expect = 1280.0 * 1.5;
        let err = (up.len() as f64 - expect).abs();
        assert!(err < 16.0, "up {} vs {expect}", up.len());
        assert!(up.iter().any(|s| s.abs() > 0.0));
        let down = resample_24_to_16(&up).unwrap();
        let err = (down.len() as f64 - 1280.0).abs();
        assert!(err < 16.0, "down {}", down.len());
    }

    #[test]
    fn empty_input_is_an_error() {
        assert_eq!(resample_16_to_24(&[]).unwrap_err(), ResampleError::Empty);
    }
}
