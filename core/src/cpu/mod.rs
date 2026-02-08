pub mod registers;
pub mod instructions;
pub mod timing;

use serde::{Deserialize, Serialize};
use registers::Registers;
use crate::memory::MemoryBus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CpuState {
    Running,
    Halted,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cpu {
    pub regs: Registers,
    pub state: CpuState,
    pub ime: bool,       // Interrupt master enable
    pub ime_pending: bool, // EI delayed enable
    pub halted_with_no_ime: bool,
    pub halt_bug: bool,  // HALT bug: next instruction read twice
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            regs: Registers::new(),
            state: CpuState::Running,
            ime: false,
            ime_pending: false,
            halted_with_no_ime: false,
            halt_bug: false,
        }
    }

    /// Execute one instruction, return T-cycles consumed
    pub fn step(&mut self, bus: &mut MemoryBus) -> u32 {
        // Handle EI delayed enable
        if self.ime_pending {
            self.ime_pending = false;
            self.ime = true;
        }

        if self.state == CpuState::Halted {
            return 4; // still ticking during HALT
        }

        if self.state == CpuState::Stopped {
            return 4;
        }

        let opcode = self.fetch_byte(bus);

        // HALT bug: PC doesn't increment for next fetch
        if self.halt_bug {
            self.halt_bug = false;
            self.regs.pc = self.regs.pc.wrapping_sub(1);
        }

        let cycles = self.execute(opcode, bus);
        cycles
    }

    fn fetch_byte(&mut self, bus: &MemoryBus) -> u8 {
        let val = bus.read(self.regs.pc);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        val
    }

    fn fetch_word(&mut self, bus: &MemoryBus) -> u16 {
        let lo = self.fetch_byte(bus) as u16;
        let hi = self.fetch_byte(bus) as u16;
        (hi << 8) | lo
    }

    fn push(&mut self, bus: &mut MemoryBus, val: u16) {
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        bus.write(self.regs.sp, (val >> 8) as u8);
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        bus.write(self.regs.sp, val as u8);
    }

    fn pop(&mut self, bus: &MemoryBus) -> u16 {
        let lo = bus.read(self.regs.sp) as u16;
        self.regs.sp = self.regs.sp.wrapping_add(1);
        let hi = bus.read(self.regs.sp) as u16;
        self.regs.sp = self.regs.sp.wrapping_add(1);
        (hi << 8) | lo
    }

    /// Handle pending interrupts, returns cycles consumed (0 if none)
    pub fn handle_interrupts(&mut self, bus: &mut MemoryBus) -> u32 {
        let pending = bus.io.if_reg & bus.io.ie & 0x1F;
        if pending == 0 {
            return 0;
        }

        // Any pending interrupt wakes from HALT regardless of IME
        let was_halted = self.state == CpuState::Halted;
        if was_halted {
            self.state = CpuState::Running;
        }

        if !self.ime {
            // Wake-up from HALT costs cycles even if interrupt isn't serviced
            return if was_halted { 4 } else { 0 };
        }

        // Service highest priority interrupt
        self.ime = false;
        let bit = pending.trailing_zeros();
        bus.io.if_reg &= !(1 << bit);

        let vector: u16 = match bit {
            0 => 0x0040, // VBlank
            1 => 0x0048, // LCD STAT
            2 => 0x0050, // Timer
            3 => 0x0058, // Serial
            4 => 0x0060, // Joypad
            _ => unreachable!(),
        };

        self.push(bus, self.regs.pc);
        self.regs.pc = vector;
        20
    }

    /// Read value from register index (used by CB and ALU ops)
    fn read_r8(&self, bus: &MemoryBus, idx: u8) -> u8 {
        match idx {
            0 => self.regs.b,
            1 => self.regs.c,
            2 => self.regs.d,
            3 => self.regs.e,
            4 => self.regs.h,
            5 => self.regs.l,
            6 => bus.read(self.regs.hl()),
            7 => self.regs.a,
            _ => unreachable!(),
        }
    }

    fn write_r8(&mut self, bus: &mut MemoryBus, idx: u8, val: u8) {
        match idx {
            0 => self.regs.b = val,
            1 => self.regs.c = val,
            2 => self.regs.d = val,
            3 => self.regs.e = val,
            4 => self.regs.h = val,
            5 => self.regs.l = val,
            6 => bus.write(self.regs.hl(), val),
            7 => self.regs.a = val,
            _ => unreachable!(),
        }
    }

    /// Execute a single opcode, return T-cycles
    fn execute(&mut self, opcode: u8, bus: &mut MemoryBus) -> u32 {
        instructions::execute(self, bus, opcode)
    }
}
