//! Library manager for handling ROM storage, imports, and save file associations.

use emu_shared::detect_game_type;
use gbc_core::cartridge::Cartridge;
use gbc_core::library::{GameLibrary, LibraryEntry};
use std::fs;
use std::path::PathBuf;

/// Manages the game library on disk.
pub struct LibraryManager {
    /// The in-memory library state
    pub library: GameLibrary,
    /// Base library directory
    library_dir: PathBuf,
    /// Directory for imported ROMs
    roms_dir: PathBuf,
    /// Directory for save files
    saves_dir: PathBuf,
}

impl LibraryManager {
    /// Create a new library manager, loading existing library if present.
    pub fn new() -> Self {
        let library_dir = Self::get_library_dir();
        let roms_dir = library_dir.join("roms");
        let saves_dir = library_dir.join("saves");

        // Ensure directories exist
        let _ = fs::create_dir_all(&roms_dir);
        let _ = fs::create_dir_all(&saves_dir);

        // Load existing library or create new
        let library_path = library_dir.join("library.json");
        let library = if library_path.exists() {
            match fs::read_to_string(&library_path) {
                Ok(json) => serde_json::from_str(&json).unwrap_or_else(|_| GameLibrary::new()),
                Err(_) => GameLibrary::new(),
            }
        } else {
            GameLibrary::new()
        };

        Self {
            library,
            library_dir,
            roms_dir,
            saves_dir,
        }
    }

    /// Get the platform-specific library directory.
    fn get_library_dir() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            dirs::data_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("gbc-emu")
        }

        #[cfg(target_os = "macos")]
        {
            dirs::data_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("gbc-emu")
        }

        #[cfg(target_os = "linux")]
        {
            dirs::config_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("gbc-emu")
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            PathBuf::from(".").join("gbc-emu")
        }
    }

    /// Save the library index to disk.
    pub fn save(&self) {
        let library_path = self.library_dir.join("library.json");
        if let Ok(json) = serde_json::to_string_pretty(&self.library) {
            let _ = fs::write(library_path, json);
        }
    }

    /// Import a ROM from an external path into the library.
    /// Returns the library entry if successful.
    pub fn import_rom(&mut self, path: &std::path::Path) -> Result<LibraryEntry, String> {
        // Read the ROM file
        let rom_data = fs::read(path).map_err(|e| format!("Failed to read ROM: {}", e))?;

        // Get the original filename
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.gb")
            .to_string();

        // Detect game type and create appropriate library entry
        let game_type = detect_game_type(&rom_data);
        let entry = if game_type == emu_shared::GameType::GameBoyAdvance {
            LibraryEntry::from_gba_rom(&rom_data, &filename)
        } else {
            let cart = Cartridge::from_bytes(rom_data.clone())?;
            LibraryEntry::from_cartridge(&cart, &rom_data, &filename)
        };

        // Check for duplicate
        if self.library.find_by_id(&entry.id).is_some() {
            return Err("This game is already in your library".to_string());
        }

        // Copy ROM to library storage
        let rom_path = self.roms_dir.join(entry.rom_filename());
        fs::write(&rom_path, &rom_data).map_err(|e| format!("Failed to save ROM: {}", e))?;

        // Add to library and save
        self.library.add_entry(entry.clone());
        self.save();

        Ok(entry)
    }

    /// Import a ROM from raw bytes (used for auto-import when opening via file dialog).
    /// Returns the entry if newly imported, or existing entry if already in library.
    pub fn import_or_get_entry(
        &mut self,
        rom_data: &[u8],
        filename: &str,
    ) -> Result<LibraryEntry, String> {
        // Compute game ID
        let game_id = GameLibrary::compute_game_id(rom_data)
            .ok_or_else(|| "ROM too small to parse".to_string())?;

        // Check if already in library
        if let Some(entry) = self.library.find_by_id(&game_id) {
            return Ok(entry.clone());
        }

        // Detect game type and create appropriate library entry
        let game_type = detect_game_type(rom_data);
        let entry = if game_type == emu_shared::GameType::GameBoyAdvance {
            LibraryEntry::from_gba_rom(rom_data, filename)
        } else {
            let cart = Cartridge::from_bytes(rom_data.to_vec())?;
            LibraryEntry::from_cartridge(&cart, rom_data, filename)
        };

        // Copy ROM to library storage
        let rom_path = self.roms_dir.join(entry.rom_filename());
        fs::write(&rom_path, rom_data).map_err(|e| format!("Failed to save ROM: {}", e))?;

        // Add to library and save
        self.library.add_entry(entry.clone());
        self.save();

        Ok(entry)
    }

    /// Load a ROM from the library by entry.
    pub fn load_rom(&self, entry: &LibraryEntry) -> Result<Vec<u8>, String> {
        let rom_path = self.roms_dir.join(entry.rom_filename());
        fs::read(&rom_path).map_err(|e| format!("Failed to load ROM: {}", e))
    }

    /// Get the save file path for a game.
    pub fn get_save_path(&self, entry: &LibraryEntry) -> PathBuf {
        self.saves_dir.join(entry.save_filename())
    }

    /// Get the state file path for a game and slot.
    pub fn get_state_path(&self, entry: &LibraryEntry, slot: u8) -> PathBuf {
        self.saves_dir.join(entry.state_filename(slot))
    }

    /// Check if a game has a battery save file.
    pub fn has_save(&self, entry: &LibraryEntry) -> bool {
        self.get_save_path(entry).exists()
    }

    /// Delete a game from the library (ROM file only, saves are kept).
    pub fn delete_game(&mut self, id: &str) {
        if let Some(entry) = self.library.find_by_id(id) {
            // Delete ROM file
            let rom_path = self.roms_dir.join(entry.rom_filename());
            let _ = fs::remove_file(rom_path);

            // Remove from library
            self.library.remove_entry(id);
            self.save();
        }
    }

    /// Delete a game and all its save files.
    pub fn delete_game_with_saves(&mut self, id: &str) {
        if let Some(entry) = self.library.find_by_id(id) {
            // Delete ROM file
            let rom_path = self.roms_dir.join(entry.rom_filename());
            let _ = fs::remove_file(rom_path);

            // Delete battery save
            let save_path = self.get_save_path(entry);
            let _ = fs::remove_file(save_path);

            // Delete state saves (slots 1-5)
            for slot in 1..=5 {
                let state_path = self.get_state_path(entry, slot);
                let _ = fs::remove_file(state_path);
            }

            // Remove from library
            self.library.remove_entry(id);
            self.save();
        }
    }

    /// Update last played timestamp for a game.
    pub fn update_last_played(&mut self, id: &str) {
        self.library.update_last_played(id);
        self.save();
    }

    /// Get the library directory path.
    pub fn library_dir(&self) -> &PathBuf {
        &self.library_dir
    }

    /// Get the saves directory path.
    pub fn saves_dir(&self) -> &PathBuf {
        &self.saves_dir
    }
}

impl Default for LibraryManager {
    fn default() -> Self {
        Self::new()
    }
}
