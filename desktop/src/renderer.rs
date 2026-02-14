use egui::{ColorImage, TextureHandle, TextureOptions};

pub struct EmuRenderer {
    pub texture: Option<TextureHandle>,
    current_width: u32,
    current_height: u32,
}

impl EmuRenderer {
    pub fn new() -> Self {
        Self {
            texture: None,
            current_width: 0,
            current_height: 0,
        }
    }

    /// Update texture with dynamic screen size.
    pub fn update_texture_with_size(&mut self, ctx: &egui::Context, framebuffer: &[u8], width: u32, height: u32) {
        let w = width as usize;
        let h = height as usize;

        let mut pixels = vec![egui::Color32::BLACK; w * h];
        for i in 0..(w * h) {
            let idx = i * 3;
            if idx + 2 < framebuffer.len() {
                pixels[i] = egui::Color32::from_rgb(
                    framebuffer[idx],
                    framebuffer[idx + 1],
                    framebuffer[idx + 2],
                );
            }
        }

        let image = ColorImage {
            size: [w, h],
            pixels,
        };

        // If dimensions changed, recreate the texture
        if self.current_width != width || self.current_height != height {
            self.texture = Some(ctx.load_texture("emu_screen", image, TextureOptions::NEAREST));
            self.current_width = width;
            self.current_height = height;
        } else {
            match &mut self.texture {
                Some(tex) => tex.set(image, TextureOptions::NEAREST),
                None => {
                    self.texture = Some(ctx.load_texture("emu_screen", image, TextureOptions::NEAREST));
                }
            }
        }
    }

    /// Update texture with fixed GBC dimensions (for backwards compatibility).
    #[allow(dead_code)]
    pub fn update_texture(&mut self, ctx: &egui::Context, framebuffer: &[u8]) {
        self.update_texture_with_size(ctx, framebuffer, gbc_core::SCREEN_WIDTH as u32, gbc_core::SCREEN_HEIGHT as u32);
    }
}
