use serde::{Deserialize, Serialize};

/// Cartridge MBC type detected from header byte 0x147
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MbcType {
    None,
    Mbc1,
    Mbc2,
    Mbc3,
    Mbc5,
}

/// GBC compatibility flag
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CgbFlag {
    DmgOnly,
    CgbCompatible,
    CgbOnly,
}

/// Parsed cartridge header information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartridgeHeader {
    pub title: String,
    pub cgb_flag: CgbFlag,
    pub mbc_type: MbcType,
    pub has_ram: bool,
    pub has_battery: bool,
    pub has_timer: bool,
    pub has_rumble: bool,
    pub rom_size: usize,
    pub ram_size: usize,
    pub rom_banks: usize,
    pub ram_banks: usize,
    pub header_checksum: u8,
    pub global_checksum: u16,
}

/// Full cartridge: ROM data + parsed header
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cartridge {
    pub header: CartridgeHeader,
    pub rom: Vec<u8>,
}

impl Cartridge {
    pub fn from_bytes(rom: Vec<u8>) -> Result<Self, String> {
        if rom.len() < 0x150 {
            return Err("ROM too small to contain header".into());
        }

        let header = parse_header(&rom)?;

        // Verify header checksum
        let mut checksum: u8 = 0;
        for addr in 0x0134..=0x014C {
            checksum = checksum.wrapping_sub(rom[addr]).wrapping_sub(1);
        }
        if checksum != header.header_checksum {
            return Err(format!(
                "Header checksum mismatch: computed {:#04X}, expected {:#04X}",
                checksum, header.header_checksum
            ));
        }

        Ok(Self { header, rom })
    }
}

fn parse_header(rom: &[u8]) -> Result<CartridgeHeader, String> {
    // Title: 0x134-0x143 (CGB uses only 0x134-0x13E)
    let title_end = if rom[0x143] & 0x80 != 0 { 0x13F } else { 0x144 };
    let title_bytes: Vec<u8> = rom[0x134..title_end]
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .collect();
    let title = String::from_utf8_lossy(&title_bytes).to_string();

    let cgb_flag = match rom[0x143] {
        0x80 => CgbFlag::CgbCompatible,
        0xC0 => CgbFlag::CgbOnly,
        _ => CgbFlag::DmgOnly,
    };

    let cart_type = rom[0x147];
    let (mbc_type, has_ram, has_battery, has_timer, has_rumble) = parse_cart_type(cart_type)?;

    let rom_size = (32 * 1024) << rom[0x148] as usize;
    let rom_banks = rom_size / (16 * 1024);

    let (ram_size, ram_banks) = match rom[0x149] {
        0x00 => (0, 0),
        0x01 => (2 * 1024, 1),
        0x02 => (8 * 1024, 1),
        0x03 => (32 * 1024, 4),
        0x04 => (128 * 1024, 16),
        0x05 => (64 * 1024, 8),
        _ => (0, 0),
    };

    // MBC2 has built-in 512x4 bits of RAM
    let (ram_size, ram_banks) = if mbc_type == MbcType::Mbc2 {
        (512, 1)
    } else {
        (ram_size, ram_banks)
    };

    let header_checksum = rom[0x14D];
    let global_checksum = (rom[0x14E] as u16) << 8 | rom[0x14F] as u16;

    Ok(CartridgeHeader {
        title,
        cgb_flag,
        mbc_type,
        has_ram,
        has_battery,
        has_timer,
        has_rumble,
        rom_size,
        ram_size,
        rom_banks,
        ram_banks,
        header_checksum,
        global_checksum,
    })
}

fn parse_cart_type(code: u8) -> Result<(MbcType, bool, bool, bool, bool), String> {
    // (mbc, ram, battery, timer, rumble)
    match code {
        0x00 => Ok((MbcType::None, false, false, false, false)),
        0x01 => Ok((MbcType::Mbc1, false, false, false, false)),
        0x02 => Ok((MbcType::Mbc1, true, false, false, false)),
        0x03 => Ok((MbcType::Mbc1, true, true, false, false)),
        0x05 => Ok((MbcType::Mbc2, false, false, false, false)),
        0x06 => Ok((MbcType::Mbc2, false, true, false, false)),
        0x08 => Ok((MbcType::None, true, false, false, false)),
        0x09 => Ok((MbcType::None, true, true, false, false)),
        0x0F => Ok((MbcType::Mbc3, false, true, true, false)),
        0x10 => Ok((MbcType::Mbc3, true, true, true, false)),
        0x11 => Ok((MbcType::Mbc3, false, false, false, false)),
        0x12 => Ok((MbcType::Mbc3, true, false, false, false)),
        0x13 => Ok((MbcType::Mbc3, true, true, false, false)),
        0x19 => Ok((MbcType::Mbc5, false, false, false, false)),
        0x1A => Ok((MbcType::Mbc5, true, false, false, false)),
        0x1B => Ok((MbcType::Mbc5, true, true, false, false)),
        0x1C => Ok((MbcType::Mbc5, false, false, false, true)),
        0x1D => Ok((MbcType::Mbc5, true, false, false, true)),
        0x1E => Ok((MbcType::Mbc5, true, true, false, true)),
        _ => Err(format!("Unsupported cartridge type: {:#04X}", code)),
    }
}
