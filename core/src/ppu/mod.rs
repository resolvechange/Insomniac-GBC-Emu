pub mod renderer;
pub mod palettes;

use serde::{Deserialize, Serialize};
use renderer::{SCREEN_WIDTH, SCREEN_HEIGHT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PpuMode {
    HBlank = 0,   // Mode 0
    VBlank = 1,   // Mode 1
    OamScan = 2,  // Mode 2
    Drawing = 3,  // Mode 3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ppu {
    pub mode: PpuMode,
    pub dot_counter: u32,       // dots within current scanline
    pub window_line_counter: u8, // internal window line counter
    pub frame_ready: bool,
    pub is_cgb: bool,
    #[serde(skip)]
    pub framebuffer: Vec<u8>,   // RGB888, 160*144*3 bytes
}

impl Ppu {
    pub fn new(is_cgb: bool) -> Self {
        Self {
            mode: PpuMode::OamScan,
            dot_counter: 0,
            window_line_counter: 0,
            frame_ready: false,
            is_cgb,
            framebuffer: vec![255; SCREEN_WIDTH * SCREEN_HEIGHT * 3],
        }
    }

    /// Tick the PPU by the given number of T-cycles.
    /// Updates STAT, LY, mode transitions, and renders scanlines.
    pub fn tick(&mut self, bus: &mut crate::memory::MemoryBus, cycles: u32) {
        if bus.io.lcdc & 0x80 == 0 {
            // LCD off
            return;
        }

        for _ in 0..cycles {
            self.dot_counter += 1;

            match self.mode {
                PpuMode::OamScan => {
                    if self.dot_counter >= 80 {
                        self.mode = PpuMode::Drawing;
                        self.update_stat(bus);
                    }
                }
                PpuMode::Drawing => {
                    if self.dot_counter >= 252 {
                        // Enter HBlank
                        self.mode = PpuMode::HBlank;
                        self.update_stat(bus);

                        // Render the scanline
                        renderer::render_scanline(bus, &mut self.framebuffer, bus.io.ly, self.is_cgb);

                        // HBlank DMA
                        bus.execute_hblank_dma_block();

                        // STAT mode 0 interrupt
                        if bus.io.stat & 0x08 != 0 {
                            bus.io.if_reg |= 0x02;
                        }
                    }
                }
                PpuMode::HBlank => {
                    if self.dot_counter >= 456 {
                        self.dot_counter = 0;

                        // Check window line counter BEFORE incrementing LY
                        // Window line counter increments when a window scanline was drawn
                        if bus.io.lcdc & 0x20 != 0 && bus.io.ly >= bus.io.wy {
                            self.window_line_counter += 1;
                        }

                        bus.io.ly += 1;

                        if bus.io.ly >= 144 {
                            // Enter VBlank
                            self.mode = PpuMode::VBlank;
                            self.frame_ready = true;
                            bus.io.if_reg |= 0x01; // VBlank interrupt

                            if bus.io.stat & 0x10 != 0 {
                                bus.io.if_reg |= 0x02; // STAT VBlank interrupt
                            }
                        } else {
                            self.mode = PpuMode::OamScan;
                            if bus.io.stat & 0x20 != 0 {
                                bus.io.if_reg |= 0x02;
                            }
                        }
                        self.update_stat(bus);
                        self.check_lyc(bus);
                    }
                }
                PpuMode::VBlank => {
                    if self.dot_counter >= 456 {
                        self.dot_counter = 0;
                        bus.io.ly += 1;

                        if bus.io.ly > 153 {
                            bus.io.ly = 0;
                            self.mode = PpuMode::OamScan;
                            self.window_line_counter = 0;
                            if bus.io.stat & 0x20 != 0 {
                                bus.io.if_reg |= 0x02;
                            }
                        }
                        self.update_stat(bus);
                        self.check_lyc(bus);
                    }
                }
            }
        }
    }

    fn update_stat(&self, bus: &mut crate::memory::MemoryBus) {
        let mode_bits = self.mode as u8;
        bus.io.stat = (bus.io.stat & 0xFC) | mode_bits;
    }

    fn check_lyc(&self, bus: &mut crate::memory::MemoryBus) {
        if bus.io.ly == bus.io.lyc {
            bus.io.stat |= 0x04; // coincidence flag
            if bus.io.stat & 0x40 != 0 {
                bus.io.if_reg |= 0x02; // STAT LYC interrupt
            }
        } else {
            bus.io.stat &= !0x04;
        }
    }

    pub fn take_frame(&mut self) -> bool {
        if self.frame_ready {
            self.frame_ready = false;
            true
        } else {
            false
        }
    }
}
