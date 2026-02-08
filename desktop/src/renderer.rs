use egui::{ColorImage, TextureHandle, TextureOptions};
use gbc_core::{SCREEN_WIDTH, SCREEN_HEIGHT};

pub struct EmuRenderer {
    pub texture: Option<TextureHandle>,
}

impl EmuRenderer {
    pub fn new() -> Self {
        Self { texture: None }
    }

    pub fn update_texture(&mut self, ctx: &egui::Context, framebuffer: &[u8]) {
        let mut pixels = vec![egui::Color32::BLACK; SCREEN_WIDTH * SCREEN_HEIGHT];
        for i in 0..(SCREEN_WIDTH * SCREEN_HEIGHT) {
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
            size: [SCREEN_WIDTH, SCREEN_HEIGHT],
            pixels,
        };

        match &mut self.texture {
            Some(tex) => tex.set(image, TextureOptions::NEAREST),
            None => {
                self.texture = Some(ctx.load_texture("emu_screen", image, TextureOptions::NEAREST));
            }
        }
    }
}
