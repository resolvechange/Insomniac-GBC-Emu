use serde::{Deserialize, Serialize};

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
}

/// Joypad state: tracks which buttons are currently pressed
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Joypad {
    pub pressed: [bool; 8],
}

impl Joypad {
    pub fn new() -> Self {
        Self { pressed: [false; 8] }
    }

    pub fn press(&mut self, button: Button) {
        self.pressed[button as usize] = true;
    }

    pub fn release(&mut self, button: Button) {
        self.pressed[button as usize] = false;
    }

    pub fn is_pressed(&self, button: Button) -> bool {
        self.pressed[button as usize]
    }

    /// Update the IO registers with current joypad state.
    /// Returns true if a button transition should fire the joypad interrupt.
    pub fn update_io(&self, io: &mut crate::memory::io_registers::IoRegisters) -> bool {
        let old_buttons = io.joypad_buttons;
        let old_dirs = io.joypad_directions;

        // Buttons (active low)
        io.joypad_buttons = 0x0F;
        if self.pressed[Button::A as usize] { io.joypad_buttons &= !0x01; }
        if self.pressed[Button::B as usize] { io.joypad_buttons &= !0x02; }
        if self.pressed[Button::Select as usize] { io.joypad_buttons &= !0x04; }
        if self.pressed[Button::Start as usize] { io.joypad_buttons &= !0x08; }

        // Directions (active low)
        io.joypad_directions = 0x0F;
        if self.pressed[Button::Right as usize] { io.joypad_directions &= !0x01; }
        if self.pressed[Button::Left as usize] { io.joypad_directions &= !0x02; }
        if self.pressed[Button::Up as usize] { io.joypad_directions &= !0x04; }
        if self.pressed[Button::Down as usize] { io.joypad_directions &= !0x08; }

        io.update_joyp();

        // Fire interrupt on high-to-low transition
        (old_buttons & !io.joypad_buttons) != 0 || (old_dirs & !io.joypad_directions) != 0
    }
}
