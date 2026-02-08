use crc32fast::Hasher;

/// Apply a UPS patch
pub fn apply(rom: &mut Vec<u8>, patch: &[u8]) -> Result<(), String> {
    if &patch[..4] != b"UPS1" {
        return Err("Invalid UPS header".into());
    }

    let patch_len = patch.len();
    if patch_len < 12 {
        return Err("UPS patch too small".into());
    }

    // Verify patch CRC32
    let stored_patch_crc = read_u32_le(&patch[patch_len - 4..]);
    let computed_patch_crc = crc32(&patch[..patch_len - 4]);
    if stored_patch_crc != computed_patch_crc {
        return Err("UPS patch CRC32 mismatch".into());
    }

    let mut pos = 4;

    let _input_size = read_vlq(patch, &mut pos)?;
    let output_size = read_vlq(patch, &mut pos)?;

    // Verify input CRC
    let input_crc_offset = patch_len - 12;
    let stored_input_crc = read_u32_le(&patch[input_crc_offset..]);
    let computed_input_crc = crc32(rom);
    if stored_input_crc != computed_input_crc {
        return Err(format!("UPS input CRC32 mismatch: expected {:#010X}, got {:#010X}",
            stored_input_crc, computed_input_crc));
    }

    let original = rom.clone();
    rom.resize(output_size, 0);

    let data_end = patch_len - 12;
    let mut rom_offset = 0usize;

    while pos < data_end {
        let skip = read_vlq(patch, &mut pos)?;
        rom_offset += skip;

        // XOR delta bytes until 0x00 terminator
        while pos < data_end {
            let b = patch[pos];
            pos += 1;
            if b == 0 { break; }
            let orig = if rom_offset < original.len() { original[rom_offset] } else { 0 };
            if rom_offset < rom.len() {
                rom[rom_offset] = orig ^ b;
            }
            rom_offset += 1;
        }
        rom_offset += 1; // skip the byte that was 0x00
    }

    Ok(())
}

fn read_vlq(data: &[u8], pos: &mut usize) -> Result<usize, String> {
    let mut result = 0usize;
    let mut shift = 0;
    loop {
        if *pos >= data.len() {
            return Err("Unexpected end of VLQ".into());
        }
        let b = data[*pos] as usize;
        *pos += 1;
        if b & 0x80 != 0 {
            result |= (b & 0x7F) << shift;
            break;
        }
        result |= (b & 0x7F) << shift;
        shift += 7;
        result += 1 << shift;
    }
    Ok(result)
}

fn read_u32_le(data: &[u8]) -> u32 {
    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
}

fn crc32(data: &[u8]) -> u32 {
    let mut hasher = Hasher::new();
    hasher.update(data);
    hasher.finalize()
}
