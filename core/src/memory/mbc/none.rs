use super::{Mbc, MbcState};
use crate::cartridge::Cartridge;

pub struct NoMbc {
    rom: Vec<u8>,
    ram: Vec<u8>,
    has_battery: bool,
}

impl NoMbc {
    pub fn new(cart: &Cartridge) -> Self {
        Self {
            rom: cart.rom.clone(),
            ram: vec![0; cart.header.ram_size],
            has_battery: cart.header.has_battery,
        }
    }
}

impl Mbc for NoMbc {
    fn read_rom(&self, addr: u16) -> u8 {
        *self.rom.get(addr as usize).unwrap_or(&0xFF)
    }
    fn write_rom(&mut self, _addr: u16, _val: u8) {}
    fn read_ram(&self, addr: u16) -> u8 {
        let idx = (addr - 0xA000) as usize;
        *self.ram.get(idx).unwrap_or(&0xFF)
    }
    fn write_ram(&mut self, addr: u16, val: u8) {
        let idx = (addr - 0xA000) as usize;
        if idx < self.ram.len() {
            self.ram[idx] = val;
        }
    }
    fn has_battery(&self) -> bool { self.has_battery }
    fn get_ram(&self) -> &[u8] { &self.ram }
    fn load_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }
    fn save_state(&self) -> MbcState { MbcState::None }
    fn load_state(&mut self, _state: &MbcState) {}
}
