//! Connection Settings UI
//!
//! Provides the settings window for viewing Firebase connection status.

use egui::{Color32, RichText, Ui};

use super::relay::FirebaseConfig;

/// Connection settings UI state
pub struct ConnectionSettings {
    /// Whether to show the settings window
    pub show_window: bool,
    /// Status message
    pub status_message: String,
    /// Whether status is an error
    pub status_is_error: bool,
}

impl Default for ConnectionSettings {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionSettings {
    pub fn new() -> Self {
        Self {
            show_window: false,
            status_message: String::new(),
            status_is_error: false,
        }
    }

    /// Create the hardcoded FirebaseConfig
    pub fn to_config(&self) -> FirebaseConfig {
        FirebaseConfig::from_project_id("gbc-emu")
    }

    /// Settings are always valid (hardcoded)
    pub fn is_valid(&self) -> bool {
        true
    }

    /// Show the settings window
    /// Returns true if settings were saved
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        if !self.show_window {
            return false;
        }

        let mut show = self.show_window;

        egui::Window::new("Connection Settings")
            .open(&mut show)
            .resizable(false)
            .default_width(350.0)
            .show(ctx, |ui| {
                self.ui_content(ui);
            });

        self.show_window = show;
        false // No save action needed
    }

    fn ui_content(&mut self, ui: &mut Ui) {
        ui.heading("Link Cable Connection");
        ui.add_space(8.0);

        ui.label("Server: gbc-emu-default-rtdb.firebaseio.com");
        ui.label(RichText::new("Using built-in multiplayer server").weak());

        ui.add_space(12.0);

        // Status message
        if !self.status_message.is_empty() {
            let color = if self.status_is_error {
                Color32::LIGHT_RED
            } else {
                Color32::LIGHT_GREEN
            };
            ui.label(RichText::new(&self.status_message).color(color));
            ui.add_space(8.0);
        }

        // Test button
        if ui.button("Test Connection").clicked() {
            self.test_connection();
        }
    }

    fn test_connection(&mut self) {
        let config = self.to_config();
        let url = format!("{}/rooms.json?shallow=true", config.database_url);

        self.status_message = "Testing...".to_string();
        self.status_is_error = false;

        match ureq::get(&url).call() {
            Ok(response) => {
                if response.status() == 200 {
                    self.status_message = "Connection successful!".to_string();
                    self.status_is_error = false;
                } else {
                    self.status_message = format!("Server returned: {}", response.status());
                    self.status_is_error = true;
                }
            }
            Err(e) => {
                self.status_message = format!("Connection failed: {}", e);
                self.status_is_error = true;
            }
        }
    }
}
