/// Apply an IPS patch to ROM data
pub fn apply(rom: &mut Vec<u8>, patch: &[u8]) -> Result<(), String> {
    if &patch[..5] != b"PATCH" {
        return Err("Invalid IPS header".into());
    }

    let mut pos = 5;
    loop {
        if pos + 3 > patch.len() {
            return Err("Unexpected end of IPS patch".into());
        }

        // Check for EOF marker
        if &patch[pos..pos + 3] == b"EOF" {
            break;
        }

        let offset = (patch[pos] as usize) << 16
            | (patch[pos + 1] as usize) << 8
            | patch[pos + 2] as usize;
        pos += 3;

        if pos + 2 > patch.len() {
            return Err("Unexpected end of IPS patch".into());
        }
        let size = (patch[pos] as usize) << 8 | patch[pos + 1] as usize;
        pos += 2;

        if size == 0 {
            // RLE record
            if pos + 3 > patch.len() {
                return Err("Unexpected end of IPS RLE record".into());
            }
            let rle_size = (patch[pos] as usize) << 8 | patch[pos + 1] as usize;
            let rle_val = patch[pos + 2];
            pos += 3;

            // Extend ROM if necessary
            if offset + rle_size > rom.len() {
                rom.resize(offset + rle_size, 0);
            }
            for i in 0..rle_size {
                rom[offset + i] = rle_val;
            }
        } else {
            if pos + size > patch.len() {
                return Err("Unexpected end of IPS patch data".into());
            }
            if offset + size > rom.len() {
                rom.resize(offset + size, 0);
            }
            rom[offset..offset + size].copy_from_slice(&patch[pos..pos + size]);
            pos += size;
        }
    }

    Ok(())
}
