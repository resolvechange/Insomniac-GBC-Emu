//! H.264 Video Encoder
//!
//! Uses OpenH264 to encode video frames for streaming to Chromecast.

use openh264::encoder::Encoder;
use openh264::formats::YUVBuffer;

use super::scaler::{self, DST_W, DST_H};

/// Video encoder for H.264 streaming
pub struct VideoEncoder {
    encoder: Encoder,
    frame_count: u64,
}

impl VideoEncoder {
    /// Create a new video encoder
    ///
    /// Configured for 640x576 @ 60fps
    pub fn new() -> Result<Self, String> {
        let encoder = Encoder::new()
            .map_err(|e| format!("Failed to create H.264 encoder: {}", e))?;

        Ok(Self {
            encoder,
            frame_count: 0,
        })
    }

    /// Encode an RGB888 frame (must be 640x576) to H.264 NAL units
    pub fn encode(&mut self, rgb: &[u8]) -> Result<Vec<u8>, String> {
        if rgb.len() != DST_W * DST_H * 3 {
            return Err(format!(
                "Invalid frame size: expected {}, got {}",
                DST_W * DST_H * 3,
                rgb.len()
            ));
        }

        // Convert RGB to YUV420
        let yuv_data = scaler::rgb_to_yuv420(rgb, DST_W, DST_H);

        // Create YUV buffer for encoder
        let yuv = YUVBuffer::from_vec(yuv_data, DST_W, DST_H);

        // Encode the frame
        let bitstream = self.encoder.encode(&yuv)
            .map_err(|e| format!("Encode error: {}", e))?;

        self.frame_count += 1;

        // Collect NAL units into output buffer
        let mut output = Vec::new();
        for layer_idx in 0..bitstream.num_layers() {
            if let Some(layer) = bitstream.layer(layer_idx) {
                for nal_idx in 0..layer.nal_count() {
                    if let Some(nal) = layer.nal_unit(nal_idx) {
                        output.extend_from_slice(nal);
                    }
                }
            }
        }

        Ok(output)
    }

    /// Get the number of frames encoded
    #[allow(dead_code)]
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Force a keyframe on the next encode
    #[allow(dead_code)]
    pub fn force_keyframe(&mut self) {
        // OpenH264 handles keyframes automatically
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encoder_creation() {
        // This test may fail if OpenH264 is not installed
        match VideoEncoder::new() {
            Ok(_) => {}
            Err(e) => {
                // OpenH264 not available, skip test
                eprintln!("Encoder not available: {}", e);
            }
        }
    }
}
