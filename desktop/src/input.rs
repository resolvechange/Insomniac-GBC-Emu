use egui::Key;
use emu_shared::Button;
use gilrs::{Gilrs, Event, EventType, Axis, Button as GilrsButton, GamepadId};

pub struct InputMapper {
    pub key_map: Vec<(Key, Button)>,
    pub gamepad_map: Vec<(GilrsButton, Button)>,
    pub gilrs: Option<Gilrs>,
    // Track gamepad button states to detect changes
    gamepad_state: GamepadState,
    // For rebinding controls
    pub waiting_for_key: Option<Button>,
    pub waiting_for_gamepad_button: Option<Button>,
}

/// Info about a connected gamepad
#[derive(Clone)]
pub struct GamepadInfo {
    #[allow(dead_code)]
    pub id: GamepadId,
    pub name: String,
    pub is_connected: bool,
}

#[derive(Default)]
struct GamepadState {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
}

impl InputMapper {
    pub fn new() -> Self {
        let gilrs = Gilrs::new().ok();
        Self {
            key_map: Self::default_key_bindings(),
            gamepad_map: Self::default_gamepad_bindings(),
            gilrs,
            gamepad_state: GamepadState::default(),
            waiting_for_key: None,
            waiting_for_gamepad_button: None,
        }
    }

    fn default_key_bindings() -> Vec<(Key, Button)> {
        vec![
            (Key::X, Button::A),
            (Key::Z, Button::B),
            (Key::Backspace, Button::Select),
            (Key::Enter, Button::Start),
            (Key::ArrowRight, Button::Right),
            (Key::ArrowLeft, Button::Left),
            (Key::ArrowUp, Button::Up),
            (Key::ArrowDown, Button::Down),
            (Key::Q, Button::L),  // GBA L button
            (Key::E, Button::R),  // GBA R button
        ]
    }

    fn default_gamepad_bindings() -> Vec<(GilrsButton, Button)> {
        vec![
            (GilrsButton::South, Button::A),      // A/Cross
            (GilrsButton::East, Button::B),       // B/Circle
            (GilrsButton::Start, Button::Start),
            (GilrsButton::Select, Button::Select),
            (GilrsButton::DPadUp, Button::Up),
            (GilrsButton::DPadDown, Button::Down),
            (GilrsButton::DPadLeft, Button::Left),
            (GilrsButton::DPadRight, Button::Right),
            (GilrsButton::LeftTrigger, Button::L),   // GBA L button
            (GilrsButton::RightTrigger, Button::R),  // GBA R button
        ]
    }

    pub fn reset_to_defaults(&mut self) {
        self.key_map = Self::default_key_bindings();
        self.gamepad_map = Self::default_gamepad_bindings();
    }

    pub fn reset_keyboard_to_defaults(&mut self) {
        self.key_map = Self::default_key_bindings();
    }

    pub fn reset_gamepad_to_defaults(&mut self) {
        self.gamepad_map = Self::default_gamepad_bindings();
    }

    /// Get list of connected gamepads
    pub fn get_connected_gamepads(&self) -> Vec<GamepadInfo> {
        let mut gamepads = Vec::new();
        if let Some(ref gilrs) = self.gilrs {
            for (id, gamepad) in gilrs.gamepads() {
                gamepads.push(GamepadInfo {
                    id,
                    name: gamepad.name().to_string(),
                    is_connected: gamepad.is_connected(),
                });
            }
        }
        gamepads
    }

    pub fn get_gamepad_binding(&self, button: Button) -> Option<GilrsButton> {
        self.gamepad_map.iter()
            .find(|(_, b)| *b == button)
            .map(|(gb, _)| *gb)
    }

    pub fn set_gamepad_binding(&mut self, button: Button, gamepad_btn: GilrsButton) {
        // Remove any existing binding for this gamepad button
        self.gamepad_map.retain(|(gb, _)| *gb != gamepad_btn);
        // Remove the old binding for this emulator button
        self.gamepad_map.retain(|(_, b)| *b != button);
        // Add the new binding
        self.gamepad_map.push((gamepad_btn, button));
    }

    pub fn get_gilrs_button_name(btn: GilrsButton) -> &'static str {
        match btn {
            GilrsButton::South => "A / Cross",
            GilrsButton::East => "B / Circle",
            GilrsButton::North => "Y / Triangle",
            GilrsButton::West => "X / Square",
            GilrsButton::LeftTrigger => "L1 / LB",
            GilrsButton::LeftTrigger2 => "L2 / LT",
            GilrsButton::RightTrigger => "R1 / RB",
            GilrsButton::RightTrigger2 => "R2 / RT",
            GilrsButton::Select => "Select / Back",
            GilrsButton::Start => "Start / Menu",
            GilrsButton::Mode => "Home / Guide",
            GilrsButton::LeftThumb => "L3",
            GilrsButton::RightThumb => "R3",
            GilrsButton::DPadUp => "D-Pad Up",
            GilrsButton::DPadDown => "D-Pad Down",
            GilrsButton::DPadLeft => "D-Pad Left",
            GilrsButton::DPadRight => "D-Pad Right",
            GilrsButton::C => "C",
            GilrsButton::Z => "Z",
            GilrsButton::Unknown => "Unknown",
        }
    }

    /// All gamepad buttons that can be mapped
    #[allow(dead_code)]
    pub fn all_gamepad_buttons() -> &'static [GilrsButton] {
        &[
            GilrsButton::South,
            GilrsButton::East,
            GilrsButton::North,
            GilrsButton::West,
            GilrsButton::LeftTrigger,
            GilrsButton::RightTrigger,
            GilrsButton::LeftTrigger2,
            GilrsButton::RightTrigger2,
            GilrsButton::Select,
            GilrsButton::Start,
            GilrsButton::DPadUp,
            GilrsButton::DPadDown,
            GilrsButton::DPadLeft,
            GilrsButton::DPadRight,
        ]
    }

    pub fn get_binding(&self, button: Button) -> Option<Key> {
        self.key_map.iter()
            .find(|(_, b)| *b == button)
            .map(|(k, _)| *k)
    }

    pub fn set_binding(&mut self, button: Button, key: Key) {
        // Remove any existing binding for this key (to avoid duplicates)
        self.key_map.retain(|(k, _)| *k != key);
        // Remove the old binding for this button
        self.key_map.retain(|(_, b)| *b != button);
        // Add the new binding
        self.key_map.push((key, button));
    }

    pub fn get_key_name(key: Key) -> &'static str {
        match key {
            Key::A => "A",
            Key::B => "B",
            Key::C => "C",
            Key::D => "D",
            Key::E => "E",
            Key::F => "F",
            Key::G => "G",
            Key::H => "H",
            Key::I => "I",
            Key::J => "J",
            Key::K => "K",
            Key::L => "L",
            Key::M => "M",
            Key::N => "N",
            Key::O => "O",
            Key::P => "P",
            Key::Q => "Q",
            Key::R => "R",
            Key::S => "S",
            Key::T => "T",
            Key::U => "U",
            Key::V => "V",
            Key::W => "W",
            Key::X => "X",
            Key::Y => "Y",
            Key::Z => "Z",
            Key::Num0 => "0",
            Key::Num1 => "1",
            Key::Num2 => "2",
            Key::Num3 => "3",
            Key::Num4 => "4",
            Key::Num5 => "5",
            Key::Num6 => "6",
            Key::Num7 => "7",
            Key::Num8 => "8",
            Key::Num9 => "9",
            Key::ArrowUp => "Up",
            Key::ArrowDown => "Down",
            Key::ArrowLeft => "Left",
            Key::ArrowRight => "Right",
            Key::Enter => "Enter",
            Key::Space => "Space",
            Key::Tab => "Tab",
            Key::Backspace => "Backspace",
            Key::Escape => "Escape",
            Key::Delete => "Delete",
            Key::Insert => "Insert",
            Key::Home => "Home",
            Key::End => "End",
            Key::PageUp => "Page Up",
            Key::PageDown => "Page Down",
            Key::Minus => "-",
            Key::Plus => "+",
            _ => "?",
        }
    }

    pub fn get_button_name(button: Button) -> &'static str {
        match button {
            Button::A => "A",
            Button::B => "B",
            Button::Start => "Start",
            Button::Select => "Select",
            Button::Up => "Up",
            Button::Down => "Down",
            Button::Left => "Left",
            Button::Right => "Right",
            Button::L => "L (GBA)",
            Button::R => "R (GBA)",
        }
    }

    /// Returns all buttons in display order (including GBA buttons)
    pub fn all_buttons() -> &'static [Button] {
        &[
            Button::A,
            Button::B,
            Button::Start,
            Button::Select,
            Button::Up,
            Button::Down,
            Button::Left,
            Button::Right,
            Button::L,
            Button::R,
        ]
    }

    /// Try to capture a key for rebinding. Returns true if a key was captured.
    pub fn try_capture_key(&mut self, ctx: &egui::Context) -> bool {
        if let Some(button) = self.waiting_for_key {
            let captured = ctx.input(|input| {
                // Check all common keys
                let keys_to_check = [
                    Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H,
                    Key::I, Key::J, Key::K, Key::L, Key::M, Key::N, Key::O, Key::P,
                    Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X,
                    Key::Y, Key::Z, Key::Num0, Key::Num1, Key::Num2, Key::Num3,
                    Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
                    Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight,
                    Key::Enter, Key::Space, Key::Tab, Key::Backspace,
                    Key::Minus, Key::Plus,
                ];
                for key in keys_to_check {
                    if input.key_pressed(key) {
                        return Some(key);
                    }
                }
                None
            });

            if let Some(key) = captured {
                self.set_binding(button, key);
                self.waiting_for_key = None;
                return true;
            }

            // Allow Escape to cancel rebinding
            let cancelled = ctx.input(|input| input.key_pressed(Key::Escape));
            if cancelled {
                self.waiting_for_key = None;
                return true;
            }
        }
        false
    }

    pub fn process_input<E: emu_shared::EmulatorCore>(&mut self, ctx: &egui::Context, emu: &mut E) {
        // Keyboard input
        ctx.input(|input| {
            for &(key, button) in &self.key_map {
                if input.key_pressed(key) {
                    emu.press_button(button);
                }
                if input.key_released(key) {
                    emu.release_button(button);
                }
            }
        });

        // Gamepad input - collect events first to avoid borrow issues
        let mut events = Vec::new();
        if let Some(ref mut gilrs) = self.gilrs {
            while let Some(Event { event, .. }) = gilrs.next_event() {
                events.push(event);
            }
        }

        // Process collected events
        for event in events {
            match event {
                EventType::ButtonPressed(btn, _) => {
                    if let Some(button) = self.map_gamepad_button(btn) {
                        emu.press_button(button);
                    }
                }
                EventType::ButtonReleased(btn, _) => {
                    if let Some(button) = self.map_gamepad_button(btn) {
                        emu.release_button(button);
                    }
                }
                EventType::AxisChanged(axis, value, _) => {
                    self.handle_axis(emu, axis, value);
                }
                _ => {}
            }
        }
    }

    /// Cancel any pending rebind operations
    pub fn cancel_rebinding(&mut self) {
        self.waiting_for_key = None;
        self.waiting_for_gamepad_button = None;
    }

    fn map_gamepad_button(&self, btn: GilrsButton) -> Option<Button> {
        self.gamepad_map.iter()
            .find(|(gb, _)| *gb == btn)
            .map(|(_, b)| *b)
    }

    /// Try to capture a gamepad button for rebinding. Returns true if a button was captured.
    pub fn try_capture_gamepad_button(&mut self) -> bool {
        if self.waiting_for_gamepad_button.is_none() {
            return false;
        }

        let mut captured_button = None;

        // Collect events
        let mut events = Vec::new();
        if let Some(ref mut gilrs) = self.gilrs {
            while let Some(Event { event, .. }) = gilrs.next_event() {
                events.push(event);
            }
        }

        // Look for button press
        for event in events {
            if let EventType::ButtonPressed(btn, _) = event {
                captured_button = Some(btn);
                break;
            }
        }

        if let Some(btn) = captured_button {
            if let Some(button) = self.waiting_for_gamepad_button {
                self.set_gamepad_binding(button, btn);
                self.waiting_for_gamepad_button = None;
                return true;
            }
        }

        false
    }

    fn handle_axis<E: emu_shared::EmulatorCore>(&mut self, emu: &mut E, axis: Axis, value: f32) {
        const DEADZONE: f32 = 0.5;

        match axis {
            Axis::LeftStickX => {
                let new_left = value < -DEADZONE;
                let new_right = value > DEADZONE;

                if new_left != self.gamepad_state.left {
                    if new_left { emu.press_button(Button::Left); }
                    else { emu.release_button(Button::Left); }
                    self.gamepad_state.left = new_left;
                }
                if new_right != self.gamepad_state.right {
                    if new_right { emu.press_button(Button::Right); }
                    else { emu.release_button(Button::Right); }
                    self.gamepad_state.right = new_right;
                }
            }
            Axis::LeftStickY => {
                let new_up = value < -DEADZONE;
                let new_down = value > DEADZONE;

                if new_up != self.gamepad_state.up {
                    if new_up { emu.press_button(Button::Up); }
                    else { emu.release_button(Button::Up); }
                    self.gamepad_state.up = new_up;
                }
                if new_down != self.gamepad_state.down {
                    if new_down { emu.press_button(Button::Down); }
                    else { emu.release_button(Button::Down); }
                    self.gamepad_state.down = new_down;
                }
            }
            _ => {}
        }
    }
}
