use super::{Mbc, MbcState};
use crate::cartridge::Cartridge;

pub struct Mbc2 {
    rom: Vec<u8>,
    ram: Vec<u8>, // 512 x 4 bits
    rom_bank: u8,
    ram_enabled: bool,
    has_battery: bool,
    rom_mask: usize,
}

impl Mbc2 {
    pub fn new(cart: &Cartridge) -> Self {
        Self {
            rom: cart.rom.clone(),
            ram: vec![0; 512],
            rom_bank: 1,
            ram_enabled: false,
            has_battery: cart.header.has_battery,
            rom_mask: cart.header.rom_banks.max(2) - 1,
        }
    }
}

impl Mbc for Mbc2 {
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
            0x0000..=0x3FFF => {
                if addr & 0x0100 == 0 {
                    self.ram_enabled = val & 0x0F == 0x0A;
                } else {
                    let bank = val & 0x0F;
                    self.rom_bank = if bank == 0 { 1 } else { bank };
                }
            }
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled { return 0xFF; }
        let idx = (addr as usize - 0xA000) & 0x1FF;
        self.ram[idx] | 0xF0 // upper 4 bits always 1
    }

    fn write_ram(&mut self, addr: u16, val: u8) {
        if !self.ram_enabled { return; }
        let idx = (addr as usize - 0xA000) & 0x1FF;
        self.ram[idx] = val & 0x0F;
    }

    fn has_battery(&self) -> bool { self.has_battery }
    fn get_ram(&self) -> &[u8] { &self.ram }
    fn load_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }

    fn save_state(&self) -> MbcState {
        MbcState::Mbc2 { rom_bank: self.rom_bank, ram_enabled: self.ram_enabled, ram: self.ram.clone() }
    }
    fn load_state(&mut self, state: &MbcState) {
        if let MbcState::Mbc2 { rom_bank, ram_enabled, ram } = state {
            self.rom_bank = *rom_bank;
            self.ram_enabled = *ram_enabled;
            self.ram = ram.clone();
        }
    }
}
