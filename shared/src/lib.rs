//! Shared types and traits for Game Boy and Game Boy Advance emulators.

use serde::{Deserialize, Serialize};

/// The type of game based on ROM detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameType {
    /// Original Game Boy (.gb)
    GameBoy,
    /// Game Boy Color (.gbc)
    GameBoyColor,
    /// Game Boy Advance (.gba)
    GameBoyAdvance,
}

impl GameType {
    /// Get the file extension for this game type.
    pub fn extension(&self) -> &'static str {
        match self {
            GameType::GameBoy => "gb",
            GameType::GameBoyColor => "gbc",
            GameType::GameBoyAdvance => "gba",
        }
    }

    /// Get a display name for this game type.
    pub fn display_name(&self) -> &'static str {
        match self {
            GameType::GameBoy => "Game Boy",
            GameType::GameBoyColor => "Game Boy Color",
            GameType::GameBoyAdvance => "Game Boy Advance",
        }
    }

    /// Get screen width for this game type.
    pub fn screen_width(&self) -> u32 {
        match self {
            GameType::GameBoy | GameType::GameBoyColor => 160,
            GameType::GameBoyAdvance => 240,
        }
    }

    /// Get screen height for this game type.
    pub fn screen_height(&self) -> u32 {
        match self {
            GameType::GameBoy | GameType::GameBoyColor => 144,
            GameType::GameBoyAdvance => 160,
        }
    }
}

/// Button input common to GB/GBC/GBA.
/// GBA adds L and R shoulder buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    A,
    B,
    Select,
    Start,
    Right,
    Left,
    Up,
    Down,
    /// GBA only - Left shoulder button
    L,
    /// GBA only - Right shoulder button
    R,
}

impl Button {
    /// Convert button index to Button enum.
    pub fn from_index(index: usize) -> Option<Button> {
        match index {
            0 => Some(Button::A),
            1 => Some(Button::B),
            2 => Some(Button::Select),
            3 => Some(Button::Start),
            4 => Some(Button::Right),
            5 => Some(Button::Left),
            6 => Some(Button::Up),
            7 => Some(Button::Down),
            8 => Some(Button::L),
            9 => Some(Button::R),
            _ => None,
        }
    }

    /// Convert Button to index.
    pub fn to_index(self) -> usize {
        match self {
            Button::A => 0,
            Button::B => 1,
            Button::Select => 2,
            Button::Start => 3,
            Button::Right => 4,
            Button::Left => 5,
            Button::Up => 6,
            Button::Down => 7,
            Button::L => 8,
            Button::R => 9,
        }
    }
}

/// Trait for emulator cores that can be used interchangeably.
pub trait EmulatorCore: Send {
    /// Load a ROM into the emulator.
    fn load_rom(&mut self, rom: &[u8]) -> Result<(), String>;

    /// Run one frame of emulation.
    fn run_frame(&mut self);

    /// Get the framebuffer (RGB888 format).
    fn framebuffer(&self) -> &[u8];

    /// Get the screen width in pixels.
    fn screen_width(&self) -> u32;

    /// Get the screen height in pixels.
    fn screen_height(&self) -> u32;

    /// Get and clear audio samples (stereo f32 pairs).
    fn drain_audio_samples(&mut self) -> Vec<(f32, f32)>;

    /// Press a button.
    fn press_button(&mut self, button: Button);

    /// Release a button.
    fn release_button(&mut self, button: Button);

    /// Save emulator state to bytes.
    fn save_state(&self) -> Result<Vec<u8>, String>;

    /// Load emulator state from bytes.
    fn load_state(&mut self, data: &[u8]) -> Result<(), String>;

    /// Get battery save data (cartridge RAM), if any.
    fn get_save_data(&self) -> Option<Vec<u8>>;

    /// Load battery save data (cartridge RAM).
    fn load_save_data(&mut self, data: &[u8]);

    /// Set the audio sample rate.
    fn set_sample_rate(&mut self, sample_rate: u32);

    /// Get the game type this emulator handles.
    fn game_type(&self) -> GameType;
}

/// Detect the type of game from ROM data.
///
/// Detection logic:
/// - GBA ROMs have a fixed header with 0x96 at offset 0xB2
/// - GB/GBC ROMs have a header at 0x100-0x14F with Nintendo logo and metadata
/// - Byte 0x143 indicates CGB compatibility (0x80 = compatible, 0xC0 = CGB only)
pub fn detect_game_type(rom: &[u8]) -> GameType {
    // GBA ROM detection: check for fixed value at 0xB2
    if rom.len() >= 0xB3 && rom[0xB2] == 0x96 {
        return GameType::GameBoyAdvance;
    }

    // GB/GBC detection via header byte 0x143
    if let Some(&cgb_flag) = rom.get(0x143) {
        match cgb_flag {
            0x80 | 0xC0 => return GameType::GameBoyColor,
            _ => return GameType::GameBoy,
        }
    }

    // Default to Game Boy for very small ROMs
    GameType::GameBoy
}

/// Check if a file extension is a supported ROM type.
pub fn is_supported_extension(ext: &str) -> bool {
    matches!(ext.to_lowercase().as_str(), "gb" | "gbc" | "gba")
}

/// Get the game type from a file extension.
pub fn game_type_from_extension(ext: &str) -> Option<GameType> {
    match ext.to_lowercase().as_str() {
        "gb" => Some(GameType::GameBoy),
        "gbc" => Some(GameType::GameBoyColor),
        "gba" => Some(GameType::GameBoyAdvance),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_game_type_screen_sizes() {
        assert_eq!(GameType::GameBoy.screen_width(), 160);
        assert_eq!(GameType::GameBoy.screen_height(), 144);
        assert_eq!(GameType::GameBoyColor.screen_width(), 160);
        assert_eq!(GameType::GameBoyColor.screen_height(), 144);
        assert_eq!(GameType::GameBoyAdvance.screen_width(), 240);
        assert_eq!(GameType::GameBoyAdvance.screen_height(), 160);
    }

    #[test]
    fn test_button_conversion() {
        for i in 0..10 {
            let button = Button::from_index(i).unwrap();
            assert_eq!(button.to_index(), i);
        }
        assert!(Button::from_index(10).is_none());
    }
}
