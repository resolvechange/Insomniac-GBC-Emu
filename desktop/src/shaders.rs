use gbc_core::{SCREEN_WIDTH, SCREEN_HEIGHT};

/// Apply LCD grid overlay effect to framebuffer
#[allow(dead_code)]
pub fn lcd_grid(fb: &[u8]) -> Vec<u8> {
    let w = SCREEN_WIDTH;
    let h = SCREEN_HEIGHT;
    let scale = 3;
    let out_w = w * scale;
    let out_h = h * scale;
    let mut out = vec![0u8; out_w * out_h * 3];

    for y in 0..h {
        for x in 0..w {
            let src = (y * w + x) * 3;
            let r = fb[src] as f32;
            let g = fb[src + 1] as f32;
            let b = fb[src + 2] as f32;

            for sy in 0..scale {
                for sx in 0..scale {
                    let ox = x * scale + sx;
                    let oy = y * scale + sy;
                    let dst = (oy * out_w + ox) * 3;

                    // Darken grid lines
                    let dim = if sx == scale - 1 || sy == scale - 1 { 0.6 } else { 1.0 };
                    out[dst] = (r * dim) as u8;
                    out[dst + 1] = (g * dim) as u8;
                    out[dst + 2] = (b * dim) as u8;
                }
            }
        }
    }
    out
}

/// GBC color correction matrix (approximate)
#[allow(dead_code)]
pub fn color_correct(fb: &mut [u8]) {
    for i in (0..fb.len()).step_by(3) {
        let r = fb[i] as f32 / 255.0;
        let g = fb[i + 1] as f32 / 255.0;
        let b = fb[i + 2] as f32 / 255.0;

        // Simple GBC LCD color correction
        let cr = (r * 0.87 + g * 0.18 + b * -0.05).clamp(0.0, 1.0);
        let cg = (r * -0.05 + g * 0.87 + b * 0.18).clamp(0.0, 1.0);
        let cb = (r * 0.18 + g * -0.05 + b * 0.87).clamp(0.0, 1.0);

        fb[i] = (cr * 255.0) as u8;
        fb[i + 1] = (cg * 255.0) as u8;
        fb[i + 2] = (cb * 255.0) as u8;
    }
}
