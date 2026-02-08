use egui::Ui;
use std::path::PathBuf;
use std::time::Instant;

pub struct GuiState {
    pub show_settings: bool,
    pub show_debugger: bool,
    pub show_controls: bool,
    #[allow(dead_code)]
    pub show_link_cable: bool,
    #[allow(dead_code)]
    pub show_cast: bool,
    pub rom_path: Option<PathBuf>,
    pub volume: f32,
    pub fast_forward: bool,
    pub paused: bool,
    /// Status message with timestamp for auto-dismissal
    pub status_message: Option<(String, Instant)>,
}

impl GuiState {
    pub fn new() -> Self {
        Self {
            show_settings: false,
            show_debugger: false,
            show_controls: false,
            show_link_cable: false,
            show_cast: false,
            rom_path: None,
            volume: 1.0,
            fast_forward: false,
            paused: false,
            status_message: None,
        }
    }

    pub fn show_status(&mut self, message: String) {
        self.status_message = Some((message, Instant::now()));
    }

    /// Returns current status message if still valid (within 3 seconds)
    pub fn get_status(&mut self) -> Option<String> {
        if let Some((ref msg, instant)) = self.status_message {
            if instant.elapsed().as_secs() < 3 {
                return Some(msg.clone());
            }
        }
        self.status_message = None;
        None
    }

    pub fn menu_bar(&mut self, ui: &mut Ui) -> GuiAction {
        let mut action = GuiAction::None;

        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Game Library...").clicked() {
                    action = GuiAction::ShowGameLibrary;
                    ui.close_menu();
                }
                if ui.button("Open ROM...").clicked() {
                    action = GuiAction::OpenRom;
                    ui.close_menu();
                }
                if ui.button("Apply Patch...").clicked() {
                    action = GuiAction::ApplyPatch;
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Save State", |ui| {
                    for slot in 1..=5u8 {
                        let label = format!("Slot {}    Ctrl+{}", slot, slot);
                        if ui.button(label).clicked() {
                            action = GuiAction::SaveStateSlot(slot);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Load State", |ui| {
                    for slot in 1..=5u8 {
                        let label = format!("Slot {}    Ctrl+Shift+{}", slot, slot);
                        if ui.button(label).clicked() {
                            action = GuiAction::LoadStateSlot(slot);
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                if ui.button("Reset").clicked() {
                    action = GuiAction::Reset;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    action = GuiAction::Quit;
                }
            });

            ui.menu_button("Emulation", |ui| {
                if ui.button(if self.paused { "Resume" } else { "Pause" }).clicked() {
                    self.paused = !self.paused;
                    ui.close_menu();
                }
                ui.checkbox(&mut self.fast_forward, "Fast Forward");
            });

            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.show_debugger, "Debugger");
                ui.checkbox(&mut self.show_controls, "Controls");
                ui.checkbox(&mut self.show_settings, "Settings");
            });

            ui.menu_button("Multiplayer", |ui| {
                if ui.button("Link Cable...").clicked() {
                    action = GuiAction::ShowLinkCable;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Connection Settings...").clicked() {
                    action = GuiAction::ShowConnectionSettings;
                    ui.close_menu();
                }
            });

            ui.menu_button("Cast", |ui| {
                if ui.button("Cast to TV...").clicked() {
                    action = GuiAction::ShowCast;
                    ui.close_menu();
                }
            });
        });

        action
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuiAction {
    None,
    OpenRom,
    ApplyPatch,
    SaveStateSlot(u8),
    LoadStateSlot(u8),
    Reset,
    Quit,
    ShowGameLibrary,
    ShowLinkCable,
    ShowConnectionSettings,
    ShowCast,
}
