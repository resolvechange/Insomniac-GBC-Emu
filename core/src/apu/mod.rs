pub mod channels;
pub mod mixer;

use serde::{Deserialize, Serialize};
use channels::{SquareChannel, WaveChannel, NoiseChannel};
use mixer::Mixer;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Apu {
    pub ch1: SquareChannel,
    pub ch2: SquareChannel,
    pub ch3: WaveChannel,
    pub ch4: NoiseChannel,
    pub mixer: Mixer,
    pub frame_sequencer_step: u8,
    pub frame_sequencer_timer: u32,
    pub enabled: bool,
}

impl Apu {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            ch1: SquareChannel::new(),
            ch2: SquareChannel::new(),
            ch3: WaveChannel::new(),
            ch4: NoiseChannel::new(),
            mixer: Mixer::new(sample_rate),
            frame_sequencer_step: 0,
            frame_sequencer_timer: 0,
            enabled: true,
        }
    }

    /// Tick the APU by the given number of T-cycles
    pub fn tick(&mut self, cycles: u32) {
        if !self.enabled { return; }

        for _ in 0..cycles {
            self.ch1.tick();
            self.ch2.tick();
            self.ch3.tick();
            self.ch4.tick();

            // Frame sequencer at 512 Hz (8192 T-cycles)
            self.frame_sequencer_timer += 1;
            if self.frame_sequencer_timer >= 8192 {
                self.frame_sequencer_timer = 0;
                self.clock_frame_sequencer();
            }

            let s1 = self.ch1.output();
            let s2 = self.ch2.output();
            let s3 = self.ch3.output();
            let s4 = self.ch4.output();
            self.mixer.mix(s1, s2, s3, s4);
        }
    }

    fn clock_frame_sequencer(&mut self) {
        match self.frame_sequencer_step {
            0 => { self.clock_length(); }
            1 => {}
            2 => { self.clock_length(); self.ch1.clock_sweep(); }
            3 => {}
            4 => { self.clock_length(); }
            5 => {}
            6 => { self.clock_length(); self.ch1.clock_sweep(); }
            7 => { self.clock_envelope(); }
            _ => {}
        }
        self.frame_sequencer_step = (self.frame_sequencer_step + 1) & 7;
    }

    fn clock_length(&mut self) {
        self.ch1.clock_length();
        self.ch2.clock_length();
        self.ch3.clock_length();
        self.ch4.clock_length();
    }

    fn clock_envelope(&mut self) {
        self.ch1.clock_envelope();
        self.ch2.clock_envelope();
        self.ch4.clock_envelope();
    }

    /// Write to APU register (addr = 0xFF10-0xFF3F)
    pub fn write_register(&mut self, addr: u16, val: u8) {
        if !self.enabled && addr != 0xFF26 && !(0xFF30..=0xFF3F).contains(&addr) {
            return;
        }

        match addr {
            // Channel 1
            0xFF10 => {
                self.ch1.sweep_period = (val >> 4) & 7;
                let new_negate = val & 0x08 != 0;
                if self.ch1.sweep_negate && !new_negate && self.ch1.sweep_negate_used {
                    self.ch1.enabled = false;
                }
                self.ch1.sweep_negate = new_negate;
                self.ch1.sweep_shift = val & 7;
            }
            0xFF11 => {
                self.ch1.duty = (val >> 6) & 3;
                self.ch1.length_counter = 64 - (val & 0x3F) as u16;
            }
            0xFF12 => {
                self.ch1.volume_init = val >> 4;
                self.ch1.envelope_add = val & 0x08 != 0;
                self.ch1.envelope_period = val & 0x07;
                self.ch1.dac_enabled = val & 0xF8 != 0;
                if !self.ch1.dac_enabled { self.ch1.enabled = false; }
            }
            0xFF13 => {
                self.ch1.frequency = (self.ch1.frequency & 0x700) | val as u16;
            }
            0xFF14 => {
                self.ch1.frequency = (self.ch1.frequency & 0xFF) | ((val as u16 & 7) << 8);
                self.ch1.length_enabled = val & 0x40 != 0;
                if val & 0x80 != 0 { self.ch1.trigger(true); }
            }

            // Channel 2
            0xFF16 => {
                self.ch2.duty = (val >> 6) & 3;
                self.ch2.length_counter = 64 - (val & 0x3F) as u16;
            }
            0xFF17 => {
                self.ch2.volume_init = val >> 4;
                self.ch2.envelope_add = val & 0x08 != 0;
                self.ch2.envelope_period = val & 0x07;
                self.ch2.dac_enabled = val & 0xF8 != 0;
                if !self.ch2.dac_enabled { self.ch2.enabled = false; }
            }
            0xFF18 => {
                self.ch2.frequency = (self.ch2.frequency & 0x700) | val as u16;
            }
            0xFF19 => {
                self.ch2.frequency = (self.ch2.frequency & 0xFF) | ((val as u16 & 7) << 8);
                self.ch2.length_enabled = val & 0x40 != 0;
                if val & 0x80 != 0 { self.ch2.trigger(false); }
            }

            // Channel 3
            0xFF1A => {
                self.ch3.dac_enabled = val & 0x80 != 0;
                if !self.ch3.dac_enabled { self.ch3.enabled = false; }
            }
            0xFF1B => {
                self.ch3.length_counter = 256 - val as u16;
            }
            0xFF1C => {
                self.ch3.volume_code = (val >> 5) & 3;
            }
            0xFF1D => {
                self.ch3.frequency = (self.ch3.frequency & 0x700) | val as u16;
            }
            0xFF1E => {
                self.ch3.frequency = (self.ch3.frequency & 0xFF) | ((val as u16 & 7) << 8);
                self.ch3.length_enabled = val & 0x40 != 0;
                if val & 0x80 != 0 { self.ch3.trigger(); }
            }
            // Wave RAM
            0xFF30..=0xFF3F => {
                self.ch3.wave_ram[(addr - 0xFF30) as usize] = val;
            }

            // Channel 4
            0xFF20 => {
                self.ch4.length_counter = 64 - (val & 0x3F) as u16;
            }
            0xFF21 => {
                self.ch4.volume_init = val >> 4;
                self.ch4.envelope_add = val & 0x08 != 0;
                self.ch4.envelope_period = val & 0x07;
                self.ch4.dac_enabled = val & 0xF8 != 0;
                if !self.ch4.dac_enabled { self.ch4.enabled = false; }
            }
            0xFF22 => {
                self.ch4.clock_shift = val >> 4;
                self.ch4.width_mode = val & 0x08 != 0;
                self.ch4.divisor_code = val & 0x07;
            }
            0xFF23 => {
                self.ch4.length_enabled = val & 0x40 != 0;
                if val & 0x80 != 0 { self.ch4.trigger(); }
            }

            // Master control
            0xFF24 => {
                self.mixer.left_volume = (val >> 4) & 7;
                self.mixer.right_volume = val & 7;
            }
            0xFF25 => {
                self.mixer.panning = val;
            }
            0xFF26 => {
                let was_enabled = self.enabled;
                self.enabled = val & 0x80 != 0;
                if was_enabled && !self.enabled {
                    // Power off: zero all registers
                    self.ch1 = SquareChannel::new();
                    self.ch2 = SquareChannel::new();
                    self.ch3.enabled = false;
                    self.ch3.dac_enabled = false;
                    self.ch4 = NoiseChannel::new();
                }
                self.mixer.master_enable = self.enabled;
            }
            _ => {}
        }
    }

    /// Read APU register
    pub fn read_register(&self, addr: u16) -> u8 {
        match addr {
            0xFF10 => {
                0x80 | (self.ch1.sweep_period << 4)
                    | if self.ch1.sweep_negate { 0x08 } else { 0 }
                    | self.ch1.sweep_shift
            }
            0xFF11 => (self.ch1.duty << 6) | 0x3F,
            0xFF12 => {
                (self.ch1.volume_init << 4)
                    | if self.ch1.envelope_add { 0x08 } else { 0 }
                    | self.ch1.envelope_period
            }
            0xFF13 => 0xFF, // write-only
            0xFF14 => if self.ch1.length_enabled { 0xFF } else { 0xBF },
            0xFF16 => (self.ch2.duty << 6) | 0x3F,
            0xFF17 => {
                (self.ch2.volume_init << 4)
                    | if self.ch2.envelope_add { 0x08 } else { 0 }
                    | self.ch2.envelope_period
            }
            0xFF18 => 0xFF,
            0xFF19 => if self.ch2.length_enabled { 0xFF } else { 0xBF },
            0xFF1A => if self.ch3.dac_enabled { 0xFF } else { 0x7F },
            0xFF1B => 0xFF,
            0xFF1C => (self.ch3.volume_code << 5) | 0x9F,
            0xFF1D => 0xFF,
            0xFF1E => if self.ch3.length_enabled { 0xFF } else { 0xBF },
            0xFF20 => 0xFF,
            0xFF21 => {
                (self.ch4.volume_init << 4)
                    | if self.ch4.envelope_add { 0x08 } else { 0 }
                    | self.ch4.envelope_period
            }
            0xFF22 => {
                (self.ch4.clock_shift << 4)
                    | if self.ch4.width_mode { 0x08 } else { 0 }
                    | self.ch4.divisor_code
            }
            0xFF23 => if self.ch4.length_enabled { 0xFF } else { 0xBF },
            0xFF24 => (self.mixer.left_volume << 4) | self.mixer.right_volume,
            0xFF25 => self.mixer.panning,
            0xFF26 => {
                let mut val = if self.enabled { 0x80 } else { 0 };
                if self.ch1.enabled { val |= 0x01; }
                if self.ch2.enabled { val |= 0x02; }
                if self.ch3.enabled { val |= 0x04; }
                if self.ch4.enabled { val |= 0x08; }
                val | 0x70
            }
            0xFF30..=0xFF3F => self.ch3.wave_ram[(addr - 0xFF30) as usize],
            _ => 0xFF,
        }
    }
}
