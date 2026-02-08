pub mod io_registers;
pub mod mbc;

use serde::{Deserialize, Serialize};
use io_registers::IoRegisters;
use mbc::{Mbc, MbcState};
use crate::apu::Apu;

pub const VRAM_SIZE: usize = 0x4000;  // 2 banks of 8KB
pub const WRAM_SIZE: usize = 0x8000;  // 8 banks of 4KB (bank 0 + banks 1-7)
pub const OAM_SIZE: usize = 0xA0;
pub const HRAM_SIZE: usize = 0x7F;

/// The memory bus: dispatches reads/writes to the appropriate hardware
#[derive(Serialize, Deserialize)]
pub struct MemoryBus {
    pub io: IoRegisters,
    pub vram: Vec<u8>,
    pub wram: Vec<u8>,
    #[serde(with = "serde_arrays")]
    pub oam: [u8; OAM_SIZE],
    #[serde(with = "serde_arrays")]
    pub hram: [u8; HRAM_SIZE],
    #[serde(skip)]
    pub mbc: Option<Box<dyn Mbc>>,
    /// Serializable MBC state for save states
    pub mbc_state: Option<MbcState>,
    // OAM DMA state
    pub oam_dma_active: bool,
    pub oam_dma_byte: u8,
    pub oam_dma_source: u16,
    // APU for audio register handling
    pub apu: Apu,
}

impl MemoryBus {
    pub fn new() -> Self {
        Self {
            io: IoRegisters::new(),
            vram: vec![0; VRAM_SIZE],
            wram: vec![0; WRAM_SIZE],
            oam: [0; OAM_SIZE],
            hram: [0; HRAM_SIZE],
            mbc: None,
            mbc_state: None,
            oam_dma_active: false,
            oam_dma_byte: 0,
            oam_dma_source: 0,
            apu: Apu::new(44100.0),
        }
    }

    /// Call before serializing to capture MBC state
    pub fn prepare_for_save(&mut self) {
        if let Some(ref mbc) = self.mbc {
            self.mbc_state = Some(mbc.save_state());
        }
    }

    /// Call after deserializing to restore MBC state
    pub fn restore_from_save(&mut self) {
        if let (Some(ref mut mbc), Some(ref state)) = (&mut self.mbc, &self.mbc_state) {
            mbc.load_state(state);
        }
    }

    pub fn set_mbc(&mut self, mbc: Box<dyn Mbc>) {
        self.mbc = Some(mbc);
    }

    fn vram_bank_offset(&self) -> usize {
        ((self.io.vbk & 1) as usize) * 0x2000
    }

    fn wram_bank(&self) -> usize {
        let bank = self.io.svbk & 0x07;
        if bank == 0 { 1 } else { bank as usize }
    }

    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            // ROM
            0x0000..=0x7FFF => {
                if let Some(ref mbc) = self.mbc {
                    mbc.read_rom(addr)
                } else {
                    0xFF
                }
            }
            // VRAM
            0x8000..=0x9FFF => {
                let offset = self.vram_bank_offset() + (addr as usize - 0x8000);
                self.vram[offset]
            }
            // External RAM
            0xA000..=0xBFFF => {
                if let Some(ref mbc) = self.mbc {
                    mbc.read_ram(addr)
                } else {
                    0xFF
                }
            }
            // WRAM bank 0
            0xC000..=0xCFFF => self.wram[addr as usize - 0xC000],
            // WRAM bank 1-7
            0xD000..=0xDFFF => {
                let offset = self.wram_bank() * 0x1000 + (addr as usize - 0xD000);
                self.wram[offset]
            }
            // Echo RAM
            0xE000..=0xEFFF => self.wram[addr as usize - 0xE000],
            0xF000..=0xFDFF => {
                let offset = self.wram_bank() * 0x1000 + (addr as usize - 0xF000);
                self.wram[offset]
            }
            // OAM
            0xFE00..=0xFE9F => self.oam[addr as usize - 0xFE00],
            // Unusable
            0xFEA0..=0xFEFF => 0xFF,
            // IO registers
            0xFF00..=0xFF7F => self.read_io(addr),
            // HRAM
            0xFF80..=0xFFFE => self.hram[addr as usize - 0xFF80],
            // IE
            0xFFFF => self.io.ie,
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x7FFF => {
                if let Some(ref mut mbc) = self.mbc {
                    mbc.write_rom(addr, val);
                }
            }
            0x8000..=0x9FFF => {
                let offset = self.vram_bank_offset() + (addr as usize - 0x8000);
                self.vram[offset] = val;
            }
            0xA000..=0xBFFF => {
                if let Some(ref mut mbc) = self.mbc {
                    mbc.write_ram(addr, val);
                }
            }
            0xC000..=0xCFFF => self.wram[addr as usize - 0xC000] = val,
            0xD000..=0xDFFF => {
                let offset = self.wram_bank() * 0x1000 + (addr as usize - 0xD000);
                self.wram[offset] = val;
            }
            0xE000..=0xEFFF => self.wram[addr as usize - 0xE000] = val,
            0xF000..=0xFDFF => {
                let offset = self.wram_bank() * 0x1000 + (addr as usize - 0xF000);
                self.wram[offset] = val;
            }
            0xFE00..=0xFE9F => self.oam[addr as usize - 0xFE00] = val,
            0xFEA0..=0xFEFF => {} // unusable
            0xFF00..=0xFF7F => self.write_io(addr, val),
            0xFF80..=0xFFFE => self.hram[addr as usize - 0xFF80] = val,
            0xFFFF => self.io.ie = val,
        }
    }

    fn read_io(&self, addr: u16) -> u8 {
        match addr {
            0xFF00 => self.io.joyp,
            0xFF01 => self.io.sb,
            0xFF02 => self.io.sc,
            0xFF04 => (self.io.div_counter >> 8) as u8,
            0xFF05 => self.io.tima,
            0xFF06 => self.io.tma,
            0xFF07 => self.io.tac | 0xF8,
            0xFF0F => self.io.if_reg | 0xE0,
            // APU
            0xFF10..=0xFF3F => self.apu.read_register(addr),
            0xFF40 => self.io.lcdc,
            0xFF41 => self.io.stat | 0x80,
            0xFF42 => self.io.scy,
            0xFF43 => self.io.scx,
            0xFF44 => self.io.ly,
            0xFF45 => self.io.lyc,
            0xFF46 => self.io.dma,
            0xFF47 => self.io.bgp,
            0xFF48 => self.io.obp0,
            0xFF49 => self.io.obp1,
            0xFF4A => self.io.wy,
            0xFF4B => self.io.wx,
            0xFF4D => {
                let speed_bit = if self.io.double_speed { 0x80 } else { 0 };
                let armed_bit = if self.io.speed_switch_armed { 0x01 } else { 0 };
                speed_bit | armed_bit | 0x7E
            }
            0xFF4F => self.io.vbk | 0xFE,
            0xFF51 => self.io.hdma1,
            0xFF52 => self.io.hdma2,
            0xFF53 => self.io.hdma3,
            0xFF54 => self.io.hdma4,
            0xFF55 => {
                if self.io.hdma_active {
                    self.io.hdma_remaining & 0x7F
                } else {
                    0xFF
                }
            }
            0xFF56 => self.io.rp,
            0xFF68 => self.io.bcps,
            0xFF69 => self.io.read_bcpd(),
            0xFF6A => self.io.ocps,
            0xFF6B => self.io.read_ocpd(),
            0xFF70 => self.io.svbk | 0xF8,
            _ => 0xFF,
        }
    }

    fn write_io(&mut self, addr: u16, val: u8) {
        match addr {
            0xFF00 => {
                self.io.joyp = (self.io.joyp & 0xCF) | (val & 0x30);
                self.io.update_joyp();
            }
            0xFF01 => self.io.sb = val,
            0xFF02 => self.io.sc = val,
            0xFF04 => {
                // Writing any value resets DIV to 0
                self.io.div_counter = 0;
            }
            0xFF05 => {
                if !self.io.tima_reload_cycle {
                    self.io.tima = val;
                    self.io.tima_overflow = false;
                }
            }
            0xFF06 => {
                self.io.tma = val;
                if self.io.tima_reload_cycle {
                    self.io.tima = val;
                }
            }
            0xFF07 => self.io.tac = val & 0x07,
            0xFF0F => self.io.if_reg = val & 0x1F,
            // APU
            0xFF10..=0xFF3F => {
                self.apu.write_register(addr, val);
            }
            0xFF40 => self.io.lcdc = val,
            0xFF41 => {
                // Lower 3 bits are read-only (mode + coincidence flag)
                self.io.stat = (self.io.stat & 0x07) | (val & 0x78);
            }
            0xFF42 => self.io.scy = val,
            0xFF43 => self.io.scx = val,
            0xFF44 => {} // LY is read-only
            0xFF45 => self.io.lyc = val,
            0xFF46 => {
                // OAM DMA transfer
                self.io.dma = val;
                self.oam_dma_active = true;
                self.oam_dma_byte = 0;
                self.oam_dma_source = (val as u16) << 8;
            }
            0xFF47 => self.io.bgp = val,
            0xFF48 => self.io.obp0 = val,
            0xFF49 => self.io.obp1 = val,
            0xFF4A => self.io.wy = val,
            0xFF4B => self.io.wx = val,
            0xFF4D => {
                self.io.speed_switch_armed = val & 0x01 != 0;
            }
            0xFF4F => self.io.vbk = val & 0x01,
            0xFF51 => self.io.hdma1 = val,
            0xFF52 => self.io.hdma2 = val & 0xF0,
            0xFF53 => self.io.hdma3 = val & 0x1F,
            0xFF54 => self.io.hdma4 = val & 0xF0,
            0xFF55 => {
                if self.io.hdma_active && val & 0x80 == 0 {
                    // Cancel HBlank DMA
                    self.io.hdma_active = false;
                } else {
                    let src = ((self.io.hdma1 as u16) << 8) | self.io.hdma2 as u16;
                    let dst = 0x8000 | ((self.io.hdma3 as u16) << 8) | self.io.hdma4 as u16;
                    self.io.hdma_src = src;
                    self.io.hdma_dst = dst;
                    self.io.hdma_remaining = val & 0x7F;
                    self.io.hdma_hblank_mode = val & 0x80 != 0;
                    self.io.hdma_active = true;

                    if !self.io.hdma_hblank_mode {
                        // General-purpose DMA: transfer all blocks immediately
                        self.execute_gdma();
                    }
                }
            }
            0xFF56 => self.io.rp = val,
            0xFF68 => self.io.bcps = val,
            0xFF69 => self.io.write_bcpd(val),
            0xFF6A => self.io.ocps = val,
            0xFF6B => self.io.write_ocpd(val),
            0xFF70 => self.io.svbk = val & 0x07,
            _ => {}
        }
    }

    /// Execute general-purpose HDMA (all at once)
    fn execute_gdma(&mut self) {
        let blocks = (self.io.hdma_remaining as u16) + 1;
        let bytes = blocks * 16;
        for i in 0..bytes {
            let src = self.io.hdma_src.wrapping_add(i);
            let val = self.read_dma_source(src);
            let dst_offset = self.vram_bank_offset() + ((self.io.hdma_dst.wrapping_add(i) & 0x1FFF) as usize);
            if dst_offset < self.vram.len() {
                self.vram[dst_offset] = val;
            }
        }
        self.io.hdma_src = self.io.hdma_src.wrapping_add(bytes);
        self.io.hdma_dst = self.io.hdma_dst.wrapping_add(bytes);
        self.io.hdma_active = false;
        self.io.hdma5 = 0xFF;
    }

    /// Execute one block (16 bytes) of HBlank DMA
    pub fn execute_hblank_dma_block(&mut self) {
        if !self.io.hdma_active || !self.io.hdma_hblank_mode {
            return;
        }
        for i in 0..16u16 {
            let src = self.io.hdma_src.wrapping_add(i);
            let val = self.read_dma_source(src);
            let dst_offset = self.vram_bank_offset() + ((self.io.hdma_dst.wrapping_add(i) & 0x1FFF) as usize);
            if dst_offset < self.vram.len() {
                self.vram[dst_offset] = val;
            }
        }
        self.io.hdma_src = self.io.hdma_src.wrapping_add(16);
        self.io.hdma_dst = self.io.hdma_dst.wrapping_add(16);
        if self.io.hdma_remaining == 0 {
            self.io.hdma_active = false;
            self.io.hdma5 = 0xFF;
        } else {
            self.io.hdma_remaining -= 1;
        }
    }

    fn read_dma_source(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF | 0xA000..=0xBFFF => self.read(addr),
            0xC000..=0xDFFF => self.read(addr),
            _ => 0xFF,
        }
    }

    /// Tick OAM DMA (called once per M-cycle during DMA)
    pub fn tick_oam_dma(&mut self) {
        if !self.oam_dma_active {
            return;
        }
        if self.oam_dma_byte < 0xA0 {
            let src = self.oam_dma_source + self.oam_dma_byte as u16;
            let val = self.read_dma_source(src);
            self.oam[self.oam_dma_byte as usize] = val;
            self.oam_dma_byte += 1;
        }
        if self.oam_dma_byte >= 0xA0 {
            self.oam_dma_active = false;
        }
    }

    /// Read a 16-bit word (little-endian)
    pub fn read16(&self, addr: u16) -> u16 {
        let lo = self.read(addr) as u16;
        let hi = self.read(addr.wrapping_add(1)) as u16;
        (hi << 8) | lo
    }

    /// Write a 16-bit word (little-endian)
    pub fn write16(&mut self, addr: u16, val: u16) {
        self.write(addr, val as u8);
        self.write(addr.wrapping_add(1), (val >> 8) as u8);
    }
}
