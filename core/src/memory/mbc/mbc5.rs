use super::{Mbc, MbcState};
use crate::cartridge::Cartridge;

pub struct Mbc5 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: u16, // 9-bit bank number
    ram_bank: u8,
    ram_enabled: bool,
    has_battery: bool,
    rom_mask: usize,
    ram_mask: usize,
}

impl Mbc5 {
    pub fn new(cart: &Cartridge) -> Self {
        Self {
            rom: cart.rom.clone(),
            ram: vec![0; cart.header.ram_size.max(8192)],
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
            has_battery: cart.header.has_battery,
            rom_mask: cart.header.rom_banks.max(2) - 1,
            ram_mask: cart.header.ram_banks.max(1) - 1,
        }
    }
}

impl Mbc for Mbc5 {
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
            0x2000..=0x2FFF => {
                self.rom_bank = (self.rom_bank & 0x100) | val as u16;
            }
            0x3000..=0x3FFF => {
                self.rom_bank = (self.rom_bank & 0xFF) | ((val as u16 & 1) << 8);
            }
            0x4000..=0x5FFF => self.ram_bank = val & 0x0F,
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled { return 0xFF; }
        let offset = (self.ram_bank as usize & self.ram_mask) * 0x2000 + (addr as usize - 0xA000);
        *self.ram.get(offset).unwrap_or(&0xFF)
    }

    fn write_ram(&mut self, addr: u16, val: u8) {
        if !self.ram_enabled { return; }
        let offset = (self.ram_bank as usize & self.ram_mask) * 0x2000 + (addr as usize - 0xA000);
        if offset < self.ram.len() {
            self.ram[offset] = val;
        }
    }

    fn has_battery(&self) -> bool { self.has_battery }
    fn get_ram(&self) -> &[u8] { &self.ram }
    fn load_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }

    fn save_state(&self) -> MbcState {
        MbcState::Mbc5 {
            rom_bank: self.rom_bank, ram_bank: self.ram_bank,
            ram_enabled: self.ram_enabled, ram: self.ram.clone(),
        }
    }
    fn load_state(&mut self, state: &MbcState) {
        if let MbcState::Mbc5 { rom_bank, ram_bank, ram_enabled, ram } = state {
            self.rom_bank = *rom_bank; self.ram_bank = *ram_bank;
            self.ram_enabled = *ram_enabled; self.ram = ram.clone();
        }
    }
}
