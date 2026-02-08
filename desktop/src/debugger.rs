use egui::{Ui, Window};
use gbc_core::Emulator;

pub struct Debugger {
    pub breakpoints: Vec<u16>,
    pub new_bp_text: String,
    pub memory_addr: String,
    pub memory_start: u16,
    pub hit_breakpoint: bool,
}

impl Debugger {
    pub fn new() -> Self {
        Self {
            breakpoints: Vec::new(),
            new_bp_text: String::new(),
            memory_addr: String::from("0000"),
            memory_start: 0,
            hit_breakpoint: false,
        }
    }

    pub fn check_breakpoint(&mut self, pc: u16) -> bool {
        if self.breakpoints.contains(&pc) {
            self.hit_breakpoint = true;
            true
        } else {
            false
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, emu: &Emulator) {
        Window::new("Debugger").show(ctx, |ui| {
            self.show_registers(ui, emu);
            ui.separator();
            self.show_breakpoints(ui);
            ui.separator();
            self.show_disassembly(ui, emu);
            ui.separator();
            self.show_memory(ui, emu);
        });
    }

    fn show_registers(&self, ui: &mut Ui, emu: &Emulator) {
        ui.heading("Registers");
        let r = &emu.cpu.regs;
        ui.monospace(format!(
            "AF={:04X}  BC={:04X}  DE={:04X}  HL={:04X}",
            r.af(), r.bc(), r.de(), r.hl()
        ));
        ui.monospace(format!("SP={:04X}  PC={:04X}", r.sp, r.pc));
        ui.monospace(format!(
            "Flags: Z={} N={} H={} C={}",
            r.flag_z() as u8, r.flag_n() as u8, r.flag_h() as u8, r.flag_c() as u8
        ));
        ui.monospace(format!(
            "IME={} IE={:02X} IF={:02X} LCDC={:02X} STAT={:02X} LY={:02X}",
            emu.cpu.ime as u8, emu.bus.io.ie, emu.bus.io.if_reg,
            emu.bus.io.lcdc, emu.bus.io.stat, emu.bus.io.ly
        ));
    }

    fn show_breakpoints(&mut self, ui: &mut Ui) {
        ui.heading("Breakpoints");
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.new_bp_text);
            if ui.button("Add").clicked() {
                if let Ok(addr) = u16::from_str_radix(&self.new_bp_text, 16) {
                    if !self.breakpoints.contains(&addr) {
                        self.breakpoints.push(addr);
                    }
                }
                self.new_bp_text.clear();
            }
        });
        let mut to_remove = None;
        for (i, &bp) in self.breakpoints.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.monospace(format!("{:04X}", bp));
                if ui.button("X").clicked() { to_remove = Some(i); }
            });
        }
        if let Some(i) = to_remove { self.breakpoints.remove(i); }
    }

    fn show_disassembly(&self, ui: &mut Ui, emu: &Emulator) {
        ui.heading("Disassembly");
        let mut pc = emu.cpu.regs.pc;
        for _ in 0..16 {
            let opcode = emu.bus.read(pc);
            let mnemonic = disassemble(opcode, pc, &emu.bus);
            let prefix = if pc == emu.cpu.regs.pc { ">" } else { " " };
            ui.monospace(format!("{} {:04X}: {:02X}  {}", prefix, pc, opcode, mnemonic));
            pc = pc.wrapping_add(instruction_size(opcode) as u16);
        }
    }

    fn show_memory(&mut self, ui: &mut Ui, emu: &Emulator) {
        ui.heading("Memory");
        ui.horizontal(|ui| {
            ui.label("Address:");
            if ui.text_edit_singleline(&mut self.memory_addr).lost_focus() {
                if let Ok(addr) = u16::from_str_radix(&self.memory_addr, 16) {
                    self.memory_start = addr;
                }
            }
        });
        for row in 0..16 {
            let addr = self.memory_start.wrapping_add(row * 16);
            let mut line = format!("{:04X}: ", addr);
            for col in 0..16 {
                let byte = emu.bus.read(addr.wrapping_add(col));
                line.push_str(&format!("{:02X} ", byte));
            }
            // ASCII
            line.push(' ');
            for col in 0..16 {
                let byte = emu.bus.read(addr.wrapping_add(col));
                let c = if byte >= 0x20 && byte < 0x7F { byte as char } else { '.' };
                line.push(c);
            }
            ui.monospace(line);
        }
    }
}

fn instruction_size(opcode: u8) -> u8 {
    match opcode {
        0xCB => 2,
        0x01 | 0x08 | 0x11 | 0x21 | 0x31 | 0xC2 | 0xC3 | 0xC4 | 0xCA | 0xCC |
        0xCD | 0xD2 | 0xD4 | 0xDA | 0xDC | 0xEA | 0xFA => 3,
        0x06 | 0x0E | 0x16 | 0x1E | 0x20 | 0x26 | 0x28 | 0x2E | 0x30 | 0x36 |
        0x38 | 0x3E | 0xC6 | 0xCE | 0xD6 | 0xDE | 0xE0 | 0xE6 | 0xE8 | 0xEE |
        0xF0 | 0xF6 | 0xF8 | 0xFE | 0x18 | 0x10 => 2,
        _ => 1,
    }
}

fn disassemble(opcode: u8, _pc: u16, _bus: &gbc_core::memory::MemoryBus) -> &'static str {
    match opcode {
        0x00 => "NOP", 0x76 => "HALT", 0x10 => "STOP",
        0xF3 => "DI", 0xFB => "EI",
        0xC9 => "RET", 0xD9 => "RETI",
        0xC3 => "JP nn", 0xCD => "CALL nn",
        0xCB => "CB xx",
        0x3E => "LD A,n", 0x06 => "LD B,n", 0x0E => "LD C,n",
        0x18 => "JR e", 0x20 => "JR NZ,e", 0x28 => "JR Z,e",
        _ => "??",
    }
}
