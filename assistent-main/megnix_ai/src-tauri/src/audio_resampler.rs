use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

pub struct AudioResampler {
    resampler: SincFixedIn<f32>,
    chunk_size: usize,
}

impl AudioResampler {
    pub fn new(
        input_sample_rate: usize,
        output_sample_rate: usize,
        chunk_size: usize,
    ) -> Result<Self, String> {
        let params = SincInterpolationParameters {
            sinc_len: 64,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 128,
            window: WindowFunction::BlackmanHarris2,
        };
        let resampler = SincFixedIn::<f32>::new(
            output_sample_rate as f64 / input_sample_rate as f64,
            2.0,
            params,
            chunk_size,
            1,
        )
        .map_err(|e| format!("Failed to create resampler: {}", e))?;

        Ok(Self {
            resampler,
            chunk_size,
        })
    }

    pub fn resample(&mut self, input: &[f32]) -> Result<Vec<f32>, String> {
        if input.len() != self.chunk_size {
            return Err(format!(
                "Input buffer size mismatch. Expected {}, got {}",
                self.chunk_size,
                input.len()
            ));
        }

        let output = self
            .resampler
            .process(&[input], None)
            .map_err(|e| format!("Resampling failed: {}", e))?;

        Ok(output[0].clone())
    }
}
