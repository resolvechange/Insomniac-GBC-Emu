use serde::{Deserialize, Serialize};

/// All hardware IO registers at 0xFF00-0xFF7F
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IoRegisters {
    // Joypad
    pub joyp: u8,          // FF00
    pub joypad_buttons: u8,    // currently pressed buttons (active low)
    pub joypad_directions: u8, // currently pressed directions (active low)

    // Serial
    pub sb: u8,  // FF01
    pub sc: u8,  // FF02

    // Timer
    pub div_counter: u16,  // internal 16-bit counter, DIV = upper byte
    pub tima: u8,          // FF05
    pub tma: u8,           // FF06
    pub tac: u8,           // FF07
    pub tima_overflow: bool,
    pub tima_reload_cycle: bool,

    // Interrupts
    pub if_reg: u8,  // FF0F

    // APU (NR10-NR52, Wave RAM)
    #[serde(with = "serde_arrays")]
    pub apu_regs: [u8; 0x30], // FF10-FF3F

    // PPU
    pub lcdc: u8,   // FF40
    pub stat: u8,   // FF41
    pub scy: u8,    // FF42
    pub scx: u8,    // FF43
    pub ly: u8,     // FF44
    pub lyc: u8,    // FF45
    pub dma: u8,    // FF46
    pub bgp: u8,    // FF47 (DMG palette)
    pub obp0: u8,   // FF48
    pub obp1: u8,   // FF49
    pub wy: u8,     // FF4A
    pub wx: u8,     // FF4B

    // GBC-specific
    pub key1: u8,    // FF4D - speed switch
    pub vbk: u8,     // FF4F - VRAM bank
    pub hdma1: u8,   // FF51
    pub hdma2: u8,   // FF52
    pub hdma3: u8,   // FF53
    pub hdma4: u8,   // FF54
    pub hdma5: u8,   // FF55
    pub rp: u8,      // FF56 - infrared

    // GBC palettes
    pub bcps: u8,    // FF68 - BG palette index
    pub bcpd: u8,    // FF69 - BG palette data
    pub ocps: u8,    // FF6A - OBJ palette index
    pub ocpd: u8,    // FF6B - OBJ palette data
    #[serde(with = "serde_arrays")]
    pub bg_palette_ram: [u8; 64],
    #[serde(with = "serde_arrays")]
    pub obj_palette_ram: [u8; 64],

    pub svbk: u8,    // FF70 - WRAM bank

    // IE register at FFFF
    pub ie: u8,

    // HDMA state
    pub hdma_active: bool,
    pub hdma_hblank_mode: bool,
    pub hdma_src: u16,
    pub hdma_dst: u16,
    pub hdma_remaining: u8, // blocks remaining (0 = 1 block, 0x7F = 128 blocks)

    // Double speed
    pub double_speed: bool,
    pub speed_switch_armed: bool,
}

impl IoRegisters {
    pub fn new() -> Self {
        Self {
            joyp: 0xCF,
            joypad_buttons: 0xFF,
            joypad_directions: 0xFF,
            sb: 0x00,
            sc: 0x7E,
            div_counter: 0xABCC,
            tima: 0x00,
            tma: 0x00,
            tac: 0xF8,
            tima_overflow: false,
            tima_reload_cycle: false,
            if_reg: 0xE1,
            apu_regs: [0; 0x30],
            lcdc: 0x91,
            stat: 0x85,
            scy: 0x00,
            scx: 0x00,
            ly: 0x00,
            lyc: 0x00,
            dma: 0xFF,
            bgp: 0xFC,
            obp0: 0x00,
            obp1: 0x00,
            wy: 0x00,
            wx: 0x00,
            key1: 0x7E,
            vbk: 0xFE,
            hdma1: 0xFF,
            hdma2: 0xFF,
            hdma3: 0xFF,
            hdma4: 0xFF,
            hdma5: 0xFF,
            rp: 0x3E,
            bcps: 0xC8,
            bcpd: 0xFF,
            ocps: 0xD0,
            ocpd: 0xFF,
            bg_palette_ram: [0xFF; 64],
            obj_palette_ram: [0xFF; 64],
            svbk: 0xF8,
            ie: 0x00,
            hdma_active: false,
            hdma_hblank_mode: false,
            hdma_src: 0,
            hdma_dst: 0,
            hdma_remaining: 0,
            double_speed: false,
            speed_switch_armed: false,
        }
    }

    /// Get the timer clock bit position based on TAC frequency
    pub fn timer_bit_pos(&self) -> u8 {
        match self.tac & 0x03 {
            0 => 9,  // 4096 Hz
            1 => 3,  // 262144 Hz
            2 => 5,  // 65536 Hz
            3 => 7,  // 16384 Hz
            _ => unreachable!(),
        }
    }

    pub fn timer_enabled(&self) -> bool {
        self.tac & 0x04 != 0
    }

    /// Update joypad register based on select lines
    pub fn update_joyp(&mut self) {
        let select = self.joyp & 0x30;
        let lower = match select {
            0x10 => self.joypad_buttons,
            0x20 => self.joypad_directions,
            0x00 => self.joypad_buttons & self.joypad_directions,
            _ => 0x0F,
        };
        self.joyp = select | (lower & 0x0F) | 0xC0;
    }

    /// Read GBC BG palette data
    pub fn read_bcpd(&self) -> u8 {
        let idx = (self.bcps & 0x3F) as usize;
        self.bg_palette_ram[idx]
    }

    /// Write GBC BG palette data
    pub fn write_bcpd(&mut self, val: u8) {
        let idx = (self.bcps & 0x3F) as usize;
        self.bg_palette_ram[idx] = val;
        if self.bcps & 0x80 != 0 {
            self.bcps = 0x80 | ((self.bcps + 1) & 0x3F);
        }
    }

    /// Read GBC OBJ palette data
    pub fn read_ocpd(&self) -> u8 {
        let idx = (self.ocps & 0x3F) as usize;
        self.obj_palette_ram[idx]
    }

    /// Write GBC OBJ palette data
    pub fn write_ocpd(&mut self, val: u8) {
        let idx = (self.ocps & 0x3F) as usize;
        self.obj_palette_ram[idx] = val;
        if self.ocps & 0x80 != 0 {
            self.ocps = 0x80 | ((self.ocps + 1) & 0x3F);
        }
    }
}
