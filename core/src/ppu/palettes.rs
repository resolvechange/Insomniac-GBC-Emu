/// Convert GBC 15-bit RGB (5-5-5) to 8-bit RGB
pub fn gbc_to_rgb(color: u16) -> [u8; 3] {
    let r5 = (color & 0x1F) as u8;
    let g5 = ((color >> 5) & 0x1F) as u8;
    let b5 = ((color >> 10) & 0x1F) as u8;
    // Color correction approximating GBC LCD
    // Using a simple linear scale; can be replaced with a matrix later
    let r = (r5 as u16 * 255 / 31) as u8;
    let g = (g5 as u16 * 255 / 31) as u8;
    let b = (b5 as u16 * 255 / 31) as u8;
    [r, g, b]
}

/// Read a 15-bit color from palette RAM (2 bytes, little-endian)
pub fn read_palette_color(palette_ram: &[u8], palette: u8, color_idx: u8) -> [u8; 3] {
    let offset = (palette as usize) * 8 + (color_idx as usize) * 2;
    if offset + 1 < palette_ram.len() {
        let lo = palette_ram[offset] as u16;
        let hi = palette_ram[offset + 1] as u16;
        gbc_to_rgb(lo | (hi << 8))
    } else {
        [0, 0, 0]
    }
}

/// DMG palette decode: map 2-bit color index through palette register
pub fn dmg_shade(palette_reg: u8, color_idx: u8) -> u8 {
    (palette_reg >> (color_idx * 2)) & 0x03
}

/// DMG grayscale shades
pub const DMG_COLORS: [[u8; 3]; 4] = [
    [255, 255, 255], // 0: White
    [170, 170, 170], // 1: Light gray
    [85, 85, 85],    // 2: Dark gray
    [0, 0, 0],       // 3: Black
];
