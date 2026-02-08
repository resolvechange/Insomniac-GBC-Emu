use serde::{Deserialize, Serialize};

/// CPU flag bits in the F register
#[derive(Debug, Clone, Copy)]
pub enum Flag {
    Z = 7, // Zero
    N = 6, // Subtract
    H = 5, // Half-carry
    C = 4, // Carry
}

/// SM83 register file: 8 8-bit registers (A,F,B,C,D,E,H,L) + SP + PC
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Registers {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
}

impl Registers {
    pub fn new() -> Self {
        // Post-boot ROM values for CGB
        Self {
            a: 0x11,
            f: 0xB0,
            b: 0x00,
            c: 0x13,
            d: 0x00,
            e: 0xD8,
            h: 0x01,
            l: 0x4D,
            sp: 0xFFFE,
            pc: 0x0100,
        }
    }

    // 16-bit register pair accessors
    pub fn af(&self) -> u16 {
        (self.a as u16) << 8 | self.f as u16
    }
    pub fn set_af(&mut self, val: u16) {
        self.a = (val >> 8) as u8;
        self.f = (val & 0xF0) as u8; // lower 4 bits always 0
    }
    pub fn bc(&self) -> u16 {
        (self.b as u16) << 8 | self.c as u16
    }
    pub fn set_bc(&mut self, val: u16) {
        self.b = (val >> 8) as u8;
        self.c = val as u8;
    }
    pub fn de(&self) -> u16 {
        (self.d as u16) << 8 | self.e as u16
    }
    pub fn set_de(&mut self, val: u16) {
        self.d = (val >> 8) as u8;
        self.e = val as u8;
    }
    pub fn hl(&self) -> u16 {
        (self.h as u16) << 8 | self.l as u16
    }
    pub fn set_hl(&mut self, val: u16) {
        self.h = (val >> 8) as u8;
        self.l = val as u8;
    }

    // Flag helpers
    pub fn get_flag(&self, flag: Flag) -> bool {
        (self.f >> flag as u8) & 1 != 0
    }
    pub fn set_flag(&mut self, flag: Flag, val: bool) {
        if val {
            self.f |= 1 << flag as u8;
        } else {
            self.f &= !(1 << flag as u8);
        }
    }
    pub fn flag_z(&self) -> bool {
        self.get_flag(Flag::Z)
    }
    pub fn flag_n(&self) -> bool {
        self.get_flag(Flag::N)
    }
    pub fn flag_h(&self) -> bool {
        self.get_flag(Flag::H)
    }
    pub fn flag_c(&self) -> bool {
        self.get_flag(Flag::C)
    }
}
