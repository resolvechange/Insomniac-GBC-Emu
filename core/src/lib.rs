pub mod cpu;
pub mod memory;
pub mod ppu;
pub mod apu;
pub mod input;
pub mod cartridge;
pub mod serial;
pub mod patcher;
pub mod link;
pub mod library;

use serde::{Deserialize, Serialize};
use cpu::Cpu;
use memory::MemoryBus;
use ppu::Ppu;
use input::Joypad;
use serial::Serial;
use cartridge::{Cartridge, CgbFlag};
use link::LinkAdapter;

pub const SCREEN_WIDTH: usize = ppu::renderer::SCREEN_WIDTH;
pub const SCREEN_HEIGHT: usize = ppu::renderer::SCREEN_HEIGHT;
pub const CYCLES_PER_FRAME: u32 = 70224; // 154 scanlines * 456 dots

/// The main emulator state
#[derive(Serialize, Deserialize)]
pub struct Emulator {
    pub cpu: Cpu,
    pub bus: MemoryBus,
    pub ppu: Ppu,
    pub joypad: Joypad,
    pub serial: Serial,
    pub cartridge: Option<Cartridge>,
    pub is_cgb: bool,
    pub total_cycles: u64,
}

impl Emulator {
    pub fn new() -> Self {
        Self {
            cpu: Cpu::new(),
            bus: MemoryBus::new(),
            ppu: Ppu::new(true),
            joypad: Joypad::new(),
            serial: Serial::new(),
            cartridge: None,
            is_cgb: true,
            total_cycles: 0,
        }
    }

    pub fn load_rom(&mut self, rom_data: Vec<u8>) -> Result<(), String> {
        let cart = Cartridge::from_bytes(rom_data)?;
        self.is_cgb = cart.header.cgb_flag != CgbFlag::DmgOnly;
        self.ppu = Ppu::new(self.is_cgb);

        let mbc = memory::mbc::create_mbc(&cart);
        self.bus.set_mbc(mbc);
        self.cartridge = Some(cart);

        // Reset CPU to post-boot state
        self.cpu = Cpu::new();
        if !self.is_cgb {
            self.cpu.regs.a = 0x01; // DMG
        }

        Ok(())
    }

    /// Load battery save (external RAM)
    pub fn load_save(&mut self, data: &[u8]) {
        if let Some(ref mut mbc) = self.bus.mbc {
            mbc.load_ram(data);
        }
    }

    /// Get battery save data
    pub fn save_data(&self) -> Option<Vec<u8>> {
        self.bus.mbc.as_ref().and_then(|mbc| {
            if mbc.has_battery() {
                Some(mbc.get_ram().to_vec())
            } else {
                None
            }
        })
    }

    /// Run one CPU step (one instruction), ticking all subsystems
    pub fn step(&mut self) -> u32 {
        // Handle interrupts first
        let int_cycles = self.cpu.handle_interrupts(&mut self.bus);
        if int_cycles > 0 {
            self.tick_subsystems(int_cycles);
            return int_cycles;
        }

        let cycles = self.cpu.step(&mut self.bus);
        self.tick_subsystems(cycles);
        cycles
    }

    /// Run one CPU step with network link support
    pub fn step_with_link<L: LinkAdapter>(&mut self, link: &mut L) -> u32 {
        // Handle interrupts first
        let int_cycles = self.cpu.handle_interrupts(&mut self.bus);
        if int_cycles > 0 {
            self.tick_subsystems_with_link(int_cycles, link);
            return int_cycles;
        }

        let cycles = self.cpu.step(&mut self.bus);
        self.tick_subsystems_with_link(cycles, link);
        cycles
    }

    /// Run for one full frame (~70224 T-cycles)
    pub fn run_frame(&mut self) {
        let mut frame_cycles = 0u32;
        while frame_cycles < CYCLES_PER_FRAME {
            frame_cycles += self.step();
        }
    }

    /// Run for one full frame with network link support
    pub fn run_frame_with_link<L: LinkAdapter>(&mut self, link: &mut L) {
        let mut frame_cycles = 0u32;
        while frame_cycles < CYCLES_PER_FRAME {
            frame_cycles += self.step_with_link(link);
        }
    }

    /// Tick timer, PPU, APU, serial, OAM DMA
    fn tick_subsystems(&mut self, cycles: u32) {
        let effective_cycles = if self.bus.io.double_speed { cycles / 2 } else { cycles };

        // Timer
        self.tick_timer(cycles);

        // PPU runs at normal speed regardless of double-speed
        self.ppu.tick(&mut self.bus, effective_cycles);

        // APU
        self.bus.apu.tick(effective_cycles);

        // OAM DMA
        for _ in 0..(cycles / 4) {
            self.bus.tick_oam_dma();
        }

        // Serial
        if self.serial.tick(&mut self.bus.io, cycles) {
            self.bus.io.if_reg |= 0x08; // serial interrupt
        }

        // Joypad
        if self.joypad.update_io(&mut self.bus.io) {
            self.bus.io.if_reg |= 0x10; // joypad interrupt
        }

        self.total_cycles += cycles as u64;
    }

    /// Tick subsystems with network link support
    fn tick_subsystems_with_link<L: LinkAdapter>(&mut self, cycles: u32, link: &mut L) {
        let effective_cycles = if self.bus.io.double_speed { cycles / 2 } else { cycles };

        // Timer
        self.tick_timer(cycles);

        // PPU runs at normal speed regardless of double-speed
        self.ppu.tick(&mut self.bus, effective_cycles);

        // APU
        self.bus.apu.tick(effective_cycles);

        // OAM DMA
        for _ in 0..(cycles / 4) {
            self.bus.tick_oam_dma();
        }

        // Serial with network support
        if self.serial.tick_with_link(&mut self.bus.io, cycles, link) {
            self.bus.io.if_reg |= 0x08; // serial interrupt
        }

        // Joypad
        if self.joypad.update_io(&mut self.bus.io) {
            self.bus.io.if_reg |= 0x10; // joypad interrupt
        }

        self.total_cycles += cycles as u64;
    }

    fn tick_timer(&mut self, cycles: u32) {
        for _ in 0..cycles {
            let old_div = self.bus.io.div_counter;
            self.bus.io.div_counter = self.bus.io.div_counter.wrapping_add(1);

            if self.bus.io.tima_overflow {
                self.bus.io.tima_overflow = false;
                self.bus.io.tima_reload_cycle = true;
                self.bus.io.tima = self.bus.io.tma;
                self.bus.io.if_reg |= 0x04; // timer interrupt
            } else {
                self.bus.io.tima_reload_cycle = false;
            }

            if self.bus.io.timer_enabled() {
                let bit_pos = self.bus.io.timer_bit_pos();
                let old_bit = (old_div >> bit_pos) & 1;
                let new_bit = (self.bus.io.div_counter >> bit_pos) & 1;
                // Falling edge detection
                if old_bit == 1 && new_bit == 0 {
                    let (new_tima, overflow) = self.bus.io.tima.overflowing_add(1);
                    self.bus.io.tima = new_tima;
                    if overflow {
                        self.bus.io.tima_overflow = true;
                    }
                }
            }
        }
    }

    /// Get the current framebuffer (RGB888, 160x144)
    pub fn framebuffer(&self) -> &[u8] {
        &self.ppu.framebuffer
    }

    /// Check if a new frame is ready
    pub fn frame_ready(&mut self) -> bool {
        self.ppu.take_frame()
    }

    /// Get audio samples and clear buffer
    pub fn drain_audio_samples(&mut self) -> Vec<(f32, f32)> {
        self.bus.apu.mixer.drain_samples()
    }

    /// Press a button
    pub fn press_button(&mut self, button: input::Button) {
        self.joypad.press(button);
    }

    /// Release a button
    pub fn release_button(&mut self, button: input::Button) {
        self.joypad.release(button);
    }
}
