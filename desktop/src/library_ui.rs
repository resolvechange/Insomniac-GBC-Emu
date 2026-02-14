//! Library UI for displaying and managing the game library.

use crate::library_manager::LibraryManager;
use egui::{Context, RichText, ScrollArea, Ui};

/// UI state for the game library window.
pub struct LibraryUI {
    /// Whether to show the library window
    pub show_window: bool,
    /// Currently selected game ID
    selected_game: Option<String>,
    /// Search filter text
    search_filter: String,
    /// Game pending deletion (for confirmation dialog)
    pending_delete: Option<String>,
    /// Whether to delete saves when deleting game
    delete_saves: bool,
}

/// Actions that can result from library UI interaction.
#[derive(Debug, Clone)]
pub enum LibraryAction {
    None,
    /// Play a game by its ID
    PlayGame(String),
    /// Import a ROM file
    ImportRom,
    /// Delete a game by its ID (ROM only)
    DeleteGame(String),
    /// Delete a game and all its saves
    DeleteGameWithSaves(String),
}

impl Default for LibraryUI {
    fn default() -> Self {
        Self::new()
    }
}

impl LibraryUI {
    pub fn new() -> Self {
        Self {
            show_window: false,
            selected_game: None,
            search_filter: String::new(),
            pending_delete: None,
            delete_saves: false,
        }
    }

    /// Show the library window and return any action to perform.
    pub fn show(&mut self, ctx: &Context, library: &LibraryManager) -> LibraryAction {
        let mut action = LibraryAction::None;

        // Delete confirmation dialog
        if self.pending_delete.is_some() {
            let mut close_dialog = false;
            let pending_id = self.pending_delete.clone().unwrap();

            egui::Window::new("Delete Game")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Are you sure you want to delete this game?");
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.delete_saves, "Also delete save files");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() {
                            if self.delete_saves {
                                action = LibraryAction::DeleteGameWithSaves(pending_id.clone());
                            } else {
                                action = LibraryAction::DeleteGame(pending_id.clone());
                            }
                            close_dialog = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close_dialog = true;
                        }
                    });
                });

            if close_dialog {
                self.pending_delete = None;
                self.delete_saves = false;
                // Return the delete action immediately
                return action;
            }

            // Don't process main window while dialog is open
            return action;
        }

        let mut open = self.show_window;

        egui::Window::new("Game Library")
            .open(&mut open)
            .default_width(700.0)
            .default_height(400.0)
            .resizable(true)
            .show(ctx, |ui| {
                action = self.show_content(ui, library);
            });

        self.show_window = open;
        action
    }

    fn show_content(&mut self, ui: &mut Ui, library: &LibraryManager) -> LibraryAction {
        let mut action = LibraryAction::None;

        // Toolbar
        ui.horizontal(|ui| {
            if ui.button("Import ROM...").clicked() {
                action = LibraryAction::ImportRom;
            }

            ui.separator();

            ui.label("Search:");
            ui.add(egui::TextEdit::singleline(&mut self.search_filter).desired_width(200.0));

            if !self.search_filter.is_empty() && ui.button("Clear").clicked() {
                self.search_filter.clear();
            }
        });

        ui.separator();

        // Game list
        if library.library.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(RichText::new("Your library is empty").size(16.0));
                ui.add_space(8.0);
                ui.label("Click 'Import ROM...' to add games");
            });
        } else {
            // Get filtered entries
            let entries = if self.search_filter.is_empty() {
                library.library.entries_sorted()
            } else {
                library.library.search(&self.search_filter)
            };

            // Table header
            egui::Grid::new("library_header")
                .num_columns(5)
                .spacing([8.0, 4.0])
                .min_col_width(40.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("Type").strong());
                    ui.label(RichText::new("Title").strong());
                    ui.label(RichText::new("Save").strong());
                    ui.label(RichText::new("").strong()); // Play button column
                    ui.label(RichText::new("").strong()); // Delete button column
                    ui.end_row();
                });

            ui.separator();

            // Scrollable game list
            ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("library_games")
                    .num_columns(5)
                    .spacing([8.0, 6.0])
                    .min_col_width(40.0)
                    .striped(true)
                    .show(ui, |ui| {
                        for entry in entries {
                            // Type indicator
                            let type_color = match entry.platform {
                                gbc_core::library::LibraryGameType::Gba => egui::Color32::from_rgb(180, 100, 255),
                                _ => match entry.cgb_flag {
                                    gbc_core::cartridge::CgbFlag::CgbOnly => egui::Color32::from_rgb(100, 180, 255),
                                    gbc_core::cartridge::CgbFlag::CgbCompatible => egui::Color32::from_rgb(180, 180, 100),
                                    gbc_core::cartridge::CgbFlag::DmgOnly => egui::Color32::from_rgb(150, 150, 150),
                                },
                            };
                            ui.label(RichText::new(entry.type_indicator()).color(type_color));

                            // Title - use filename (without extension) as it has the full name
                            // ROM header titles are limited to 11-16 chars
                            let title = entry.file_name
                                .strip_suffix(".gb")
                                .or_else(|| entry.file_name.strip_suffix(".gbc"))
                                .or_else(|| entry.file_name.strip_suffix(".gba"))
                                .or_else(|| entry.file_name.strip_suffix(".GB"))
                                .or_else(|| entry.file_name.strip_suffix(".GBC"))
                                .or_else(|| entry.file_name.strip_suffix(".GBA"))
                                .unwrap_or(&entry.file_name);

                            let is_selected = self.selected_game.as_ref() == Some(&entry.id);
                            if ui.selectable_label(is_selected, title).clicked() {
                                self.selected_game = Some(entry.id.clone());
                            }

                            // Save indicator
                            let has_save = library.has_save(entry);
                            if has_save {
                                ui.label(RichText::new("[S]").color(egui::Color32::GREEN));
                            } else {
                                ui.label("");
                            }

                            // Play button
                            if ui.button("Play").clicked() {
                                action = LibraryAction::PlayGame(entry.id.clone());
                            }

                            // Delete button
                            if ui.button("Delete").clicked() {
                                self.pending_delete = Some(entry.id.clone());
                            }

                            ui.end_row();
                        }
                    });
            });

            // Status bar
            ui.separator();
            ui.horizontal(|ui| {
                let count = library.library.len();
                ui.label(format!(
                    "{} game{}",
                    count,
                    if count == 1 { "" } else { "s" }
                ));

                if !self.search_filter.is_empty() {
                    let filtered_count = library.library.search(&self.search_filter).len();
                    ui.label(format!("({} shown)", filtered_count));
                }
            });
        }

        action
    }
}
