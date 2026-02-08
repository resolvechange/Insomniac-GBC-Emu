use crate::memory::MemoryBus;
use super::palettes;

pub const SCREEN_WIDTH: usize = 160;
pub const SCREEN_HEIGHT: usize = 144;

/// Render one scanline into the framebuffer
pub fn render_scanline(bus: &MemoryBus, framebuffer: &mut [u8], line: u8, is_cgb: bool) {
    let lcdc = bus.io.lcdc;
    let line_offset = line as usize * SCREEN_WIDTH * 3;

    // Clear line priority buffer (for sprite priority decisions)
    let mut bg_priority = [false; SCREEN_WIDTH]; // true if BG pixel is non-zero
    let mut bg_colors = [0u8; SCREEN_WIDTH]; // color index for priority

    // BG enabled (on CGB, bit 0 = master priority)
    if lcdc & 0x01 != 0 || is_cgb {
        render_bg_line(bus, framebuffer, line, line_offset, is_cgb, &mut bg_priority, &mut bg_colors);
    } else {
        // BG disabled: white
        for x in 0..SCREEN_WIDTH {
            let idx = line_offset + x * 3;
            framebuffer[idx] = 255;
            framebuffer[idx + 1] = 255;
            framebuffer[idx + 2] = 255;
        }
    }

    // Window
    if lcdc & 0x20 != 0 {
        render_window_line(bus, framebuffer, line, line_offset, is_cgb, &mut bg_priority, &mut bg_colors);
    }

    // Sprites
    if lcdc & 0x02 != 0 {
        render_sprites_line(bus, framebuffer, line, line_offset, is_cgb, &bg_priority, &bg_colors);
    }
}

fn render_bg_line(
    bus: &MemoryBus, fb: &mut [u8], line: u8, line_offset: usize, is_cgb: bool,
    bg_priority: &mut [bool; SCREEN_WIDTH], bg_colors: &mut [u8; SCREEN_WIDTH],
) {
    let lcdc = bus.io.lcdc;
    let scy = bus.io.scy;
    let scx = bus.io.scx;

    let tile_data_base: usize = if lcdc & 0x10 != 0 { 0x0000 } else { 0x0800 };
    let tile_map_base: usize = if lcdc & 0x08 != 0 { 0x1C00 } else { 0x1800 };
    let signed_tile = lcdc & 0x10 == 0;

    let y = line.wrapping_add(scy);
    let tile_row = (y / 8) as usize;
    let pixel_y = (y % 8) as usize;

    for screen_x in 0..SCREEN_WIDTH {
        let x = (screen_x as u8).wrapping_add(scx);
        let tile_col = (x / 8) as usize;
        let pixel_x = (x % 8) as usize;

        let map_addr = tile_map_base + tile_row * 32 + tile_col;
        let tile_idx = bus.vram[map_addr];

        // CGB attributes from VRAM bank 1
        let attrs = if is_cgb { bus.vram[0x2000 + map_addr] } else { 0 };
        let cgb_palette = attrs & 0x07;
        let vram_bank = if attrs & 0x08 != 0 { 1usize } else { 0 };
        let x_flip = attrs & 0x20 != 0;
        let y_flip = attrs & 0x40 != 0;
        let bg_prio = attrs & 0x80 != 0;

        let actual_y = if y_flip { 7 - pixel_y } else { pixel_y };
        let actual_x = if x_flip { 7 - pixel_x } else { pixel_x };

        let tile_addr = if signed_tile {
            let signed_idx = tile_idx as i8 as i16;
            (tile_data_base as i16 + 0x800 + signed_idx * 16) as usize
        } else {
            tile_data_base + tile_idx as usize * 16
        };

        let tile_addr = tile_addr + actual_y * 2 + vram_bank * 0x2000;

        let lo = bus.vram[tile_addr];
        let hi = bus.vram[tile_addr + 1];

        let bit = 7 - actual_x;
        let color_idx = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);

        bg_colors[screen_x] = color_idx;
        // BG priority flag from CGB tile attributes - only blocks sprites when pixel is non-transparent
        bg_priority[screen_x] = bg_prio;

        let idx = line_offset + screen_x * 3;
        if is_cgb {
            let rgb = palettes::read_palette_color(&bus.io.bg_palette_ram, cgb_palette, color_idx);
            fb[idx] = rgb[0];
            fb[idx + 1] = rgb[1];
            fb[idx + 2] = rgb[2];
        } else {
            let shade = palettes::dmg_shade(bus.io.bgp, color_idx);
            let rgb = palettes::DMG_COLORS[shade as usize];
            fb[idx] = rgb[0];
            fb[idx + 1] = rgb[1];
            fb[idx + 2] = rgb[2];
        }
    }
}

fn render_window_line(
    bus: &MemoryBus, fb: &mut [u8], line: u8, line_offset: usize, is_cgb: bool,
    bg_priority: &mut [bool; SCREEN_WIDTH], bg_colors: &mut [u8; SCREEN_WIDTH],
) {
    let lcdc = bus.io.lcdc;
    let wy = bus.io.wy;
    let wx = bus.io.wx.wrapping_sub(7);

    if line < wy { return; }

    let tile_data_base: usize = if lcdc & 0x10 != 0 { 0x0000 } else { 0x0800 };
    let tile_map_base: usize = if lcdc & 0x40 != 0 { 0x1C00 } else { 0x1800 };
    let signed_tile = lcdc & 0x10 == 0;

    let win_y = line - wy;
    let tile_row = (win_y / 8) as usize;
    let pixel_y = (win_y % 8) as usize;

    for screen_x in (wx as usize)..SCREEN_WIDTH {
        let win_x = screen_x - wx as usize;
        let tile_col = win_x / 8;
        let pixel_x = win_x % 8;

        let map_addr = tile_map_base + tile_row * 32 + tile_col;
        let tile_idx = bus.vram[map_addr];

        let attrs = if is_cgb { bus.vram[0x2000 + map_addr] } else { 0 };
        let cgb_palette = attrs & 0x07;
        let vram_bank = if attrs & 0x08 != 0 { 1usize } else { 0 };
        let x_flip = attrs & 0x20 != 0;
        let y_flip = attrs & 0x40 != 0;
        let bg_prio = attrs & 0x80 != 0;

        let actual_y = if y_flip { 7 - pixel_y } else { pixel_y };
        let actual_x = if x_flip { 7 - pixel_x } else { pixel_x };

        let tile_addr = if signed_tile {
            let signed_idx = tile_idx as i8 as i16;
            (tile_data_base as i16 + 0x800 + signed_idx * 16) as usize
        } else {
            tile_data_base + tile_idx as usize * 16
        };
        let tile_addr = tile_addr + actual_y * 2 + vram_bank * 0x2000;

        let lo = bus.vram[tile_addr];
        let hi = bus.vram[tile_addr + 1];
        let bit = 7 - actual_x;
        let color_idx = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);

        bg_colors[screen_x] = color_idx;
        // BG priority flag from CGB tile attributes - only blocks sprites when pixel is non-transparent
        bg_priority[screen_x] = bg_prio;

        let idx = line_offset + screen_x * 3;
        if is_cgb {
            let rgb = palettes::read_palette_color(&bus.io.bg_palette_ram, cgb_palette, color_idx);
            fb[idx] = rgb[0];
            fb[idx + 1] = rgb[1];
            fb[idx + 2] = rgb[2];
        } else {
            let shade = palettes::dmg_shade(bus.io.bgp, color_idx);
            let rgb = palettes::DMG_COLORS[shade as usize];
            fb[idx] = rgb[0];
            fb[idx + 1] = rgb[1];
            fb[idx + 2] = rgb[2];
        }
    }
}

fn render_sprites_line(
    bus: &MemoryBus, fb: &mut [u8], line: u8, line_offset: usize, is_cgb: bool,
    bg_priority: &[bool; SCREEN_WIDTH], bg_colors: &[u8; SCREEN_WIDTH],
) {
    let lcdc = bus.io.lcdc;
    let tall = lcdc & 0x04 != 0; // 8x16 sprites
    let sprite_h: i16 = if tall { 16 } else { 8 };

    // Collect sprites on this line (max 10)
    let mut sprites: Vec<(u8, u8, u8, u8)> = Vec::with_capacity(10); // (y, x, tile, attrs)
    for i in 0..40 {
        let base = i * 4;
        let sy = bus.oam[base] as i16 - 16;
        let sx = bus.oam[base + 1];
        let tile = bus.oam[base + 2];
        let attrs = bus.oam[base + 3];

        if (line as i16) >= sy && (line as i16) < sy + sprite_h {
            sprites.push((bus.oam[base], sx, tile, attrs));
            if sprites.len() >= 10 { break; }
        }
    }

    // Sort by X (lower X = higher priority), stable for OAM order
    // On CGB, OAM order takes priority (no X-sorting)
    if !is_cgb {
        sprites.sort_by(|a, b| a.1.cmp(&b.1));
    }

    // Render in reverse order so higher-priority sprites overwrite
    for &(oam_y, sx, tile, attrs) in sprites.iter().rev() {
        let sy = oam_y as i16 - 16;
        let x_flip = attrs & 0x20 != 0;
        let y_flip = attrs & 0x40 != 0;
        let bg_over_obj = attrs & 0x80 != 0;

        let cgb_palette = attrs & 0x07;
        let vram_bank = if is_cgb && attrs & 0x08 != 0 { 1usize } else { 0 };
        let dmg_palette = if attrs & 0x10 != 0 { bus.io.obp1 } else { bus.io.obp0 };

        let pixel_y = (line as i16 - sy) as usize;
        let actual_y = if y_flip { sprite_h as usize - 1 - pixel_y } else { pixel_y };

        let tile_idx = if tall { tile & 0xFE } else { tile };
        let tile_addr = tile_idx as usize * 16 + actual_y * 2 + vram_bank * 0x2000;

        let lo = bus.vram.get(tile_addr).copied().unwrap_or(0);
        let hi = bus.vram.get(tile_addr + 1).copied().unwrap_or(0);

        for pixel_x in 0..8 {
            let screen_x = sx as i16 - 8 + pixel_x as i16;
            if screen_x < 0 || screen_x >= SCREEN_WIDTH as i16 { continue; }
            let screen_x = screen_x as usize;

            let bit = if x_flip { pixel_x } else { 7 - pixel_x };
            let color_idx = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
            if color_idx == 0 { continue; } // transparent

            // Priority: BG over OBJ flag
            if bg_over_obj && bg_colors[screen_x] != 0 { continue; }
            // CGB BG priority (LCDC bit 0 master priority)
            if is_cgb && bus.io.lcdc & 0x01 != 0 && bg_priority[screen_x] && bg_colors[screen_x] != 0 {
                continue;
            }

            let idx = line_offset + screen_x * 3;
            if is_cgb {
                let rgb = palettes::read_palette_color(&bus.io.obj_palette_ram, cgb_palette, color_idx);
                fb[idx] = rgb[0];
                fb[idx + 1] = rgb[1];
                fb[idx + 2] = rgb[2];
            } else {
                let shade = palettes::dmg_shade(dmg_palette, color_idx);
                let rgb = palettes::DMG_COLORS[shade as usize];
                fb[idx] = rgb[0];
                fb[idx + 1] = rgb[1];
                fb[idx + 2] = rgb[2];
            }
        }
    }
}
