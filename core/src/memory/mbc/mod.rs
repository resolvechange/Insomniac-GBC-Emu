pub mod none;
pub mod mbc1;
pub mod mbc2;
pub mod mbc3;
pub mod mbc5;

use serde::{Deserialize, Serialize};
use crate::cartridge::Cartridge;

/// Trait for memory bank controllers
pub trait Mbc: Send {
    fn read_rom(&self, addr: u16) -> u8;
    fn write_rom(&mut self, addr: u16, val: u8);
    fn read_ram(&self, addr: u16) -> u8;
    fn write_ram(&mut self, addr: u16, val: u8);
    fn has_battery(&self) -> bool;
    /// Get external RAM contents for battery save
    fn get_ram(&self) -> &[u8];
    /// Load external RAM from battery save
    fn load_ram(&mut self, data: &[u8]);
    /// Tick RTC if applicable (no-op for wall-clock based RTCs)
    fn tick_rtc(&mut self) {}
    /// Get save data including RTC state if applicable
    fn get_save_data(&self) -> Vec<u8> { self.get_ram().to_vec() }
    /// Load save data including RTC state if applicable
    fn load_save_data(&mut self, data: &[u8]) { self.load_ram(data); }
    /// Serialize state for save states
    fn save_state(&self) -> MbcState;
    /// Restore state
    fn load_state(&mut self, state: &MbcState);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MbcState {
    None,
    Mbc1 {
        rom_bank: u8,
        ram_bank: u8,
        ram_enabled: bool,
        banking_mode: bool,
        ram: Vec<u8>,
    },
    Mbc2 {
        rom_bank: u8,
        ram_enabled: bool,
        ram: Vec<u8>,
    },
    Mbc3 {
        rom_bank: u8,
        ram_bank: u8,
        ram_enabled: bool,
        rtc_mapped: bool,
        ram: Vec<u8>,
        rtc_s: u8,
        rtc_m: u8,
        rtc_h: u8,
        rtc_dl: u8,
        rtc_dh: u8,
        rtc_base_timestamp: u64,
    },
    Mbc5 {
        rom_bank: u16,
        ram_bank: u8,
        ram_enabled: bool,
        ram: Vec<u8>,
    },
}

pub fn create_mbc(cart: &Cartridge) -> Box<dyn Mbc> {
    use crate::cartridge::MbcType;
    match cart.header.mbc_type {
        MbcType::None => Box::new(none::NoMbc::new(cart)),
        MbcType::Mbc1 => Box::new(mbc1::Mbc1::new(cart)),
        MbcType::Mbc2 => Box::new(mbc2::Mbc2::new(cart)),
        MbcType::Mbc3 => Box::new(mbc3::Mbc3::new(cart)),
        MbcType::Mbc5 => Box::new(mbc5::Mbc5::new(cart)),
    }
}
