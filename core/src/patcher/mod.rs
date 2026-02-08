pub mod ips;
pub mod ups;
pub mod bps;

/// Auto-detect patch format and apply
pub fn apply_patch(rom: &mut Vec<u8>, patch: &[u8]) -> Result<(), String> {
    if patch.len() < 5 {
        return Err("Patch file too small".into());
    }

    if &patch[..5] == b"PATCH" {
        ips::apply(rom, patch)
    } else if &patch[..4] == b"UPS1" {
        ups::apply(rom, patch)
    } else if &patch[..4] == b"BPS1" {
        bps::apply(rom, patch)
    } else {
        Err("Unknown patch format".into())
    }
}

/// Apply multiple patches sequentially
pub fn apply_patches(rom: &mut Vec<u8>, patches: &[&[u8]]) -> Result<(), String> {
    for (i, patch) in patches.iter().enumerate() {
        apply_patch(rom, patch).map_err(|e| format!("Patch {}: {}", i + 1, e))?;
    }
    Ok(())
}
