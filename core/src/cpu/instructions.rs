use super::Cpu;
use super::registers::Flag;
use super::timing::{OPCODE_CYCLES, CB_OPCODE_CYCLES, BRANCH_EXTRA_CYCLES};
use crate::memory::MemoryBus;
use super::CpuState;

pub fn execute(cpu: &mut Cpu, bus: &mut MemoryBus, opcode: u8) -> u32 {
    let base_cycles = OPCODE_CYCLES[opcode as usize] as u32;

    match opcode {
        // NOP
        0x00 => {}

        // LD r16, imm16
        0x01 => { let v = cpu.fetch_word(bus); cpu.regs.set_bc(v); }
        0x11 => { let v = cpu.fetch_word(bus); cpu.regs.set_de(v); }
        0x21 => { let v = cpu.fetch_word(bus); cpu.regs.set_hl(v); }
        0x31 => { cpu.regs.sp = cpu.fetch_word(bus); }

        // LD (r16), A
        0x02 => bus.write(cpu.regs.bc(), cpu.regs.a),
        0x12 => bus.write(cpu.regs.de(), cpu.regs.a),
        0x22 => { let hl = cpu.regs.hl(); bus.write(hl, cpu.regs.a); cpu.regs.set_hl(hl.wrapping_add(1)); }
        0x32 => { let hl = cpu.regs.hl(); bus.write(hl, cpu.regs.a); cpu.regs.set_hl(hl.wrapping_sub(1)); }

        // INC r16
        0x03 => cpu.regs.set_bc(cpu.regs.bc().wrapping_add(1)),
        0x13 => cpu.regs.set_de(cpu.regs.de().wrapping_add(1)),
        0x23 => cpu.regs.set_hl(cpu.regs.hl().wrapping_add(1)),
        0x33 => cpu.regs.sp = cpu.regs.sp.wrapping_add(1),

        // INC r8
        0x04 => cpu.regs.b = inc8(cpu, cpu.regs.b),
        0x0C => cpu.regs.c = inc8(cpu, cpu.regs.c),
        0x14 => cpu.regs.d = inc8(cpu, cpu.regs.d),
        0x1C => cpu.regs.e = inc8(cpu, cpu.regs.e),
        0x24 => cpu.regs.h = inc8(cpu, cpu.regs.h),
        0x2C => cpu.regs.l = inc8(cpu, cpu.regs.l),
        0x34 => {
            let addr = cpu.regs.hl();
            let v = inc8(cpu, bus.read(addr));
            bus.write(addr, v);
        }
        0x3C => cpu.regs.a = inc8(cpu, cpu.regs.a),

        // DEC r8
        0x05 => cpu.regs.b = dec8(cpu, cpu.regs.b),
        0x0D => cpu.regs.c = dec8(cpu, cpu.regs.c),
        0x15 => cpu.regs.d = dec8(cpu, cpu.regs.d),
        0x1D => cpu.regs.e = dec8(cpu, cpu.regs.e),
        0x25 => cpu.regs.h = dec8(cpu, cpu.regs.h),
        0x2D => cpu.regs.l = dec8(cpu, cpu.regs.l),
        0x35 => {
            let addr = cpu.regs.hl();
            let v = dec8(cpu, bus.read(addr));
            bus.write(addr, v);
        }
        0x3D => cpu.regs.a = dec8(cpu, cpu.regs.a),

        // LD r8, imm8
        0x06 => cpu.regs.b = cpu.fetch_byte(bus),
        0x0E => cpu.regs.c = cpu.fetch_byte(bus),
        0x16 => cpu.regs.d = cpu.fetch_byte(bus),
        0x1E => cpu.regs.e = cpu.fetch_byte(bus),
        0x26 => cpu.regs.h = cpu.fetch_byte(bus),
        0x2E => cpu.regs.l = cpu.fetch_byte(bus),
        0x36 => { let v = cpu.fetch_byte(bus); bus.write(cpu.regs.hl(), v); }
        0x3E => cpu.regs.a = cpu.fetch_byte(bus),

        // RLCA, RLA, RRCA, RRA
        0x07 => { // RLCA
            let c = cpu.regs.a >> 7;
            cpu.regs.a = (cpu.regs.a << 1) | c;
            cpu.regs.set_flag(Flag::Z, false);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, c != 0);
        }
        0x17 => { // RLA
            let c = cpu.regs.flag_c() as u8;
            let new_c = cpu.regs.a >> 7;
            cpu.regs.a = (cpu.regs.a << 1) | c;
            cpu.regs.set_flag(Flag::Z, false);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, new_c != 0);
        }
        0x0F => { // RRCA
            let c = cpu.regs.a & 1;
            cpu.regs.a = (cpu.regs.a >> 1) | (c << 7);
            cpu.regs.set_flag(Flag::Z, false);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, c != 0);
        }
        0x1F => { // RRA
            let c = cpu.regs.flag_c() as u8;
            let new_c = cpu.regs.a & 1;
            cpu.regs.a = (cpu.regs.a >> 1) | (c << 7);
            cpu.regs.set_flag(Flag::Z, false);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, new_c != 0);
        }

        // LD (imm16), SP
        0x08 => {
            let addr = cpu.fetch_word(bus);
            bus.write16(addr, cpu.regs.sp);
        }

        // ADD HL, r16
        0x09 => add_hl(cpu, cpu.regs.bc()),
        0x19 => add_hl(cpu, cpu.regs.de()),
        0x29 => add_hl(cpu, cpu.regs.hl()),
        0x39 => add_hl(cpu, cpu.regs.sp),

        // LD A, (r16)
        0x0A => cpu.regs.a = bus.read(cpu.regs.bc()),
        0x1A => cpu.regs.a = bus.read(cpu.regs.de()),
        0x2A => { let hl = cpu.regs.hl(); cpu.regs.a = bus.read(hl); cpu.regs.set_hl(hl.wrapping_add(1)); }
        0x3A => { let hl = cpu.regs.hl(); cpu.regs.a = bus.read(hl); cpu.regs.set_hl(hl.wrapping_sub(1)); }

        // DEC r16
        0x0B => cpu.regs.set_bc(cpu.regs.bc().wrapping_sub(1)),
        0x1B => cpu.regs.set_de(cpu.regs.de().wrapping_sub(1)),
        0x2B => cpu.regs.set_hl(cpu.regs.hl().wrapping_sub(1)),
        0x3B => cpu.regs.sp = cpu.regs.sp.wrapping_sub(1),

        // DAA
        0x27 => {
            let mut a = cpu.regs.a as i16;
            let mut set_carry = false;
            if !cpu.regs.flag_n() {
                if cpu.regs.flag_h() || (a & 0x0F) > 9 { a += 0x06; }
                if cpu.regs.flag_c() || a > 0x9F {
                    a += 0x60;
                    set_carry = true;
                }
            } else {
                if cpu.regs.flag_h() { a = (a.wrapping_sub(6)) & 0xFF; }
                if cpu.regs.flag_c() { a = a.wrapping_sub(0x60); }
            }
            cpu.regs.a = a as u8;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::H, false);
            if set_carry { cpu.regs.set_flag(Flag::C, true); }
        }

        // CPL
        0x2F => {
            cpu.regs.a = !cpu.regs.a;
            cpu.regs.set_flag(Flag::N, true);
            cpu.regs.set_flag(Flag::H, true);
        }

        // SCF
        0x37 => {
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, true);
        }

        // CCF
        0x3F => {
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, !cpu.regs.flag_c());
        }

        // STOP
        0x10 => {
            let _ = cpu.fetch_byte(bus); // consume next byte
            if bus.io.speed_switch_armed {
                bus.io.double_speed = !bus.io.double_speed;
                bus.io.speed_switch_armed = false;
            } else {
                cpu.state = CpuState::Stopped;
            }
        }

        // JR
        0x18 => {
            let offset = cpu.fetch_byte(bus) as i8;
            cpu.regs.pc = cpu.regs.pc.wrapping_add(offset as u16);
        }
        // JR cc
        0x20 | 0x28 | 0x30 | 0x38 => {
            let offset = cpu.fetch_byte(bus) as i8;
            let cond = match opcode {
                0x20 => !cpu.regs.flag_z(),
                0x28 => cpu.regs.flag_z(),
                0x30 => !cpu.regs.flag_c(),
                0x38 => cpu.regs.flag_c(),
                _ => unreachable!(),
            };
            if cond {
                cpu.regs.pc = cpu.regs.pc.wrapping_add(offset as u16);
                return base_cycles + BRANCH_EXTRA_CYCLES[opcode as usize] as u32;
            }
        }

        // HALT
        0x76 => {
            if cpu.ime {
                cpu.state = CpuState::Halted;
            } else if bus.io.if_reg & bus.io.ie & 0x1F != 0 {
                // HALT bug
                cpu.halt_bug = true;
            } else {
                cpu.state = CpuState::Halted;
                cpu.halted_with_no_ime = true;
            }
        }

        // LD r8, r8 block (0x40-0x7F minus 0x76=HALT)
        0x40..=0x75 | 0x77..=0x7F => {
            let dst = (opcode >> 3) & 7;
            let src = opcode & 7;
            let val = cpu.read_r8(bus, src);
            cpu.write_r8(bus, dst, val);
        }

        // ALU A, r8 block (0x80-0xBF)
        0x80..=0xBF => {
            let op = (opcode >> 3) & 7;
            let src = opcode & 7;
            let val = cpu.read_r8(bus, src);
            alu_op(cpu, op, val);
        }

        // ALU A, imm8
        0xC6 => { let v = cpu.fetch_byte(bus); alu_op(cpu, 0, v); } // ADD
        0xCE => { let v = cpu.fetch_byte(bus); alu_op(cpu, 1, v); } // ADC
        0xD6 => { let v = cpu.fetch_byte(bus); alu_op(cpu, 2, v); } // SUB
        0xDE => { let v = cpu.fetch_byte(bus); alu_op(cpu, 3, v); } // SBC
        0xE6 => { let v = cpu.fetch_byte(bus); alu_op(cpu, 4, v); } // AND
        0xEE => { let v = cpu.fetch_byte(bus); alu_op(cpu, 5, v); } // XOR
        0xF6 => { let v = cpu.fetch_byte(bus); alu_op(cpu, 6, v); } // OR
        0xFE => { let v = cpu.fetch_byte(bus); alu_op(cpu, 7, v); } // CP

        // POP r16
        0xC1 => { let v = cpu.pop(bus); cpu.regs.set_bc(v); }
        0xD1 => { let v = cpu.pop(bus); cpu.regs.set_de(v); }
        0xE1 => { let v = cpu.pop(bus); cpu.regs.set_hl(v); }
        0xF1 => { let v = cpu.pop(bus); cpu.regs.set_af(v); }

        // PUSH r16
        0xC5 => cpu.push(bus, cpu.regs.bc()),
        0xD5 => cpu.push(bus, cpu.regs.de()),
        0xE5 => cpu.push(bus, cpu.regs.hl()),
        0xF5 => cpu.push(bus, cpu.regs.af()),

        // JP imm16
        0xC3 => { cpu.regs.pc = cpu.fetch_word(bus); }

        // JP cc, imm16
        0xC2 | 0xCA | 0xD2 | 0xDA => {
            let addr = cpu.fetch_word(bus);
            let cond = match opcode {
                0xC2 => !cpu.regs.flag_z(),
                0xCA => cpu.regs.flag_z(),
                0xD2 => !cpu.regs.flag_c(),
                0xDA => cpu.regs.flag_c(),
                _ => unreachable!(),
            };
            if cond {
                cpu.regs.pc = addr;
                return base_cycles + BRANCH_EXTRA_CYCLES[opcode as usize] as u32;
            }
        }

        // CALL imm16
        0xCD => {
            let addr = cpu.fetch_word(bus);
            cpu.push(bus, cpu.regs.pc);
            cpu.regs.pc = addr;
        }

        // CALL cc, imm16
        0xC4 | 0xCC | 0xD4 | 0xDC => {
            let addr = cpu.fetch_word(bus);
            let cond = match opcode {
                0xC4 => !cpu.regs.flag_z(),
                0xCC => cpu.regs.flag_z(),
                0xD4 => !cpu.regs.flag_c(),
                0xDC => cpu.regs.flag_c(),
                _ => unreachable!(),
            };
            if cond {
                cpu.push(bus, cpu.regs.pc);
                cpu.regs.pc = addr;
                return base_cycles + BRANCH_EXTRA_CYCLES[opcode as usize] as u32;
            }
        }

        // RET
        0xC9 => { cpu.regs.pc = cpu.pop(bus); }

        // RETI
        0xD9 => {
            cpu.regs.pc = cpu.pop(bus);
            cpu.ime = true;
        }

        // RET cc
        0xC0 | 0xC8 | 0xD0 | 0xD8 => {
            let cond = match opcode {
                0xC0 => !cpu.regs.flag_z(),
                0xC8 => cpu.regs.flag_z(),
                0xD0 => !cpu.regs.flag_c(),
                0xD8 => cpu.regs.flag_c(),
                _ => unreachable!(),
            };
            if cond {
                cpu.regs.pc = cpu.pop(bus);
                return base_cycles + BRANCH_EXTRA_CYCLES[opcode as usize] as u32;
            }
        }

        // RST
        0xC7 => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x00; }
        0xCF => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x08; }
        0xD7 => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x10; }
        0xDF => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x18; }
        0xE7 => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x20; }
        0xEF => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x28; }
        0xF7 => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x30; }
        0xFF => { cpu.push(bus, cpu.regs.pc); cpu.regs.pc = 0x38; }

        // JP HL
        0xE9 => cpu.regs.pc = cpu.regs.hl(),

        // LD SP, HL
        0xF9 => cpu.regs.sp = cpu.regs.hl(),

        // LD HL, SP+i8
        0xF8 => {
            let offset = cpu.fetch_byte(bus) as i8 as i16 as u16;
            let sp = cpu.regs.sp;
            let result = sp.wrapping_add(offset);
            cpu.regs.set_hl(result);
            cpu.regs.set_flag(Flag::Z, false);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, (sp ^ offset ^ result) & 0x10 != 0);
            cpu.regs.set_flag(Flag::C, (sp ^ offset ^ result) & 0x100 != 0);
        }

        // ADD SP, i8
        0xE8 => {
            let offset = cpu.fetch_byte(bus) as i8 as i16 as u16;
            let sp = cpu.regs.sp;
            let result = sp.wrapping_add(offset);
            cpu.regs.set_flag(Flag::Z, false);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, (sp ^ offset ^ result) & 0x10 != 0);
            cpu.regs.set_flag(Flag::C, (sp ^ offset ^ result) & 0x100 != 0);
            cpu.regs.sp = result;
        }

        // LDH (imm8), A / LDH A, (imm8)
        0xE0 => { let addr = 0xFF00 | cpu.fetch_byte(bus) as u16; bus.write(addr, cpu.regs.a); }
        0xF0 => { let addr = 0xFF00 | cpu.fetch_byte(bus) as u16; cpu.regs.a = bus.read(addr); }

        // LD (C), A / LD A, (C)
        0xE2 => bus.write(0xFF00 | cpu.regs.c as u16, cpu.regs.a),
        0xF2 => cpu.regs.a = bus.read(0xFF00 | cpu.regs.c as u16),

        // LD (imm16), A / LD A, (imm16)
        0xEA => { let addr = cpu.fetch_word(bus); bus.write(addr, cpu.regs.a); }
        0xFA => { let addr = cpu.fetch_word(bus); cpu.regs.a = bus.read(addr); }

        // DI / EI
        0xF3 => { cpu.ime = false; cpu.ime_pending = false; }
        0xFB => { cpu.ime_pending = true; }

        // CB prefix
        0xCB => {
            let cb_opcode = cpu.fetch_byte(bus);
            execute_cb(cpu, bus, cb_opcode);
            return CB_OPCODE_CYCLES[cb_opcode as usize] as u32;
        }

        // Undefined opcodes
        0xD3 | 0xDB | 0xDD | 0xE3 | 0xE4 | 0xEB | 0xEC | 0xED | 0xF4 | 0xFC | 0xFD => {
            // These are undefined on the SM83; just consume cycles
        }
    }

    base_cycles
}

fn execute_cb(cpu: &mut Cpu, bus: &mut MemoryBus, opcode: u8) {
    let reg_idx = opcode & 0x07;
    let val = cpu.read_r8(bus, reg_idx);

    let result = match opcode >> 3 {
        // Rotates and shifts
        0 => { // RLC
            let c = val >> 7;
            let r = (val << 1) | c;
            cpu.regs.set_flag(Flag::C, c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        1 => { // RRC
            let c = val & 1;
            let r = (val >> 1) | (c << 7);
            cpu.regs.set_flag(Flag::C, c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        2 => { // RL
            let c = cpu.regs.flag_c() as u8;
            let new_c = val >> 7;
            let r = (val << 1) | c;
            cpu.regs.set_flag(Flag::C, new_c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        3 => { // RR
            let c = cpu.regs.flag_c() as u8;
            let new_c = val & 1;
            let r = (val >> 1) | (c << 7);
            cpu.regs.set_flag(Flag::C, new_c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        4 => { // SLA
            let c = val >> 7;
            let r = val << 1;
            cpu.regs.set_flag(Flag::C, c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        5 => { // SRA
            let c = val & 1;
            let r = (val >> 1) | (val & 0x80);
            cpu.regs.set_flag(Flag::C, c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        6 => { // SWAP
            let r = (val >> 4) | (val << 4);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, false);
            Some(r)
        }
        7 => { // SRL
            let c = val & 1;
            let r = val >> 1;
            cpu.regs.set_flag(Flag::C, c != 0);
            cpu.regs.set_flag(Flag::Z, r == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            Some(r)
        }
        // BIT
        8..=15 => {
            let bit = (opcode >> 3) & 7; // bit 0-7
            cpu.regs.set_flag(Flag::Z, val & (1 << bit) == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, true);
            None // BIT doesn't write back
        }
        // RES
        16..=23 => {
            let bit = (opcode >> 3) & 7;
            Some(val & !(1 << bit))
        }
        // SET
        24..=31 => {
            let bit = (opcode >> 3) & 7;
            Some(val | (1 << bit))
        }
        _ => unreachable!(),
    };

    if let Some(r) = result {
        cpu.write_r8(bus, reg_idx, r);
    }
}

fn inc8(cpu: &mut Cpu, val: u8) -> u8 {
    let r = val.wrapping_add(1);
    cpu.regs.set_flag(Flag::Z, r == 0);
    cpu.regs.set_flag(Flag::N, false);
    cpu.regs.set_flag(Flag::H, (val & 0x0F) + 1 > 0x0F);
    r
}

fn dec8(cpu: &mut Cpu, val: u8) -> u8 {
    let r = val.wrapping_sub(1);
    cpu.regs.set_flag(Flag::Z, r == 0);
    cpu.regs.set_flag(Flag::N, true);
    cpu.regs.set_flag(Flag::H, val & 0x0F == 0);
    r
}

fn add_hl(cpu: &mut Cpu, val: u16) {
    let hl = cpu.regs.hl();
    let result = hl as u32 + val as u32;
    cpu.regs.set_flag(Flag::N, false);
    cpu.regs.set_flag(Flag::H, (hl ^ val ^ result as u16) & 0x1000 != 0);
    cpu.regs.set_flag(Flag::C, result > 0xFFFF);
    cpu.regs.set_hl(result as u16);
}

fn alu_op(cpu: &mut Cpu, op: u8, val: u8) {
    match op {
        0 => { // ADD
            let a = cpu.regs.a;
            let result = a as u16 + val as u16;
            cpu.regs.a = result as u8;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, (a & 0xF) + (val & 0xF) > 0xF);
            cpu.regs.set_flag(Flag::C, result > 0xFF);
        }
        1 => { // ADC
            let a = cpu.regs.a;
            let c = cpu.regs.flag_c() as u8;
            let result = a as u16 + val as u16 + c as u16;
            cpu.regs.a = result as u8;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, (a & 0xF) + (val & 0xF) + c > 0xF);
            cpu.regs.set_flag(Flag::C, result > 0xFF);
        }
        2 => { // SUB
            let a = cpu.regs.a;
            let result = a.wrapping_sub(val);
            cpu.regs.set_flag(Flag::Z, result == 0);
            cpu.regs.set_flag(Flag::N, true);
            cpu.regs.set_flag(Flag::H, (a & 0xF) < (val & 0xF));
            cpu.regs.set_flag(Flag::C, a < val);
            cpu.regs.a = result;
        }
        3 => { // SBC
            let a = cpu.regs.a;
            let c = cpu.regs.flag_c() as u8;
            let result = (a as i16) - (val as i16) - (c as i16);
            cpu.regs.a = result as u8;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::N, true);
            cpu.regs.set_flag(Flag::H, (a & 0xF).wrapping_sub(val & 0xF).wrapping_sub(c) > 0x0F);
            cpu.regs.set_flag(Flag::C, result < 0);
        }
        4 => { // AND
            cpu.regs.a &= val;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, true);
            cpu.regs.set_flag(Flag::C, false);
        }
        5 => { // XOR
            cpu.regs.a ^= val;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, false);
        }
        6 => { // OR
            cpu.regs.a |= val;
            cpu.regs.set_flag(Flag::Z, cpu.regs.a == 0);
            cpu.regs.set_flag(Flag::N, false);
            cpu.regs.set_flag(Flag::H, false);
            cpu.regs.set_flag(Flag::C, false);
        }
        7 => { // CP
            let a = cpu.regs.a;
            cpu.regs.set_flag(Flag::Z, a == val);
            cpu.regs.set_flag(Flag::N, true);
            cpu.regs.set_flag(Flag::H, (a & 0xF) < (val & 0xF));
            cpu.regs.set_flag(Flag::C, a < val);
        }
        _ => unreachable!(),
    }
}
