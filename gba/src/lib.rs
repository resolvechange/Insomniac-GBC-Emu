//! GBA emulator wrapper implementing the EmulatorCore trait.

use emu_shared::{Button, EmulatorCore, GameType};

/// Embedded open-source GBA BIOS replacement (Normmatt).
static NORMATT_BIOS: &[u8] = include_bytes!("../core/benches/roms/normatt_gba_bios.bin");
use ringbuf::traits::*;
use rustboyadvance_core::{
    cartridge::GamepakBuilder,
    gpu::{DISPLAY_HEIGHT, DISPLAY_WIDTH},
    keypad::Keys,
    sound::interface::{AudioInterface, StereoSample},
    GameBoyAdvance,
};

// Re-export GBA link types for consumers
pub use rustboyadvance_core;
pub use rustboyadvance_core::sio::{GbaLinkAdapter, GbaLinkData, NoGbaLink};

// Import the trait locally for use in this module
use rustboyadvance_core::sio::GbaLinkAdapter as LinkAdapter;

/// GBA screen dimensions
pub const SCREEN_WIDTH: usize = DISPLAY_WIDTH;
pub const SCREEN_HEIGHT: usize = DISPLAY_HEIGHT;

/// Audio interface that collects samples for the EmulatorCore trait.
struct CollectingAudioInterface {
    producer: ringbuf::HeapProd<(f32, f32)>,
    sample_rate: i32,
}

impl AudioInterface for CollectingAudioInterface {
    fn get_sample_rate(&self) -> i32 {
        self.sample_rate
    }

    fn push_sample(&mut self, sample: &StereoSample<i16>) {
        // Convert i16 samples to f32 (-1.0 to 1.0 range)
        let left = sample[0] as f32 / 32768.0;
        let right = sample[1] as f32 / 32768.0;
        let _ = self.producer.try_push((left, right));
    }
}

/// GBA Emulator wrapper implementing EmulatorCore trait.
pub struct GbaEmulator {
    gba: Option<GameBoyAdvance>,
    /// RGB888 framebuffer for EmulatorCore trait
    framebuffer: Vec<u8>,
    /// Audio sample consumer
    audio_consumer: ringbuf::HeapCons<(f32, f32)>,
    /// ROM data for save state restoration
    rom_data: Vec<u8>,
    /// Sample rate
    sample_rate: u32,
}

impl GbaEmulator {
    /// Create a new GBA emulator instance.
    pub fn new() -> Self {
        // Create audio ring buffer
        let rb = ringbuf::HeapRb::<(f32, f32)>::new(8192);
        let (_, consumer) = rb.split();

        Self {
            gba: None,
            framebuffer: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 3],
            audio_consumer: consumer,
            rom_data: Vec::new(),
            sample_rate: 44100,
        }
    }

    /// Convert the GBA u32 framebuffer to RGB888.
    fn update_framebuffer(&mut self) {
        if let Some(ref gba) = self.gba {
            let fb = gba.get_frame_buffer();
            for (i, pixel) in fb.iter().enumerate() {
                let r = ((*pixel >> 16) & 0xFF) as u8;
                let g = ((*pixel >> 8) & 0xFF) as u8;
                let b = (*pixel & 0xFF) as u8;
                self.framebuffer[i * 3] = r;
                self.framebuffer[i * 3 + 1] = g;
                self.framebuffer[i * 3 + 2] = b;
            }
        }
    }

    /// Map shared Button to GBA Keys.
    fn button_to_key(button: Button) -> Option<Keys> {
        match button {
            Button::A => Some(Keys::ButtonA),
            Button::B => Some(Keys::ButtonB),
            Button::Select => Some(Keys::Select),
            Button::Start => Some(Keys::Start),
            Button::Right => Some(Keys::Right),
            Button::Left => Some(Keys::Left),
            Button::Up => Some(Keys::Up),
            Button::Down => Some(Keys::Down),
            Button::L => Some(Keys::ButtonL),
            Button::R => Some(Keys::ButtonR),
        }
    }

    /// Run one frame of emulation with link cable support.
    ///
    /// This method ticks the SIO with the provided link adapter for network
    /// multiplayer functionality.
    pub fn run_frame_with_link<L: LinkAdapter>(&mut self, link: &mut L) {
        if let Some(ref mut gba) = self.gba {
            // Run the frame, ticking SIO periodically
            // We tick SIO at the start and after the frame completes
            // More granular ticking can be added if needed for timing-sensitive games

            // Check for pending transfers before frame
            gba.get_sio_mut().check_pending_transfer(link);

            // Run the frame
            gba.frame();

            // Tick SIO after frame (process any pending transfers)
            let cycles = 1; // Simplified - actual cycle count would come from frame timing
            let _ = gba.get_sio_mut().tick(cycles, link);

            self.update_framebuffer();
        }
    }

    /// Get the game title from the cartridge header.
    pub fn game_title(&self) -> Option<String> {
        self.gba.as_ref().map(|gba| gba.get_game_title())
    }

    /// Get the game code from the cartridge header.
    pub fn game_code(&self) -> Option<String> {
        self.gba.as_ref().map(|gba| gba.get_game_code())
    }

    /// Calculate a hash of the ROM for link cable compatibility checking.
    pub fn game_hash(&self) -> u32 {
        if self.rom_data.len() < 0xBE {
            return 0;
        }

        // Use game code + header checksum as hash (similar to GBC global_checksum)
        let mut hash: u32 = 0;

        // Include game code bytes (0xAC-0xAF)
        for &byte in &self.rom_data[0xAC..0xB0] {
            hash = hash.wrapping_mul(31).wrapping_add(byte as u32);
        }

        // Include header checksum byte (0xBD)
        hash = hash.wrapping_mul(31).wrapping_add(self.rom_data[0xBD] as u32);

        hash
    }
}

impl Default for GbaEmulator {
    fn default() -> Self {
        Self::new()
    }
}

impl EmulatorCore for GbaEmulator {
    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String> {
        // Store ROM data for save state restoration
        self.rom_data = rom.to_vec();

        // Create cartridge from ROM bytes
        let cartridge = GamepakBuilder::new()
            .buffer(rom)
            .without_backup_to_file()
            .build()
            .map_err(|e| format!("Failed to load ROM: {:?}", e))?;

        // Create audio interface
        let rb = ringbuf::HeapRb::<(f32, f32)>::new(8192);
        let (producer, consumer) = rb.split();
        self.audio_consumer = consumer;

        let audio: Box<dyn AudioInterface> = Box::new(CollectingAudioInterface {
            producer,
            sample_rate: self.sample_rate as i32,
        });

        // Use embedded open-source BIOS (Normmatt)
        let bios = NORMATT_BIOS.to_vec().into_boxed_slice();

        // Create GBA instance
        let mut gba = GameBoyAdvance::new(bios, cartridge, audio);

        // Skip BIOS intro sequence
        gba.skip_bios();

        self.gba = Some(gba);
        Ok(())
    }

    fn run_frame(&mut self) {
        if let Some(ref mut gba) = self.gba {
            gba.frame();
            self.update_framebuffer();
        }
    }

    fn framebuffer(&self) -> &[u8] {
        &self.framebuffer
    }

    fn screen_width(&self) -> u32 {
        SCREEN_WIDTH as u32
    }

    fn screen_height(&self) -> u32 {
        SCREEN_HEIGHT as u32
    }

    fn drain_audio_samples(&mut self) -> Vec<(f32, f32)> {
        let mut samples = Vec::new();
        while let Some(sample) = self.audio_consumer.try_pop() {
            samples.push(sample);
        }
        samples
    }

    fn press_button(&mut self, button: Button) {
        if let Some(ref mut gba) = self.gba {
            if let Some(key) = Self::button_to_key(button) {
                let keyinput = gba.get_key_state_mut();
                // Keys are active-low (0 = pressed, 1 = released)
                *keyinput &= !(1 << (key as u16));
            }
        }
    }

    fn release_button(&mut self, button: Button) {
        if let Some(ref mut gba) = self.gba {
            if let Some(key) = Self::button_to_key(button) {
                let keyinput = gba.get_key_state_mut();
                // Keys are active-low (0 = pressed, 1 = released)
                *keyinput |= 1 << (key as u16);
            }
        }
    }

    fn save_state(&self) -> Result<Vec<u8>, String> {
        if let Some(ref gba) = self.gba {
            gba.save_state().map_err(|e| format!("{:?}", e))
        } else {
            Err("No ROM loaded".to_string())
        }
    }

    fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        if self.rom_data.is_empty() {
            return Err("No ROM loaded".to_string());
        }

        // Create audio interface
        let rb = ringbuf::HeapRb::<(f32, f32)>::new(8192);
        let (producer, consumer) = rb.split();
        self.audio_consumer = consumer;

        let audio: Box<dyn AudioInterface> = Box::new(CollectingAudioInterface {
            producer,
            sample_rate: self.sample_rate as i32,
        });

        // Use embedded open-source BIOS (Normmatt)
        let bios = NORMATT_BIOS.to_vec().into_boxed_slice();
        let rom = self.rom_data.clone().into_boxed_slice();

        let gba = GameBoyAdvance::from_saved_state(data, bios, rom, audio)
            .map_err(|e| format!("{:?}", e))?;

        self.gba = Some(gba);
        self.update_framebuffer();
        Ok(())
    }

    fn get_save_data(&self) -> Option<Vec<u8>> {
        // TODO: Implement backup media extraction
        // For now, return None as rustboyadvance-ng handles saves differently
        None
    }

    fn load_save_data(&mut self, _data: &[u8]) {
        // TODO: Implement backup media loading
    }

    fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate;
        // If GBA is already loaded, we'd need to recreate the audio interface
        // For now, this only affects future loads
    }

    fn game_type(&self) -> GameType {
        GameType::GameBoyAdvance
    }
}

// Implement Send for thread safety
unsafe impl Send for GbaEmulator {}
