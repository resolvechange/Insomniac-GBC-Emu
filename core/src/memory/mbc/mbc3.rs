use super::{Mbc, MbcState};
use crate::cartridge::Cartridge;

pub struct Mbc3 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: u8,
    ram_bank: u8,
    ram_enabled: bool,
    has_battery: bool,
    has_timer: bool,
    rom_mask: usize,
    // RTC registers
    rtc_s: u8,
    rtc_m: u8,
    rtc_h: u8,
    rtc_dl: u8,
    rtc_dh: u8,
    // RTC latched values
    rtc_latched_s: u8,
    rtc_latched_m: u8,
    rtc_latched_h: u8,
    rtc_latched_dl: u8,
    rtc_latched_dh: u8,
    rtc_latch_ready: bool,
    rtc_mapped: bool, // true when 0x08-0x0C selected instead of RAM bank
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
        }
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
                    self.rtc_latched_s = self.rtc_s;
                    self.rtc_latched_m = self.rtc_m;
                    self.rtc_latched_h = self.rtc_h;
                    self.rtc_latched_dl = self.rtc_dl;
                    self.rtc_latched_dh = self.rtc_dh;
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
            match self.ram_bank {
                0x08 => self.rtc_s = val & 0x3F,
                0x09 => self.rtc_m = val & 0x3F,
                0x0A => self.rtc_h = val & 0x1F,
                0x0B => self.rtc_dl = val,
                0x0C => self.rtc_dh = val & 0xC1,
                _ => {}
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
        if !self.has_timer { return; }
        if self.rtc_dh & 0x40 != 0 { return; } // halt flag

        self.rtc_s += 1;
        if self.rtc_s >= 60 {
            self.rtc_s = 0;
            self.rtc_m += 1;
            if self.rtc_m >= 60 {
                self.rtc_m = 0;
                self.rtc_h += 1;
                if self.rtc_h >= 24 {
                    self.rtc_h = 0;
                    let days = ((self.rtc_dh as u16 & 1) << 8) | self.rtc_dl as u16;
                    let days = days.wrapping_add(1);
                    self.rtc_dl = days as u8;
                    self.rtc_dh = (self.rtc_dh & 0xFE) | ((days >> 8) as u8 & 1);
                    if days > 511 {
                        self.rtc_dh |= 0x80; // overflow flag
                    }
                }
            }
        }
    }

    fn save_state(&self) -> MbcState {
        MbcState::Mbc3 {
            rom_bank: self.rom_bank, ram_bank: self.ram_bank,
            ram_enabled: self.ram_enabled, rtc_mapped: self.rtc_mapped,
            ram: self.ram.clone(),
            rtc_s: self.rtc_s, rtc_m: self.rtc_m, rtc_h: self.rtc_h,
            rtc_dl: self.rtc_dl, rtc_dh: self.rtc_dh,
        }
    }
    fn load_state(&mut self, state: &MbcState) {
        if let MbcState::Mbc3 { rom_bank, ram_bank, ram_enabled, rtc_mapped, ram,
            rtc_s, rtc_m, rtc_h, rtc_dl, rtc_dh } = state {
            self.rom_bank = *rom_bank; self.ram_bank = *ram_bank;
            self.ram_enabled = *ram_enabled; self.rtc_mapped = *rtc_mapped;
            self.ram = ram.clone();
            self.rtc_s = *rtc_s; self.rtc_m = *rtc_m; self.rtc_h = *rtc_h;
            self.rtc_dl = *rtc_dl; self.rtc_dh = *rtc_dh;
        }
    }
}
