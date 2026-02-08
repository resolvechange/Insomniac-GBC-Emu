//! Cast UI Window
//!
//! Provides the egui window for managing Chromecast and Miracast connections.

use egui::{Color32, RichText, Ui};

use super::{CastDevice, CastManager, CastProtocol, CastState};

/// Actions returned by the Cast UI
#[derive(Debug, Clone, PartialEq)]
pub enum CastAction {
    /// No action
    None,
    /// Start device discovery
    StartDiscovery,
    /// Connect to a device
    Connect(CastDevice),
    /// Disconnect from the current device
    Disconnect,
}

/// Cast UI state
pub struct CastUI {
    /// Whether to show the Cast window
    pub show_window: bool,
    /// Index of the selected device in the list
    pub selected_device: Option<usize>,
    /// Status message to display
    pub status_message: String,
}

impl Default for CastUI {
    fn default() -> Self {
        Self::new()
    }
}

impl CastUI {
    pub fn new() -> Self {
        Self {
            show_window: false,
            selected_device: None,
            status_message: String::new(),
        }
    }

    /// Show the Cast window and return any action to perform
    pub fn show(&mut self, ctx: &egui::Context, manager: &CastManager) -> CastAction {
        if !self.show_window {
            return CastAction::None;
        }

        let state = manager.state();
        let devices = manager.devices().to_vec();
        let connected_device = manager.connected_device().map(|s| s.to_string());
        let connected_protocol = manager.connected_protocol();
        let latency = manager.latency_ms();
        let error_msg = manager.error_message().map(|s| s.to_string());
        let miracast_supported = manager.is_miracast_supported();

        let mut action = CastAction::None;
        let mut show = self.show_window;

        egui::Window::new("Cast to TV")
            .open(&mut show)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                action = self.ui_content(
                    ui,
                    state,
                    &devices,
                    connected_device.as_deref(),
                    connected_protocol,
                    latency,
                    error_msg.as_deref(),
                    miracast_supported,
                );
            });

        self.show_window = show;
        action
    }

    fn ui_content(
        &mut self,
        ui: &mut Ui,
        state: CastState,
        devices: &[CastDevice],
        connected_device: Option<&str>,
        connected_protocol: Option<CastProtocol>,
        latency: Option<u32>,
        error_msg: Option<&str>,
        miracast_supported: bool,
    ) -> CastAction {
        let mut action = CastAction::None;

        // Connection Status
        ui.horizontal(|ui| {
            let (color, text) = match state {
                CastState::Idle => (Color32::GRAY, "Not Connected"),
                CastState::Discovering => (Color32::YELLOW, "Searching..."),
                CastState::Connecting => (Color32::YELLOW, "Connecting..."),
                CastState::Casting => (Color32::GREEN, "Casting"),
                CastState::Error => (Color32::RED, "Error"),
            };

            // Status dot
            let dot_size = 8.0;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(dot_size, dot_size),
                egui::Sense::hover(),
            );
            ui.painter().circle_filled(rect.center(), dot_size / 2.0, color);

            ui.label(RichText::new(text).strong());

            // Show protocol if connected
            if let Some(protocol) = connected_protocol {
                ui.label(RichText::new(format!("({})", protocol.display_name())).weak());
            }
        });

        // Show connected device info
        if state == CastState::Casting {
            ui.add_space(4.0);
            if let Some(device) = connected_device {
                ui.label(format!("Connected to: {}", device));
            }
            if let Some(lat) = latency {
                ui.label(format!("Latency: ~{} ms", lat));
            } else if let Some(protocol) = connected_protocol {
                ui.label(RichText::new(format!("Expected: {}", protocol.latency_range())).weak());
            }
        }

        // Show error message
        if let Some(error) = error_msg {
            ui.add_space(4.0);
            ui.label(RichText::new(error).color(Color32::LIGHT_RED));
        }

        // Show status message
        if !self.status_message.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.status_message).color(Color32::LIGHT_BLUE));
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        match state {
            CastState::Idle | CastState::Error => {
                // Protocol support info (Miracast only - Chromecast disabled)
                if miracast_supported {
                    ui.horizontal(|ui| {
                        ui.label("Supported: ");
                        ui.label(RichText::new("Miracast").color(Color32::LIGHT_BLUE));
                    });
                }
                ui.add_space(4.0);

                // Device list (Miracast only)
                ui.heading("Available Devices");
                ui.add_space(4.0);

                // Filter to only show Miracast devices
                let miracast_devices: Vec<_> = devices.iter()
                    .enumerate()
                    .filter(|(_, d)| d.protocol == CastProtocol::Miracast)
                    .collect();

                if miracast_devices.is_empty() {
                    ui.label(RichText::new("No Miracast devices found").weak());
                    ui.label(RichText::new("Click 'Search' to find wireless displays").weak().small());
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for (idx, device) in miracast_devices.iter() {
                                let is_selected = self.selected_device == Some(*idx);

                                ui.horizontal(|ui| {
                                    let response = ui.selectable_label(
                                        is_selected,
                                        &device.name
                                    );

                                    ui.label(RichText::new("[Miracast]")
                                        .small()
                                        .color(Color32::LIGHT_BLUE));

                                    if response.clicked() {
                                        self.selected_device = Some(*idx);
                                    }

                                    if response.double_clicked() {
                                        action = CastAction::Connect((*device).clone());
                                    }
                                });
                            }
                        });

                    // Show latency hint for selected device
                    if let Some(idx) = self.selected_device {
                        if let Some(device) = devices.get(idx) {
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!(
                                "Expected latency: {}",
                                device.protocol.latency_range()
                            )).weak().small());
                        }
                    }
                }

                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if ui.button("Search").clicked() {
                        action = CastAction::StartDiscovery;
                        self.selected_device = None;
                    }

                    let can_connect = self.selected_device.is_some() && !devices.is_empty();
                    if ui.add_enabled(can_connect, egui::Button::new("Cast")).clicked() {
                        if let Some(idx) = self.selected_device {
                            if let Some(device) = devices.get(idx) {
                                action = CastAction::Connect(device.clone());
                            }
                        }
                    }
                });

                ui.add_space(4.0);
                ui.label(RichText::new("Double-click a device to connect").weak().small());

                // Miracast hint if not supported
                if !miracast_supported {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Miracast requires Windows 10+ with Wi-Fi Direct support").weak().small());
                    ui.label(RichText::new("Make sure your PC has a compatible wireless adapter").weak().small());
                }
            }

            CastState::Discovering => {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Searching for Miracast devices...");
                });

                // Show Miracast devices only
                let miracast_devices: Vec<_> = devices.iter()
                    .filter(|d| d.protocol == CastProtocol::Miracast)
                    .collect();

                if !miracast_devices.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Miracast Devices:").color(Color32::LIGHT_BLUE));
                    for device in &miracast_devices {
                        ui.label(format!("  - {}", device.name));
                    }
                }
            }

            CastState::Connecting => {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Connecting...");
                });

                if let Some(protocol) = connected_protocol {
                    ui.label(RichText::new(format!("Using {}", protocol.display_name())).weak());
                }

                ui.add_space(8.0);
                if ui.button("Cancel").clicked() {
                    action = CastAction::Disconnect;
                }
            }

            CastState::Casting => {
                ui.add_space(8.0);
                ui.label("Gameplay is being cast to your TV.");
                ui.label(RichText::new("Input stays on this device.").weak());

                ui.add_space(4.0);
                if let Some(protocol) = connected_protocol {
                    let hint = match protocol {
                        CastProtocol::Miracast => "Miracast has ~50-100ms latency.",
                        _ => "",
                    };
                    if !hint.is_empty() {
                        ui.label(RichText::new(hint).weak().small());
                    }
                }

                ui.add_space(8.0);
                if ui.button("Stop Casting").clicked() {
                    action = CastAction::Disconnect;
                }
            }
        }

        action
    }
}
