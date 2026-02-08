//! AAC Audio Encoder
//!
//! Uses fdk-aac to encode audio samples for streaming to Chromecast.

use fdk_aac::enc::{Encoder, EncoderParams, BitRate, ChannelMode};

/// Sample rate for audio encoding (matches Game Boy APU output)
const SAMPLE_RATE: u32 = 44100;

/// Bitrate for AAC encoding
const BITRATE: u32 = 128_000;

/// Samples per AAC frame (1024 for AAC-LC)
const SAMPLES_PER_FRAME: usize = 1024;

/// Audio encoder for AAC streaming
pub struct AudioEncoder {
    encoder: Encoder,
    /// Buffer for accumulating samples until we have enough for a frame
    sample_buffer: Vec<i16>,
    /// Number of frames encoded
    frame_count: u64,
}

impl AudioEncoder {
    /// Create a new AAC audio encoder
    ///
    /// Configured for 44.1kHz stereo @ 128kbps
    pub fn new() -> Result<Self, String> {
        let params = EncoderParams {
            bit_rate: BitRate::Cbr(BITRATE),
            sample_rate: SAMPLE_RATE,
            channels: ChannelMode::Stereo,
            transport: fdk_aac::enc::Transport::Adts,
        };

        let encoder = Encoder::new(params)
            .map_err(|e| format!("Failed to create AAC encoder: {:?}", e))?;

        Ok(Self {
            encoder,
            sample_buffer: Vec::with_capacity(SAMPLES_PER_FRAME * 2 * 2), // 2 frames worth
            frame_count: 0,
        })
    }

    /// Encode stereo f32 samples to AAC
    ///
    /// Returns encoded AAC data, or empty vec if not enough samples accumulated yet.
    /// AAC requires 1024 samples per channel per frame.
    pub fn encode(&mut self, samples: &[(f32, f32)]) -> Result<Vec<u8>, String> {
        // Convert f32 stereo pairs to interleaved i16
        for (left, right) in samples {
            self.sample_buffer.push((*left * 32767.0).clamp(-32768.0, 32767.0) as i16);
            self.sample_buffer.push((*right * 32767.0).clamp(-32768.0, 32767.0) as i16);
        }

        // Need 2048 samples (1024 per channel, interleaved) for one AAC frame
        let samples_needed = SAMPLES_PER_FRAME * 2;
        if self.sample_buffer.len() < samples_needed {
            return Ok(Vec::new());
        }

        // Encode one frame
        let frame_samples: Vec<i16> = self.sample_buffer.drain(..samples_needed).collect();

        let mut output = vec![0u8; 2048]; // Max AAC frame size

        match self.encoder.encode(&frame_samples, &mut output) {
            Ok(info) => {
                self.frame_count += 1;
                output.truncate(info.output_size);
                Ok(output)
            }
            Err(e) => {
                Err(format!("AAC encode error: {:?}", e))
            }
        }
    }

    /// Flush any remaining samples (with padding if needed)
    #[allow(dead_code)]
    pub fn flush(&mut self) -> Result<Vec<u8>, String> {
        let samples_needed = SAMPLES_PER_FRAME * 2;

        if self.sample_buffer.is_empty() {
            return Ok(Vec::new());
        }

        // Pad with silence if needed
        while self.sample_buffer.len() < samples_needed {
            self.sample_buffer.push(0);
        }

        let frame_samples: Vec<i16> = self.sample_buffer.drain(..samples_needed).collect();

        let mut output = vec![0u8; 2048];

        match self.encoder.encode(&frame_samples, &mut output) {
            Ok(info) => {
                self.frame_count += 1;
                output.truncate(info.output_size);
                Ok(output)
            }
            Err(e) => {
                Err(format!("AAC encode error: {:?}", e))
            }
        }
    }

    /// Get the number of frames encoded
    #[allow(dead_code)]
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Get the number of samples currently buffered
    #[allow(dead_code)]
    pub fn buffered_samples(&self) -> usize {
        self.sample_buffer.len() / 2
    }

    /// Clear the sample buffer (e.g., on seek or discontinuity)
    #[allow(dead_code)]
    pub fn clear_buffer(&mut self) {
        self.sample_buffer.clear();
    }
}

/// ADTS header for AAC frames (needed for some playback scenarios)
#[allow(dead_code)]
pub fn create_adts_header(aac_frame_length: usize) -> [u8; 7] {
    let frame_length = aac_frame_length + 7; // Include header length

    [
        0xFF, // Sync word high
        0xF1, // Sync word low + MPEG-4 + Layer 0 + No CRC
        0x50, // AAC-LC + 44.1kHz sample rate index (4) + private bit
        0x80 | ((frame_length >> 11) & 0x03) as u8, // Channel config (2) + frame length high
        ((frame_length >> 3) & 0xFF) as u8, // Frame length mid
        (((frame_length & 0x07) << 5) | 0x1F) as u8, // Frame length low + buffer fullness high
        0xFC, // Buffer fullness low + number of frames
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adts_header() {
        let header = create_adts_header(100);
        assert_eq!(header[0], 0xFF);
        assert_eq!(header[1], 0xF1);
    }

    #[test]
    fn test_encoder_buffering() {
        match AudioEncoder::new() {
            Ok(mut encoder) => {
                // Test that encoder buffers until it has enough samples
                let samples: Vec<(f32, f32)> = (0..100).map(|i| {
                    let t = i as f32 / 44100.0;
                    (t.sin(), t.cos())
                }).collect();

                let result = encoder.encode(&samples).unwrap();
                // Should be empty since we don't have 1024 samples yet
                assert!(result.is_empty());
                assert_eq!(encoder.buffered_samples(), 100);
            }
            Err(e) => {
                // fdk-aac not available, skip test
                eprintln!("Audio encoder not available: {}", e);
            }
        }
    }
}
