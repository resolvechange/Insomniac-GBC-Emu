use super::{Mbc, MbcState};
use crate::cartridge::Cartridge;
use std::time::SystemTime;

/// RTC save footer size: magic(4) + 10 registers as u32 LE (40) + timestamp u64 LE (8) = 52
const RTC_FOOTER_SIZE: usize = 52;
const RTC_MAGIC: &[u8; 4] = b"RTC\0";

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub struct Mbc3 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: u8,
    ram_bank: u8,
    ram_enabled: bool,
    has_battery: bool,
    has_timer: bool,
    rom_mask: usize,
    // RTC registers (the "set point" values when base_timestamp was anchored)
    rtc_s: u8,
    rtc_m: u8,
    rtc_h: u8,
    rtc_dl: u8,
    rtc_dh: u8,
    // RTC latched values (snapshot for game to read)
    rtc_latched_s: u8,
    rtc_latched_m: u8,
    rtc_latched_h: u8,
    rtc_latched_dl: u8,
    rtc_latched_dh: u8,
    rtc_latch_ready: bool,
    rtc_mapped: bool,
    // Wall-clock epoch: Unix seconds when rtc registers were last anchored
    rtc_base_timestamp: u64,
}

impl Mbc3 {
    pub fn new(cart: &Cartridge) -> Self {
        Self {
            rom: cart.rom.clone(),
            ram: vec![0; cart.header.ram_size.max(8192)],
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
            has_battery: cart.header.has_battery,
            has_timer: cart.header.has_timer,
            rom_mask: cart.header.rom_banks.max(2) - 1,
            rtc_s: 0, rtc_m: 0, rtc_h: 0, rtc_dl: 0, rtc_dh: 0,
            rtc_latched_s: 0, rtc_latched_m: 0, rtc_latched_h: 0,
            rtc_latched_dl: 0, rtc_latched_dh: 0,
            rtc_latch_ready: false,
            rtc_mapped: false,
            rtc_base_timestamp: current_unix_secs(),
        }
    }

    /// Convert the stored register values to total seconds
    fn registers_to_total_seconds(&self) -> u64 {
        let days = ((self.rtc_dh as u64 & 1) << 8) | self.rtc_dl as u64;
        days * 86400 + self.rtc_h as u64 * 3600 + self.rtc_m as u64 * 60 + self.rtc_s as u64
    }

    /// Compute current RTC values by adding wall-clock elapsed time to the anchored registers.
    /// Returns (seconds, minutes, hours, day_low, day_high)
    fn compute_rtc_values(&self) -> (u8, u8, u8, u8, u8) {
        if !self.has_timer {
            return (0, 0, 0, 0, 0);
        }

        // If halted (bit 6 of dh), return frozen register values
        if self.rtc_dh & 0x40 != 0 {
            return (self.rtc_s, self.rtc_m, self.rtc_h, self.rtc_dl, self.rtc_dh);
        }

        let now = current_unix_secs();
        let elapsed = now.saturating_sub(self.rtc_base_timestamp);
        let base_total = self.registers_to_total_seconds();
        let total = base_total + elapsed;

        let s = (total % 60) as u8;
        let m = ((total / 60) % 60) as u8;
        let h = ((total / 3600) % 24) as u8;
        let total_days = total / 86400;

        let dl = (total_days & 0xFF) as u8;
        let mut dh = self.rtc_dh & 0xC0; // preserve halt and carry flags
        dh |= ((total_days >> 8) & 1) as u8; // day counter bit 8

        if total_days > 511 {
            dh |= 0x80; // set carry/overflow flag
        }

        (s, m, h, dl, dh)
    }

    /// Snapshot computed values into the registers and reset the base timestamp to now.
    /// Used before a register write so the write applies to a "fresh" state.
    fn anchor_rtc(&mut self) {
        let (s, m, h, dl, dh) = self.compute_rtc_values();
        self.rtc_s = s;
        self.rtc_m = m;
        self.rtc_h = h;
        self.rtc_dl = dl;
        self.rtc_dh = dh;
        self.rtc_base_timestamp = current_unix_secs();
    }
}

impl Mbc for Mbc3 {
    fn read_rom(&self, addr: u16) -> u8 {
        let offset = match addr {
            0x0000..=0x3FFF => addr as usize,
            0x4000..=0x7FFF => {
                (self.rom_bank as usize & self.rom_mask) * 0x4000 + (addr as usize - 0x4000)
            }
            _ => return 0xFF,
        };
        *self.rom.get(offset).unwrap_or(&0xFF)
    }

    fn write_rom(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram_enabled = val & 0x0F == 0x0A,
            0x2000..=0x3FFF => {
                let bank = val & 0x7F;
                self.rom_bank = if bank == 0 { 1 } else { bank };
            }
            0x4000..=0x5FFF => {
                if val <= 0x03 {
                    self.ram_bank = val;
                    self.rtc_mapped = false;
                } else if val >= 0x08 && val <= 0x0C {
                    self.ram_bank = val;
                    self.rtc_mapped = true;
                }
            }
            0x6000..=0x7FFF => {
                if val == 0x00 {
                    self.rtc_latch_ready = true;
                } else if val == 0x01 && self.rtc_latch_ready {
                    // Latch: compute current wall-clock values
                    let (s, m, h, dl, dh) = self.compute_rtc_values();
                    self.rtc_latched_s = s;
                    self.rtc_latched_m = m;
                    self.rtc_latched_h = h;
                    self.rtc_latched_dl = dl;
                    self.rtc_latched_dh = dh;
                    self.rtc_latch_ready = false;
                }
            }
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled { return 0xFF; }
        if self.rtc_mapped {
            match self.ram_bank {
                0x08 => self.rtc_latched_s,
                0x09 => self.rtc_latched_m,
                0x0A => self.rtc_latched_h,
                0x0B => self.rtc_latched_dl,
                0x0C => self.rtc_latched_dh,
                _ => 0xFF,
            }
        } else {
            let offset = (self.ram_bank as usize) * 0x2000 + (addr as usize - 0xA000);
            *self.ram.get(offset).unwrap_or(&0xFF)
        }
    }

    fn write_ram(&mut self, addr: u16, val: u8) {
        if !self.ram_enabled { return; }
        if self.rtc_mapped {
            // Anchor first so the write applies to a current snapshot
            self.anchor_rtc();
            let was_halted = self.rtc_dh & 0x40 != 0;
            match self.ram_bank {
                0x08 => self.rtc_s = val & 0x3F,
                0x09 => self.rtc_m = val & 0x3F,
                0x0A => self.rtc_h = val & 0x1F,
                0x0B => self.rtc_dl = val,
                0x0C => self.rtc_dh = val & 0xC1,
                _ => {}
            }
            let now_halted = self.rtc_dh & 0x40 != 0;
            // When resuming from halt, reset base to now so elapsed counting restarts
            if was_halted && !now_halted {
                self.rtc_base_timestamp = current_unix_secs();
            }
        } else {
            let offset = (self.ram_bank as usize) * 0x2000 + (addr as usize - 0xA000);
            if offset < self.ram.len() {
                self.ram[offset] = val;
            }
        }
    }

    fn has_battery(&self) -> bool { self.has_battery }
    fn get_ram(&self) -> &[u8] { &self.ram }
    fn load_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }

    fn tick_rtc(&mut self) {
        // No-op: wall clock replaces cycle-based counting
    }

    fn get_save_data(&self) -> Vec<u8> {
        if !self.has_timer {
            return self.ram.clone();
        }

        // Snapshot current computed values for persistence
        let (s, m, h, dl, dh) = self.compute_rtc_values();

        let mut data = self.ram.clone();
        // Append 52-byte RTC footer
        // Magic: "RTC\0"
        data.extend_from_slice(RTC_MAGIC);
        // 5 current register values as u32 LE
        data.extend_from_slice(&(s as u32).to_le_bytes());
        data.extend_from_slice(&(m as u32).to_le_bytes());
        data.extend_from_slice(&(h as u32).to_le_bytes());
        data.extend_from_slice(&(dl as u32).to_le_bytes());
        data.extend_from_slice(&(dh as u32).to_le_bytes());
        // 5 latched register values as u32 LE
        data.extend_from_slice(&(self.rtc_latched_s as u32).to_le_bytes());
        data.extend_from_slice(&(self.rtc_latched_m as u32).to_le_bytes());
        data.extend_from_slice(&(self.rtc_latched_h as u32).to_le_bytes());
        data.extend_from_slice(&(self.rtc_latched_dl as u32).to_le_bytes());
        data.extend_from_slice(&(self.rtc_latched_dh as u32).to_le_bytes());
        // Base timestamp as u64 LE (anchored to now since we just computed)
        data.extend_from_slice(&current_unix_secs().to_le_bytes());
        data
    }

    fn load_save_data(&mut self, data: &[u8]) {
        let ram_size = self.ram.len();

        if self.has_timer && data.len() == ram_size + RTC_FOOTER_SIZE {
            // Check magic
            let footer_start = ram_size;
            if &data[footer_start..footer_start + 4] == RTC_MAGIC {
                // Load RAM
                self.ram[..ram_size].copy_from_slice(&data[..ram_size]);

                // Parse RTC registers (5 x u32 LE)
                let mut offset = footer_start + 4;
                let read_u32 = |off: &mut usize| -> u32 {
                    let val = u32::from_le_bytes([data[*off], data[*off+1], data[*off+2], data[*off+3]]);
                    *off += 4;
                    val
                };

                self.rtc_s = read_u32(&mut offset) as u8;
                self.rtc_m = read_u32(&mut offset) as u8;
                self.rtc_h = read_u32(&mut offset) as u8;
                self.rtc_dl = read_u32(&mut offset) as u8;
                self.rtc_dh = read_u32(&mut offset) as u8;

                self.rtc_latched_s = read_u32(&mut offset) as u8;
                self.rtc_latched_m = read_u32(&mut offset) as u8;
                self.rtc_latched_h = read_u32(&mut offset) as u8;
                self.rtc_latched_dl = read_u32(&mut offset) as u8;
                self.rtc_latched_dh = read_u32(&mut offset) as u8;

                // Parse base timestamp (u64 LE)
                self.rtc_base_timestamp = u64::from_le_bytes([
                    data[offset], data[offset+1], data[offset+2], data[offset+3],
                    data[offset+4], data[offset+5], data[offset+6], data[offset+7],
                ]);
                return;
            }
        }

        // Fallback: plain RAM (old save or no timer) -- start RTC from now
        let len = data.len().min(ram_size);
        self.ram[..len].copy_from_slice(&data[..len]);
        self.rtc_base_timestamp = current_unix_secs();
    }

    fn save_state(&self) -> MbcState {
        MbcState::Mbc3 {
            rom_bank: self.rom_bank, ram_bank: self.ram_bank,
            ram_enabled: self.ram_enabled, rtc_mapped: self.rtc_mapped,
            ram: self.ram.clone(),
            rtc_s: self.rtc_s, rtc_m: self.rtc_m, rtc_h: self.rtc_h,
            rtc_dl: self.rtc_dl, rtc_dh: self.rtc_dh,
            rtc_base_timestamp: self.rtc_base_timestamp,
        }
    }
    fn load_state(&mut self, state: &MbcState) {
        if let MbcState::Mbc3 { rom_bank, ram_bank, ram_enabled, rtc_mapped, ram,
            rtc_s, rtc_m, rtc_h, rtc_dl, rtc_dh, rtc_base_timestamp } = state {
            self.rom_bank = *rom_bank; self.ram_bank = *ram_bank;
            self.ram_enabled = *ram_enabled; self.rtc_mapped = *rtc_mapped;
            self.ram = ram.clone();
            self.rtc_s = *rtc_s; self.rtc_m = *rtc_m; self.rtc_h = *rtc_h;
            self.rtc_dl = *rtc_dl; self.rtc_dh = *rtc_dh;
            self.rtc_base_timestamp = *rtc_base_timestamp;
        }
    }
}
