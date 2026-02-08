/// Base cycle counts for non-CB opcodes (in T-cycles, normal speed).
/// Branch instructions use the shorter count here; caller adds extra when branch taken.
pub static OPCODE_CYCLES: [u8; 256] = [
    //  0   1   2   3   4   5   6   7   8   9   A   B   C   D   E   F
        4, 12,  8,  8,  4,  4,  8,  4, 20,  8,  8,  8,  4,  4,  8,  4, // 0x
        4, 12,  8,  8,  4,  4,  8,  4, 12,  8,  8,  8,  4,  4,  8,  4, // 1x
        8, 12,  8,  8,  4,  4,  8,  4,  8,  8,  8,  8,  4,  4,  8,  4, // 2x
        8, 12,  8,  8, 12, 12, 12,  4,  8,  8,  8,  8,  4,  4,  8,  4, // 3x
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // 4x
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // 5x
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // 6x
        8,  8,  8,  8,  8,  8,  4,  8,  4,  4,  4,  4,  4,  4,  8,  4, // 7x
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // 8x
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // 9x
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // Ax
        4,  4,  4,  4,  4,  4,  8,  4,  4,  4,  4,  4,  4,  4,  8,  4, // Bx
        8, 12, 12, 16, 12, 16,  8, 16,  8, 16, 12,  4, 12, 24,  8, 16, // Cx
        8, 12, 12,  4, 12, 16,  8, 16,  8, 16, 12,  4, 12,  4,  8, 16, // Dx (0xD3, 0xDB, 0xDD undefined)
       12, 12,  8,  4,  4, 16,  8, 16, 16,  4, 16,  4,  4,  4,  8, 16, // Ex (0xE3, 0xE4, 0xEB, 0xEC, 0xED undefined)
       12, 12,  8,  4,  4, 16,  8, 16, 12,  8, 16,  4,  4,  4,  8, 16, // Fx (0xF4, 0xFC, 0xFD undefined)
];

/// CB-prefixed opcodes all take 8 cycles, except (HL) variants which take 16.
pub static CB_OPCODE_CYCLES: [u8; 256] = {
    let mut table = [8u8; 256];
    let mut i = 0;
    while i < 256 {
        // (HL) is encoded as register index 6 in the low 3 bits
        if i & 0x07 == 6 {
            // BIT b,(HL) is 12, others (HL) are 16
            if i & 0xC0 == 0x40 {
                table[i] = 12;
            } else {
                table[i] = 16;
            }
        }
        i += 1;
    }
    table
};

/// Extra cycles added when a conditional branch is taken.
pub static BRANCH_EXTRA_CYCLES: [u8; 256] = {
    let mut table = [0u8; 256];
    // JR cc: 0x20,0x28,0x30,0x38 → +4
    table[0x20] = 4; table[0x28] = 4; table[0x30] = 4; table[0x38] = 4;
    // JP cc: 0xC2,0xCA,0xD2,0xDA → +4
    table[0xC2] = 4; table[0xCA] = 4; table[0xD2] = 4; table[0xDA] = 4;
    // CALL cc: 0xC4,0xCC,0xD4,0xDC → +12
    table[0xC4] = 12; table[0xCC] = 12; table[0xD4] = 12; table[0xDC] = 12;
    // RET cc: 0xC0,0xC8,0xD0,0xD8 → +12
    table[0xC0] = 12; table[0xC8] = 12; table[0xD0] = 12; table[0xD8] = 12;
    table
};
