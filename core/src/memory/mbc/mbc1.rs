use super::{Mbc, MbcState};
use crate::cartridge::Cartridge;

pub struct Mbc1 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: u8,
    ram_bank: u8,
    ram_enabled: bool,
    banking_mode: bool, // false=ROM mode, true=RAM mode
    has_battery: bool,
    rom_mask: usize,
    ram_mask: usize,
}

impl Mbc1 {
    pub fn new(cart: &Cartridge) -> Self {
        let rom_banks = cart.header.rom_banks.max(2);
        let ram_banks = cart.header.ram_banks.max(1);
        Self {
            rom: cart.rom.clone(),
            ram: vec![0; cart.header.ram_size.max(8192)],
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
            banking_mode: false,
            has_battery: cart.header.has_battery,
            rom_mask: rom_banks - 1,
            ram_mask: ram_banks - 1,
        }
    }

    fn effective_rom_bank_0(&self) -> usize {
        if self.banking_mode {
            ((self.ram_bank as usize) << 5) & self.rom_mask
        } else {
            0
        }
    }

    fn effective_rom_bank(&self) -> usize {
        let bank = (self.ram_bank as usize) << 5 | self.rom_bank as usize;
        bank & self.rom_mask
    }

    fn effective_ram_bank(&self) -> usize {
        if self.banking_mode {
            (self.ram_bank as usize) & self.ram_mask
        } else {
            0
        }
    }
}

impl Mbc for Mbc1 {
    fn read_rom(&self, addr: u16) -> u8 {
        let offset = match addr {
            0x0000..=0x3FFF => self.effective_rom_bank_0() * 0x4000 + addr as usize,
            0x4000..=0x7FFF => self.effective_rom_bank() * 0x4000 + (addr as usize - 0x4000),
            _ => return 0xFF,
        };
        *self.rom.get(offset).unwrap_or(&0xFF)
    }

    fn write_rom(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram_enabled = val & 0x0F == 0x0A,
            0x2000..=0x3FFF => {
                let bank = val & 0x1F;
                self.rom_bank = if bank == 0 { 1 } else { bank };
            }
            0x4000..=0x5FFF => self.ram_bank = val & 0x03,
            0x6000..=0x7FFF => self.banking_mode = val & 1 != 0,
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled || self.ram.is_empty() {
            return 0xFF;
        }
        let offset = self.effective_ram_bank() * 0x2000 + (addr as usize - 0xA000);
        *self.ram.get(offset).unwrap_or(&0xFF)
    }

    fn write_ram(&mut self, addr: u16, val: u8) {
        if !self.ram_enabled || self.ram.is_empty() {
            return;
        }
        let offset = self.effective_ram_bank() * 0x2000 + (addr as usize - 0xA000);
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
        MbcState::Mbc1 {
            rom_bank: self.rom_bank,
            ram_bank: self.ram_bank,
            ram_enabled: self.ram_enabled,
            banking_mode: self.banking_mode,
            ram: self.ram.clone(),
        }
    }

    fn load_state(&mut self, state: &MbcState) {
        if let MbcState::Mbc1 { rom_bank, ram_bank, ram_enabled, banking_mode, ram } = state {
            self.rom_bank = *rom_bank;
            self.ram_bank = *ram_bank;
            self.ram_enabled = *ram_enabled;
            self.banking_mode = *banking_mode;
            self.ram = ram.clone();
        }
    }
}
