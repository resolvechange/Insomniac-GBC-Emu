//! Frame Scaler
//!
//! Scales the GBC framebuffer (160x144) to a larger resolution (640x576)
//! using nearest-neighbor interpolation for crisp pixel art.

/// Source width (GBC native resolution)
const SRC_W: usize = 160;
/// Source height (GBC native resolution)
const SRC_H: usize = 144;
/// Destination width (4x scaled)
pub const DST_W: usize = 640;
/// Destination height (4x scaled)
pub const DST_H: usize = 576;
/// Scale factor
const SCALE: usize = 4;

/// Scale 160x144 RGB888 to 640x576 using nearest-neighbor interpolation
///
/// This preserves the crisp pixel art look of Game Boy games.
pub fn scale_4x(src: &[u8]) -> Vec<u8> {
    debug_assert_eq!(src.len(), SRC_W * SRC_H * 3, "Invalid source buffer size");

    let mut dst = vec![0u8; DST_W * DST_H * 3];

    for y in 0..DST_H {
        for x in 0..DST_W {
            let src_x = x / SCALE;
            let src_y = y / SCALE;
            let src_idx = (src_y * SRC_W + src_x) * 3;
            let dst_idx = (y * DST_W + x) * 3;
            dst[dst_idx..dst_idx + 3].copy_from_slice(&src[src_idx..src_idx + 3]);
        }
    }

    dst
}

/// Scale with a custom factor (for testing different resolutions)
#[allow(dead_code)]
pub fn scale_nx(src: &[u8], scale: usize) -> Vec<u8> {
    let dst_w = SRC_W * scale;
    let dst_h = SRC_H * scale;
    let mut dst = vec![0u8; dst_w * dst_h * 3];

    for y in 0..dst_h {
        for x in 0..dst_w {
            let src_x = x / scale;
            let src_y = y / scale;
            let src_idx = (src_y * SRC_W + src_x) * 3;
            let dst_idx = (y * dst_w + x) * 3;
            dst[dst_idx..dst_idx + 3].copy_from_slice(&src[src_idx..src_idx + 3]);
        }
    }

    dst
}

/// Convert RGB888 to YUV420 planar format (for H.264 encoding)
///
/// The output buffer layout is:
/// - Y plane: width * height bytes
/// - U plane: (width/2) * (height/2) bytes
/// - V plane: (width/2) * (height/2) bytes
pub fn rgb_to_yuv420(rgb: &[u8], width: usize, height: usize) -> Vec<u8> {
    let y_size = width * height;
    let uv_size = (width / 2) * (height / 2);
    let mut yuv = vec![0u8; y_size + uv_size * 2];

    // Convert each pixel to Y
    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 3;
            let r = rgb[idx] as f32;
            let g = rgb[idx + 1] as f32;
            let b = rgb[idx + 2] as f32;

            // BT.601 conversion
            let y_val = 16.0 + 65.481 * r / 255.0 + 128.553 * g / 255.0 + 24.966 * b / 255.0;
            yuv[y * width + x] = y_val.clamp(0.0, 255.0) as u8;
        }
    }

    // Subsample for U and V (2x2 blocks)
    for y in 0..(height / 2) {
        for x in 0..(width / 2) {
            let idx00 = ((y * 2) * width + (x * 2)) * 3;
            let idx01 = ((y * 2) * width + (x * 2 + 1)) * 3;
            let idx10 = ((y * 2 + 1) * width + (x * 2)) * 3;
            let idx11 = ((y * 2 + 1) * width + (x * 2 + 1)) * 3;

            // Average the 2x2 block
            let r = (rgb[idx00] as f32 + rgb[idx01] as f32 +
                     rgb[idx10] as f32 + rgb[idx11] as f32) / 4.0;
            let g = (rgb[idx00 + 1] as f32 + rgb[idx01 + 1] as f32 +
                     rgb[idx10 + 1] as f32 + rgb[idx11 + 1] as f32) / 4.0;
            let b = (rgb[idx00 + 2] as f32 + rgb[idx01 + 2] as f32 +
                     rgb[idx10 + 2] as f32 + rgb[idx11 + 2] as f32) / 4.0;

            // BT.601 conversion for U and V
            let u_val = 128.0 - 37.797 * r / 255.0 - 74.203 * g / 255.0 + 112.0 * b / 255.0;
            let v_val = 128.0 + 112.0 * r / 255.0 - 93.786 * g / 255.0 - 18.214 * b / 255.0;

            yuv[y_size + y * (width / 2) + x] = u_val.clamp(0.0, 255.0) as u8;
            yuv[y_size + uv_size + y * (width / 2) + x] = v_val.clamp(0.0, 255.0) as u8;
        }
    }

    yuv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scale_4x_dimensions() {
        let src = vec![0u8; SRC_W * SRC_H * 3];
        let dst = scale_4x(&src);
        assert_eq!(dst.len(), DST_W * DST_H * 3);
    }

    #[test]
    fn test_scale_preserves_pixel() {
        // Create a simple pattern: red pixel at (0,0)
        let mut src = vec![0u8; SRC_W * SRC_H * 3];
        src[0] = 255; // R
        src[1] = 0;   // G
        src[2] = 0;   // B

        let dst = scale_4x(&src);

        // All 16 pixels in the 4x4 block should be red
        for y in 0..4 {
            for x in 0..4 {
                let idx = (y * DST_W + x) * 3;
                assert_eq!(dst[idx], 255, "Red channel at ({}, {})", x, y);
                assert_eq!(dst[idx + 1], 0, "Green channel at ({}, {})", x, y);
                assert_eq!(dst[idx + 2], 0, "Blue channel at ({}, {})", x, y);
            }
        }
    }

    #[test]
    fn test_rgb_to_yuv420_dimensions() {
        let rgb = vec![128u8; 4 * 4 * 3]; // 4x4 image
        let yuv = rgb_to_yuv420(&rgb, 4, 4);
        // Y: 4*4 = 16, U: 2*2 = 4, V: 2*2 = 4 = 24 total
        assert_eq!(yuv.len(), 24);
    }
}
