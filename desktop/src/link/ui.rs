//! Link Cable UI Window
//!
//! This module provides the egui window for managing Link Cable connections.
//! Supports both Firebase relay (room codes) and direct TCP connections.

use egui::{Color32, RichText, Ui};
use gbc_core::link::{LinkAdapter, LinkState};

use super::relay::FirebaseRelay;

/// Connection mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionMode {
    /// Firebase relay with room codes (recommended)
    #[default]
    Relay,
    /// Direct TCP connection (advanced)
    Direct,
}

/// Actions returned by the Link Cable UI
#[derive(Debug, Clone, PartialEq)]
pub enum LinkAction {
    /// No action
    None,
    /// Create a new room (relay mode)
    CreateRoom,
    /// Join a room with code (relay mode)
    JoinRoom(String),
    /// Host a game on the specified port (direct mode)
    Host(u16),
    /// Connect to a host at the specified address (direct mode)
    Connect(String),
    /// Disconnect from the current connection
    Disconnect,
    /// Copy room code to clipboard
    CopyRoomCode,
}

/// Link Cable UI state
pub struct LinkUI {
    /// Whether to show the Link Cable window
    pub show_window: bool,
    /// Current connection mode
    pub mode: ConnectionMode,
    /// Room code input (for joining)
    pub room_code_input: String,
    /// Port for hosting (direct mode)
    pub host_port: String,
    /// Address for connecting (direct mode)
    pub connect_address: String,
    /// Player name
    pub player_name: String,
    /// Status message
    pub status_message: String,
    /// Whether status is an error
    pub status_is_error: bool,
}

impl Default for LinkUI {
    fn default() -> Self {
        Self::new()
    }
}

impl LinkUI {
    pub fn new() -> Self {
        Self {
            show_window: false,
            mode: ConnectionMode::Relay,
            room_code_input: String::new(),
            host_port: "7777".to_string(),
            connect_address: "127.0.0.1:7777".to_string(),
            player_name: "Player".to_string(),
            status_message: String::new(),
            status_is_error: false,
        }
    }

    /// Set a status message
    pub fn set_status(&mut self, message: &str, is_error: bool) {
        self.status_message = message.to_string();
        self.status_is_error = is_error;
    }

    /// Clear status message
    pub fn clear_status(&mut self) {
        self.status_message.clear();
        self.status_is_error = false;
    }

    /// Show the Link Cable window and return any action to perform
    pub fn show(&mut self, ctx: &egui::Context, relay: &FirebaseRelay) -> LinkAction {
        if !self.show_window {
            return LinkAction::None;
        }

        // Get state info before entering the window closure
        let state = relay.state();
        let peer_name = relay.peer_name().map(|s| s.to_string());
        let latency = relay.latency_ms();
        let room_code = relay.room_code().map(|s| s.to_string());
        let is_host = relay.is_host();
        let is_configured = relay.is_configured();

        let mut action = LinkAction::None;
        let mut show = self.show_window;

        egui::Window::new("Link Cable")
            .open(&mut show)
            .resizable(false)
            .default_width(340.0)
            .show(ctx, |ui| {
                action = self.ui_content(
                    ui,
                    state,
                    peer_name.as_deref(),
                    latency,
                    room_code.as_deref(),
                    is_host,
                    is_configured,
                );
            });

        self.show_window = show;
        action
    }

    fn ui_content(
        &mut self,
        ui: &mut Ui,
        state: LinkState,
        peer_name: Option<&str>,
        latency: Option<u32>,
        room_code: Option<&str>,
        is_host: bool,
        is_configured: bool,
    ) -> LinkAction {
        let mut action = LinkAction::None;

        // Connection Status Header
        ui.horizontal(|ui| {
            let (color, text) = match state {
                LinkState::Disconnected => (Color32::GRAY, "Not Connected"),
                LinkState::Connecting => (Color32::YELLOW, "Connecting..."),
                LinkState::Connected => (Color32::GREEN, "Connected"),
                LinkState::Transferring => (Color32::LIGHT_BLUE, "Transferring"),
                LinkState::Error => (Color32::RED, "Error"),
            };

            // Status dot
            let dot_size = 8.0;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(dot_size, dot_size),
                egui::Sense::hover(),
            );
            ui.painter().circle_filled(rect.center(), dot_size / 2.0, color);

            ui.label(RichText::new(text).strong());
        });

        // Show connected peer info
        if state == LinkState::Connected || state == LinkState::Transferring {
            ui.add_space(4.0);
            if let Some(peer) = peer_name {
                ui.label(format!("Playing with: {}", peer));
            }
            if let Some(lat) = latency {
                ui.label(RichText::new(format!("Latency: ~{} ms", lat)).weak());
            }
        }

        // Show status message if any
        if !self.status_message.is_empty() {
            ui.add_space(4.0);
            let color = if self.status_is_error {
                Color32::LIGHT_RED
            } else {
                Color32::LIGHT_BLUE
            };
            ui.label(RichText::new(&self.status_message).color(color));
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        match state {
            LinkState::Disconnected | LinkState::Error => {
                // Mode selector
                ui.horizontal(|ui| {
                    ui.label("Mode:");
                    ui.selectable_value(&mut self.mode, ConnectionMode::Relay, "Room Code");
                    ui.selectable_value(&mut self.mode, ConnectionMode::Direct, "Direct IP");
                });

                ui.add_space(8.0);

                // Player name
                ui.horizontal(|ui| {
                    ui.label("Your Name:");
                    ui.add(egui::TextEdit::singleline(&mut self.player_name).desired_width(120.0));
                });

                ui.add_space(12.0);

                match self.mode {
                    ConnectionMode::Relay => {
                        action = self.show_relay_ui(ui, is_configured);
                    }
                    ConnectionMode::Direct => {
                        action = self.show_direct_ui(ui);
                    }
                }
            }

            LinkState::Connecting => {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    if is_host {
                        ui.label("Waiting for friend to join...");
                    } else {
                        ui.label("Connecting to room...");
                    }
                });

                // Show room code if hosting
                if let Some(code) = room_code {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label("Room Code:");
                        ui.label(RichText::new(code).strong().size(20.0).monospace());
                        if ui.button("Copy").clicked() {
                            action = LinkAction::CopyRoomCode;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Share this code with your friend").weak());
                }

                ui.add_space(12.0);
                if ui.button("Cancel").clicked() {
                    action = LinkAction::Disconnect;
                }
            }

            LinkState::Connected | LinkState::Transferring => {
                ui.add_space(8.0);
                ui.label("Link Cable is active!");
                ui.add_space(4.0);
                ui.label(RichText::new("You can now use multiplayer features").weak());
                ui.label(RichText::new("(e.g., Pokemon Trade Center, battle)").weak());

                if let Some(code) = room_code {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("Room: {}", code)).weak());
                }

                ui.add_space(12.0);
                if ui.button("Disconnect").clicked() {
                    action = LinkAction::Disconnect;
                }
            }
        }

        action
    }

    /// Show the relay (room code) UI
    fn show_relay_ui(&mut self, ui: &mut Ui, is_configured: bool) -> LinkAction {
        let mut action = LinkAction::None;

        if !is_configured {
            ui.label(RichText::new("Firebase not configured").color(Color32::LIGHT_RED));
            ui.label(RichText::new("Set up Firebase in Settings > Connection").weak());
            return action;
        }

        // Create Room section
        ui.group(|ui| {
            ui.heading("Create Room");
            ui.add_space(4.0);
            ui.label("Start a room and share the code with your friend");
            ui.add_space(8.0);
            if ui.button("Create Room").clicked() {
                action = LinkAction::CreateRoom;
                self.clear_status();
            }
        });

        ui.add_space(12.0);

        // Join Room section
        ui.group(|ui| {
            ui.heading("Join Room");
            ui.add_space(4.0);
            ui.label("Enter the room code from your friend");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Code:");
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.room_code_input)
                        .desired_width(80.0)
                        .char_limit(6)
                        .font(egui::TextStyle::Monospace)
                );

                // Auto-uppercase
                self.room_code_input = self.room_code_input.to_uppercase();

                if ui.button("Join").clicked() || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    if self.room_code_input.len() == 6 {
                        action = LinkAction::JoinRoom(self.room_code_input.clone());
                        self.clear_status();
                    } else {
                        self.set_status("Room code must be 6 characters", true);
                    }
                }
            });
        });

        action
    }

    /// Show the direct connection UI
    fn show_direct_ui(&mut self, ui: &mut Ui) -> LinkAction {
        let mut action = LinkAction::None;

        ui.label(RichText::new("Direct connection requires port forwarding").weak().small());
        ui.add_space(8.0);

        // Host section
        ui.group(|ui| {
            ui.heading("Host Game");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Port:");
                ui.add(egui::TextEdit::singleline(&mut self.host_port).desired_width(60.0));
                if ui.button("Start").clicked() {
                    if let Ok(port) = self.host_port.parse::<u16>() {
                        action = LinkAction::Host(port);
                        self.clear_status();
                    } else {
                        self.set_status("Invalid port number", true);
                    }
                }
            });
        });

        ui.add_space(12.0);

        // Join section
        ui.group(|ui| {
            ui.heading("Join Game");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Address:");
                ui.add(egui::TextEdit::singleline(&mut self.connect_address).desired_width(150.0));
            });
            ui.add_space(4.0);
            if ui.button("Connect").clicked() {
                if !self.connect_address.is_empty() {
                    action = LinkAction::Connect(self.connect_address.clone());
                    self.clear_status();
                } else {
                    self.set_status("Enter an address to connect", true);
                }
            }
            ui.label(RichText::new("Format: IP:port (e.g., 192.168.1.100:7777)").weak().small());
        });

        action
    }
}
