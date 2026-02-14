//! Game library module for managing imported ROMs and associating saves with games.

use serde::{Deserialize, Serialize};
use crate::cartridge::{Cartridge, CgbFlag, MbcType};

/// Platform type for a library entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LibraryGameType {
    Gb,
    Gbc,
    Gba,
}

impl Default for LibraryGameType {
    fn default() -> Self {
        Self::Gb
    }
}

/// A single game entry in the library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    /// Unique game ID: "{crc32}_{global_checksum}" (e.g., "A1B2C3D4_1234")
    pub id: String,
    /// Game title from ROM header
    pub title: String,
    /// CGB compatibility flag
    pub cgb_flag: CgbFlag,
    /// Memory bank controller type
    pub mbc_type: MbcType,
    /// Original filename when imported
    pub file_name: String,
    /// Unix timestamp when game was imported
    pub import_date: u64,
    /// Unix timestamp when game was last played
    pub last_played: Option<u64>,
    /// Whether game has battery-backed save
    pub has_battery: bool,
    /// ROM size in bytes
    pub rom_size: usize,
    /// CRC32 hash of full ROM data
    pub crc32: u32,
    /// Global checksum from cartridge header
    pub global_checksum: u16,
    /// Platform type (defaults to Gb for backwards compat with existing library.json)
    #[serde(default)]
    pub platform: LibraryGameType,
}

impl LibraryEntry {
    /// Create a library entry from a loaded cartridge and ROM data.
    pub fn from_cartridge(cart: &Cartridge, rom: &[u8], filename: &str) -> Self {
        let crc32 = crc32fast::hash(rom);
        let global_checksum = cart.header.global_checksum;
        let id = format!("{:08X}_{:04X}", crc32, global_checksum);

        // Get current unix timestamp
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let platform = match cart.header.cgb_flag {
            CgbFlag::CgbOnly => LibraryGameType::Gbc,
            CgbFlag::CgbCompatible => LibraryGameType::Gbc,
            CgbFlag::DmgOnly => LibraryGameType::Gb,
        };

        Self {
            id,
            title: cart.header.title.clone(),
            cgb_flag: cart.header.cgb_flag,
            mbc_type: cart.header.mbc_type,
            file_name: filename.to_string(),
            import_date: now,
            last_played: None,
            has_battery: cart.header.has_battery,
            rom_size: rom.len(),
            crc32,
            global_checksum,
            platform,
        }
    }

    /// Create a library entry from GBA ROM data.
    pub fn from_gba_rom(rom: &[u8], filename: &str) -> Self {
        let crc32 = crc32fast::hash(rom);

        // Read title from GBA header (0xA0..0xAC)
        let title = if rom.len() > 0xAC {
            std::str::from_utf8(&rom[0xA0..0xAC])
                .unwrap_or("Unknown")
                .trim_end_matches('\0')
                .to_string()
        } else {
            "Unknown".to_string()
        };

        // Read game code from GBA header (0xAC..0xAF) for ID generation
        let game_code = if rom.len() > 0xAF {
            ((rom[0xAC] as u16) << 8) | rom[0xAD] as u16
        } else {
            0
        };

        let id = format!("{:08X}_{:04X}", crc32, game_code);

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Self {
            id,
            title,
            cgb_flag: CgbFlag::DmgOnly,
            mbc_type: MbcType::None,
            file_name: filename.to_string(),
            import_date: now,
            last_played: None,
            has_battery: false,
            rom_size: rom.len(),
            crc32,
            global_checksum: game_code,
            platform: LibraryGameType::Gba,
        }
    }

    /// Generate the ROM filename for storage: "{id}.gb", "{id}.gbc", or "{id}.gba"
    pub fn rom_filename(&self) -> String {
        let ext = match self.platform {
            LibraryGameType::Gba => "gba",
            _ => match self.cgb_flag {
                CgbFlag::CgbOnly => "gbc",
                _ => "gb",
            },
        };
        format!("{}.{}", self.id, ext)
    }

    /// Generate the battery save filename: "{id}.sav"
    pub fn save_filename(&self) -> String {
        format!("{}.sav", self.id)
    }

    /// Generate the state save filename for a given slot: "{id}.slot{N}.state"
    pub fn state_filename(&self, slot: u8) -> String {
        format!("{}.slot{}.state", self.id, slot)
    }

    /// Get a short type indicator for display (DMG, CGB, DMG/CGB, or GBA)
    pub fn type_indicator(&self) -> &'static str {
        match self.platform {
            LibraryGameType::Gba => "GBA",
            _ => match self.cgb_flag {
                CgbFlag::DmgOnly => "DMG",
                CgbFlag::CgbCompatible => "DMG/CGB",
                CgbFlag::CgbOnly => "CGB",
            },
        }
    }
}

/// The main game library containing all imported games.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameLibrary {
    /// Library format version for future migrations
    pub version: u32,
    /// All game entries
    pub entries: Vec<LibraryEntry>,
}

impl Default for GameLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl GameLibrary {
    /// Current library format version
    pub const CURRENT_VERSION: u32 = 1;

    /// Create a new empty library.
    pub fn new() -> Self {
        Self {
            version: Self::CURRENT_VERSION,
            entries: Vec::new(),
        }
    }

    /// Add a new entry to the library. Returns false if a game with this ID already exists.
    pub fn add_entry(&mut self, entry: LibraryEntry) -> bool {
        if self.find_by_id(&entry.id).is_some() {
            return false;
        }
        self.entries.push(entry);
        true
    }

    /// Remove an entry by ID. Returns true if the entry was found and removed.
    pub fn remove_entry(&mut self, id: &str) -> bool {
        let len_before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() < len_before
    }

    /// Find an entry by its ID.
    pub fn find_by_id(&self, id: &str) -> Option<&LibraryEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Find an entry by its ID (mutable).
    pub fn find_by_id_mut(&mut self, id: &str) -> Option<&mut LibraryEntry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    /// Update the last_played timestamp for a game.
    pub fn update_last_played(&mut self, id: &str) {
        if let Some(entry) = self.find_by_id_mut(id) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            entry.last_played = Some(now);
        }
    }

    /// Get entries sorted by last played (most recent first), then by title.
    pub fn entries_sorted(&self) -> Vec<&LibraryEntry> {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_by(|a, b| {
            // Sort by last_played descending (most recent first), then by title
            match (b.last_played, a.last_played) {
                (Some(b_time), Some(a_time)) => b_time.cmp(&a_time),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.title.cmp(&b.title),
            }
        });
        entries
    }

    /// Search entries by title (case-insensitive).
    pub fn search(&self, query: &str) -> Vec<&LibraryEntry> {
        let query_lower = query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| e.title.to_lowercase().contains(&query_lower))
            .collect()
    }

    /// Get the number of games in the library.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if the library is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Compute the game ID for a ROM without creating an entry.
    pub fn compute_game_id(rom: &[u8]) -> Option<String> {
        let crc32 = crc32fast::hash(rom);

        // Detect GBA ROM (byte 0xB2 == 0x96)
        if rom.len() >= 0xB3 && rom[0xB2] == 0x96 {
            let game_code = if rom.len() > 0xAF {
                ((rom[0xAC] as u16) << 8) | rom[0xAD] as u16
            } else {
                0
            };
            return Some(format!("{:08X}_{:04X}", crc32, game_code));
        }

        // GBC/GB ROM
        if rom.len() < 0x150 {
            return None;
        }
        let global_checksum = ((rom[0x14E] as u16) << 8) | (rom[0x14F] as u16);
        Some(format!("{:08X}_{:04X}", crc32, global_checksum))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_library_entry_filenames() {
        let entry = LibraryEntry {
            id: "A1B2C3D4_1234".to_string(),
            title: "Test Game".to_string(),
            cgb_flag: CgbFlag::CgbOnly,
            mbc_type: MbcType::Mbc1,
            file_name: "test.gbc".to_string(),
            import_date: 0,
            last_played: None,
            has_battery: true,
            rom_size: 32768,
            crc32: 0xA1B2C3D4,
            global_checksum: 0x1234,
            platform: LibraryGameType::Gbc,
        };

        assert_eq!(entry.rom_filename(), "A1B2C3D4_1234.gbc");
        assert_eq!(entry.save_filename(), "A1B2C3D4_1234.sav");
        assert_eq!(entry.state_filename(1), "A1B2C3D4_1234.slot1.state");
    }

    #[test]
    fn test_library_add_remove() {
        let mut library = GameLibrary::new();

        let entry = LibraryEntry {
            id: "TEST_0001".to_string(),
            title: "Test Game".to_string(),
            cgb_flag: CgbFlag::DmgOnly,
            mbc_type: MbcType::None,
            file_name: "test.gb".to_string(),
            import_date: 0,
            last_played: None,
            has_battery: false,
            rom_size: 32768,
            crc32: 0x12345678,
            global_checksum: 0x0001,
            platform: LibraryGameType::default(),
        };

        // Add should succeed
        assert!(library.add_entry(entry.clone()));
        assert_eq!(library.len(), 1);

        // Duplicate add should fail
        assert!(!library.add_entry(entry));
        assert_eq!(library.len(), 1);

        // Find should work
        assert!(library.find_by_id("TEST_0001").is_some());
        assert!(library.find_by_id("NONEXISTENT").is_none());

        // Remove should work
        assert!(library.remove_entry("TEST_0001"));
        assert_eq!(library.len(), 0);
        assert!(!library.remove_entry("TEST_0001"));
    }
}
