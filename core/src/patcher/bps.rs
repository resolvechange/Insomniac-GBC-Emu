use crc32fast::Hasher;

/// Apply a BPS patch
pub fn apply(rom: &mut Vec<u8>, patch: &[u8]) -> Result<(), String> {
    if &patch[..4] != b"BPS1" {
        return Err("Invalid BPS header".into());
    }

    let patch_len = patch.len();
    if patch_len < 12 {
        return Err("BPS patch too small".into());
    }

    // Verify patch CRC32
    let stored_patch_crc = read_u32_le(&patch[patch_len - 4..]);
    if stored_patch_crc != crc32(&patch[..patch_len - 4]) {
        return Err("BPS patch CRC32 mismatch".into());
    }

    let mut pos = 4;
    let _source_size = read_vlq(patch, &mut pos)?;
    let target_size = read_vlq(patch, &mut pos)?;
    let metadata_size = read_vlq(patch, &mut pos)?;
    pos += metadata_size; // skip metadata

    // Verify source CRC
    let stored_source_crc = read_u32_le(&patch[patch_len - 12..]);
    if stored_source_crc != crc32(rom) {
        return Err("BPS source CRC32 mismatch".into());
    }

    let source = rom.clone();
    let mut target = vec![0u8; target_size];
    let data_end = patch_len - 12;

    let mut output_offset = 0usize;
    let mut source_rel_offset: isize = 0;
    let mut target_rel_offset: isize = 0;

    while pos < data_end {
        let cmd = read_vlq(patch, &mut pos)?;
        let action = cmd & 3;
        let length = (cmd >> 2) + 1;

        match action {
            0 => {
                // SourceRead
                for _ in 0..length {
                    if output_offset < target_size && output_offset < source.len() {
                        target[output_offset] = source[output_offset];
                    }
                    output_offset += 1;
                }
            }
            1 => {
                // TargetRead
                for _ in 0..length {
                    if pos >= data_end { return Err("Unexpected end of BPS data".into()); }
                    if output_offset < target_size {
                        target[output_offset] = patch[pos];
                    }
                    pos += 1;
                    output_offset += 1;
                }
            }
            2 => {
                // SourceCopy
                let offset_raw = read_vlq(patch, &mut pos)?;
                let sign = if offset_raw & 1 != 0 { -1isize } else { 1 };
                source_rel_offset += sign * (offset_raw >> 1) as isize;
                for _ in 0..length {
                    let src_idx = source_rel_offset as usize;
                    if output_offset < target_size && src_idx < source.len() {
                        target[output_offset] = source[src_idx];
                    }
                    source_rel_offset += 1;
                    output_offset += 1;
                }
            }
            3 => {
                // TargetCopy
                let offset_raw = read_vlq(patch, &mut pos)?;
                let sign = if offset_raw & 1 != 0 { -1isize } else { 1 };
                target_rel_offset += sign * (offset_raw >> 1) as isize;
                for _ in 0..length {
                    let tgt_idx = target_rel_offset as usize;
                    if output_offset < target_size && tgt_idx < target.len() {
                        target[output_offset] = target[tgt_idx];
                    }
                    target_rel_offset += 1;
                    output_offset += 1;
                }
            }
            _ => unreachable!(),
        }
    }

    // Verify target CRC
    let stored_target_crc = read_u32_le(&patch[patch_len - 8..]);
    if stored_target_crc != crc32(&target) {
        return Err("BPS target CRC32 mismatch".into());
    }

    *rom = target;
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
