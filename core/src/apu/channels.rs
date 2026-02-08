use serde::{Deserialize, Serialize};

/// Square wave channel with optional sweep (Channel 1 has sweep, Channel 2 doesn't)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SquareChannel {
    pub enabled: bool,
    pub dac_enabled: bool,
    // Sweep (CH1 only)
    pub sweep_period: u8,
    pub sweep_negate: bool,
    pub sweep_shift: u8,
    pub sweep_timer: u8,
    pub sweep_enabled: bool,
    pub sweep_shadow_freq: u16,
    pub sweep_negate_used: bool,
    // Duty
    pub duty: u8,
    pub duty_pos: u8,
    // Length
    pub length_counter: u16,
    pub length_enabled: bool,
    // Volume envelope
    pub volume: u8,
    pub volume_init: u8,
    pub envelope_add: bool,
    pub envelope_period: u8,
    pub envelope_timer: u8,
    // Frequency
    pub frequency: u16,
    pub timer: i32,
}

const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 1], // 12.5%
    [1, 0, 0, 0, 0, 0, 0, 1], // 25%
    [1, 0, 0, 0, 0, 1, 1, 1], // 50%
    [0, 1, 1, 1, 1, 1, 1, 0], // 75%
];

impl SquareChannel {
    pub fn new() -> Self {
        Self {
            enabled: false, dac_enabled: false,
            sweep_period: 0, sweep_negate: false, sweep_shift: 0,
            sweep_timer: 0, sweep_enabled: false, sweep_shadow_freq: 0,
            sweep_negate_used: false,
            duty: 0, duty_pos: 0,
            length_counter: 0, length_enabled: false,
            volume: 0, volume_init: 0,
            envelope_add: false, envelope_period: 0, envelope_timer: 0,
            frequency: 0, timer: 0,
        }
    }

    pub fn tick(&mut self) {
        self.timer -= 1;
        if self.timer <= 0 {
            self.timer = ((2048 - self.frequency as i32) * 4) as i32;
            self.duty_pos = (self.duty_pos + 1) & 7;
        }
    }

    pub fn output(&self) -> f32 {
        if !self.enabled || !self.dac_enabled { return 0.0; }
        let sample = DUTY_TABLE[self.duty as usize][self.duty_pos as usize];
        if sample != 0 {
            self.volume as f32 / 15.0
        } else {
            0.0
        }
    }

    pub fn clock_length(&mut self) {
        if self.length_enabled && self.length_counter > 0 {
            self.length_counter -= 1;
            if self.length_counter == 0 {
                self.enabled = false;
            }
        }
    }

    pub fn clock_envelope(&mut self) {
        if self.envelope_period == 0 { return; }
        self.envelope_timer = self.envelope_timer.saturating_sub(1);
        if self.envelope_timer == 0 {
            self.envelope_timer = self.envelope_period;
            if self.envelope_add && self.volume < 15 {
                self.volume += 1;
            } else if !self.envelope_add && self.volume > 0 {
                self.volume -= 1;
            }
        }
    }

    pub fn clock_sweep(&mut self) {
        self.sweep_timer = self.sweep_timer.saturating_sub(1);
        if self.sweep_timer == 0 {
            self.sweep_timer = if self.sweep_period > 0 { self.sweep_period } else { 8 };
            if self.sweep_enabled && self.sweep_period > 0 {
                let new_freq = self.calc_sweep_freq();
                if new_freq <= 2047 && self.sweep_shift > 0 {
                    self.sweep_shadow_freq = new_freq;
                    self.frequency = new_freq;
                    // Overflow check again
                    self.calc_sweep_freq();
                }
            }
        }
    }

    fn calc_sweep_freq(&mut self) -> u16 {
        let delta = self.sweep_shadow_freq >> self.sweep_shift;
        let new_freq = if self.sweep_negate {
            self.sweep_negate_used = true;
            self.sweep_shadow_freq.wrapping_sub(delta)
        } else {
            self.sweep_shadow_freq + delta
        };
        if new_freq > 2047 {
            self.enabled = false;
        }
        new_freq
    }

    pub fn trigger(&mut self, has_sweep: bool) {
        self.enabled = self.dac_enabled;
        if self.length_counter == 0 {
            self.length_counter = 64;
        }
        self.timer = ((2048 - self.frequency as i32) * 4) as i32;
        self.volume = self.volume_init;
        self.envelope_timer = self.envelope_period;

        if has_sweep {
            self.sweep_shadow_freq = self.frequency;
            self.sweep_timer = if self.sweep_period > 0 { self.sweep_period } else { 8 };
            self.sweep_enabled = self.sweep_period > 0 || self.sweep_shift > 0;
            self.sweep_negate_used = false;
            if self.sweep_shift > 0 {
                self.calc_sweep_freq();
            }
        }
    }
}

/// Wave channel (Channel 3)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveChannel {
    pub enabled: bool,
    pub dac_enabled: bool,
    pub length_counter: u16,
    pub length_enabled: bool,
    pub volume_code: u8,
    pub frequency: u16,
    pub timer: i32,
    pub wave_pos: u8,
    pub wave_ram: [u8; 16],
}

impl WaveChannel {
    pub fn new() -> Self {
        Self {
            enabled: false, dac_enabled: false,
            length_counter: 0, length_enabled: false,
            volume_code: 0, frequency: 0, timer: 0,
            wave_pos: 0, wave_ram: [0; 16],
        }
    }

    pub fn tick(&mut self) {
        self.timer -= 1;
        if self.timer <= 0 {
            self.timer = ((2048 - self.frequency as i32) * 2) as i32;
            self.wave_pos = (self.wave_pos + 1) & 31;
        }
    }

    pub fn output(&self) -> f32 {
        if !self.enabled || !self.dac_enabled { return 0.0; }
        let byte = self.wave_ram[(self.wave_pos / 2) as usize];
        let sample = if self.wave_pos & 1 == 0 { byte >> 4 } else { byte & 0x0F };
        let shifted = match self.volume_code {
            0 => sample >> 4, // mute
            1 => sample,
            2 => sample >> 1,
            3 => sample >> 2,
            _ => 0,
        };
        shifted as f32 / 15.0
    }

    pub fn clock_length(&mut self) {
        if self.length_enabled && self.length_counter > 0 {
            self.length_counter -= 1;
            if self.length_counter == 0 {
                self.enabled = false;
            }
        }
    }

    pub fn trigger(&mut self) {
        self.enabled = self.dac_enabled;
        if self.length_counter == 0 {
            self.length_counter = 256;
        }
        self.timer = ((2048 - self.frequency as i32) * 2) as i32;
        self.wave_pos = 0;
    }
}

/// Noise channel (Channel 4)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoiseChannel {
    pub enabled: bool,
    pub dac_enabled: bool,
    pub length_counter: u16,
    pub length_enabled: bool,
    pub volume: u8,
    pub volume_init: u8,
    pub envelope_add: bool,
    pub envelope_period: u8,
    pub envelope_timer: u8,
    pub clock_shift: u8,
    pub width_mode: bool, // true = 7-bit, false = 15-bit
    pub divisor_code: u8,
    pub timer: i32,
    pub lfsr: u16,
}

impl NoiseChannel {
    pub fn new() -> Self {
        Self {
            enabled: false, dac_enabled: false,
            length_counter: 0, length_enabled: false,
            volume: 0, volume_init: 0,
            envelope_add: false, envelope_period: 0, envelope_timer: 0,
            clock_shift: 0, width_mode: false, divisor_code: 0,
            timer: 0, lfsr: 0x7FFF,
        }
    }

    pub fn tick(&mut self) {
        self.timer -= 1;
        if self.timer <= 0 {
            let divisor = if self.divisor_code == 0 { 8 } else { (self.divisor_code as i32) * 16 };
            self.timer = divisor << self.clock_shift;

            let xor = (self.lfsr & 1) ^ ((self.lfsr >> 1) & 1);
            self.lfsr = (self.lfsr >> 1) | (xor << 14);
            if self.width_mode {
                self.lfsr &= !(1 << 6);
                self.lfsr |= xor << 6;
            }
        }
    }

    pub fn output(&self) -> f32 {
        if !self.enabled || !self.dac_enabled { return 0.0; }
        if self.lfsr & 1 == 0 {
            self.volume as f32 / 15.0
        } else {
            0.0
        }
    }

    pub fn clock_length(&mut self) {
        if self.length_enabled && self.length_counter > 0 {
            self.length_counter -= 1;
            if self.length_counter == 0 {
                self.enabled = false;
            }
        }
    }

    pub fn clock_envelope(&mut self) {
        if self.envelope_period == 0 { return; }
        self.envelope_timer = self.envelope_timer.saturating_sub(1);
        if self.envelope_timer == 0 {
            self.envelope_timer = self.envelope_period;
            if self.envelope_add && self.volume < 15 {
                self.volume += 1;
            } else if !self.envelope_add && self.volume > 0 {
                self.volume -= 1;
            }
        }
    }

    pub fn trigger(&mut self) {
        self.enabled = self.dac_enabled;
        if self.length_counter == 0 {
            self.length_counter = 64;
        }
        let divisor = if self.divisor_code == 0 { 8 } else { (self.divisor_code as i32) * 16 };
        self.timer = divisor << self.clock_shift;
        self.volume = self.volume_init;
        self.envelope_timer = self.envelope_period;
        self.lfsr = 0x7FFF;
    }
}
