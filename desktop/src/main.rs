#![cfg_attr(windows, windows_subsystem = "windows")]

mod audio;
mod renderer;
mod input;
mod gui;
mod debugger;
mod shaders;
mod link;
mod cast;
mod library_manager;
mod library_ui;
mod patcher_ui;

use eframe::egui;
use gbc_core::{Emulator, SCREEN_WIDTH, SCREEN_HEIGHT};
use gbc_core::link::LinkAdapter;
use gui::{GuiState, GuiAction};
use std::path::PathBuf;
use std::time::{Instant, Duration};

// Game Boy runs at ~59.7275 FPS (4194304 Hz CPU / 70224 cycles per frame)
const TARGET_FRAME_TIME: Duration = Duration::from_nanos(16_742_706); // 1/59.7275 sec

/// High-precision frame timing using spin-wait hybrid.
///
/// Windows `thread::sleep()` has ~15ms granularity, which causes audio crackling
/// due to inconsistent frame pacing. This function uses sleep for the bulk of
/// the wait time, then spin-waits for the final ~2ms to achieve sub-millisecond
/// precision.
fn spin_sleep_until(deadline: Instant) {
    // Sleep for bulk of time (leave 2ms margin for spin)
    let now = Instant::now();
    if let Some(sleep_duration) = deadline.checked_duration_since(now) {
        if sleep_duration > Duration::from_millis(2) {
            std::thread::sleep(sleep_duration - Duration::from_millis(2));
        }
    }

    // Spin-wait for remaining time (sub-millisecond precision)
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([SCREEN_WIDTH as f32 * 3.0 + 20.0, SCREEN_HEIGHT as f32 * 3.0 + 60.0])
            .with_title("Insomniac Panda GBC Emu"),
        ..Default::default()
    };

    eframe::run_native(
        "Insomniac Panda GBC Emu",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}

struct App {
    emu: Emulator,
    renderer: renderer::EmuRenderer,
    input_mapper: input::InputMapper,
    gui: GuiState,
    debugger: debugger::Debugger,
    audio: Option<audio::AudioOutput>,
    rom_loaded: bool,
    save_path: Option<PathBuf>,
    /// Skip next frame when audio buffer overflows (backpressure mechanism)
    skip_next_frame: bool,
    // Game library
    library_manager: library_manager::LibraryManager,
    library_ui: library_ui::LibraryUI,
    current_game: Option<String>,
    // Link cable networking
    link_relay: link::FirebaseRelay,
    link_direct: link::NetworkLink,
    link_ui: link::ui::LinkUI,
    link_settings: link::ConnectionSettings,
    // Chromecast support
    cast_manager: cast::CastManager,
    cast_ui: cast::ui::CastUI,
    // ROM Patcher
    patcher_ui: patcher_ui::PatcherUI,
}

impl App {
    fn new() -> Self {
        let mut emu = Emulator::new();

        let audio = match audio::AudioOutput::new() {
            Ok(a) => {
                // Update APU sample rate to match audio device
                println!("Setting APU sample rate to {} Hz", a.sample_rate);
                emu.bus.apu.mixer.set_sample_rate(a.sample_rate as f32);
                Some(a)
            }
            Err(e) => {
                eprintln!("Audio initialization failed: {}", e);
                None
            }
        };
        Self {
            emu,
            renderer: renderer::EmuRenderer::new(),
            input_mapper: input::InputMapper::new(),
            gui: GuiState::new(),
            debugger: debugger::Debugger::new(),
            audio,
            rom_loaded: false,
            save_path: None,
            skip_next_frame: false,
            library_manager: library_manager::LibraryManager::new(),
            library_ui: library_ui::LibraryUI::new(),
            current_game: None,
            link_relay: link::FirebaseRelay::new(link::FirebaseConfig::default()),
            link_direct: link::NetworkLink::new(),
            link_ui: link::ui::LinkUI::new(),
            link_settings: link::ConnectionSettings::new(),
            cast_manager: cast::CastManager::new(),
            cast_ui: cast::ui::CastUI::new(),
            patcher_ui: patcher_ui::PatcherUI::new(),
        }
    }

    fn open_rom(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Game Boy ROMs", &["gb", "gbc"])
            .pick_file()
        {
            match std::fs::read(&path) {
                Ok(data) => {
                    // Get filename for library entry
                    let filename = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("unknown.gb");

                    // Auto-import to library
                    match self.library_manager.import_or_get_entry(&data, filename) {
                        Ok(entry) => {
                            self.load_game_from_entry(&entry, data);
                        }
                        Err(e) => {
                            // Fall back to direct load if import fails
                            eprintln!("Library import failed: {}", e);
                            self.load_rom_directly(data, path);
                        }
                    }
                }
                Err(e) => eprintln!("Failed to read file: {}", e),
            }
        }
    }

    /// Load a game from a library entry.
    fn load_game_from_entry(&mut self, entry: &gbc_core::library::LibraryEntry, rom_data: Vec<u8>) {
        match self.emu.load_rom(rom_data.clone()) {
            Ok(()) => {
                self.rom_loaded = true;
                self.current_game = Some(entry.id.clone());

                // Set save path using library paths
                let save_path = self.library_manager.get_save_path(entry);
                self.save_path = Some(save_path.clone());

                // Try loading battery save from library
                if save_path.exists() {
                    if let Ok(save_data) = std::fs::read(&save_path) {
                        self.emu.load_save(&save_data);
                    }
                }

                // Update last played timestamp
                self.library_manager.update_last_played(&entry.id);

                // Update game hash for link cable (use global_checksum from ROM header for cross-platform compatibility)
                let hash = entry.global_checksum as u32;
                self.link_relay.set_game_hash(hash);
                self.link_direct.set_game_hash(hash);

                self.gui.show_status(format!("Loaded: {}", entry.title));
            }
            Err(e) => {
                self.gui.show_status(format!("Failed to load ROM: {}", e));
            }
        }
    }

    /// Load a ROM directly without library (fallback).
    fn load_rom_directly(&mut self, data: Vec<u8>, path: PathBuf) {
        match self.emu.load_rom(data.clone()) {
            Ok(()) => {
                self.rom_loaded = true;
                self.gui.rom_path = Some(path.clone());
                self.current_game = None;

                // Try loading battery save
                let sav_path = path.with_extension("sav");
                if sav_path.exists() {
                    if let Ok(save_data) = std::fs::read(&sav_path) {
                        self.emu.load_save(&save_data);
                    }
                }
                self.save_path = Some(sav_path);

                // Update game hash for link cable (use global_checksum from ROM header for cross-platform compatibility)
                let hash = if data.len() >= 0x150 {
                    ((data[0x14E] as u32) << 8) | (data[0x14F] as u32)
                } else {
                    0
                };
                self.link_relay.set_game_hash(hash);
                self.link_direct.set_game_hash(hash);
            }
            Err(e) => eprintln!("Failed to load ROM: {}", e),
        }
    }

    /// Load a game from the library by ID.
    fn load_game_from_library(&mut self, id: &str) {
        if let Some(entry) = self.library_manager.library.find_by_id(id).cloned() {
            match self.library_manager.load_rom(&entry) {
                Ok(rom_data) => {
                    self.load_game_from_entry(&entry, rom_data);
                }
                Err(e) => {
                    self.gui.show_status(format!("Failed to load: {}", e));
                }
            }
        }
    }

    /// Import a ROM from file dialog into the library.
    fn import_rom_to_library(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Game Boy ROMs", &["gb", "gbc"])
            .pick_file()
        {
            match self.library_manager.import_rom(&path) {
                Ok(entry) => {
                    self.gui.show_status(format!("Imported: {}", entry.title));
                }
                Err(e) => {
                    self.gui.show_status(e);
                }
            }
        }
    }

    fn apply_patch_to_file(&mut self) -> Option<PathBuf> {
        // Get paths from patcher_ui
        let rom_path = self.patcher_ui.rom_path()?.clone();
        let patch_path = self.patcher_ui.patch_path()?.clone();
        let output_path = self.patcher_ui.get_output_path()?;

        // Read ROM file
        let mut rom_data = match std::fs::read(&rom_path) {
            Ok(data) => data,
            Err(e) => {
                self.patcher_ui.set_status(&format!("Failed to read ROM: {}", e), true);
                return None;
            }
        };

        // Read patch file
        let patch_data = match std::fs::read(&patch_path) {
            Ok(data) => data,
            Err(e) => {
                self.patcher_ui.set_status(&format!("Failed to read patch: {}", e), true);
                return None;
            }
        };

        // Apply patch
        if let Err(e) = gbc_core::patcher::apply_patch(&mut rom_data, &patch_data) {
            self.patcher_ui.set_status(&format!("Failed to apply patch: {}", e), true);
            return None;
        }

        // Write patched ROM to new file
        if let Err(e) = std::fs::write(&output_path, &rom_data) {
            self.patcher_ui.set_status(&format!("Failed to write patched ROM: {}", e), true);
            return None;
        }

        let output_name = output_path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("patched ROM");
        self.patcher_ui.set_status(&format!("Created: {}", output_name), false);

        Some(output_path)
    }

    /// Load a ROM from a given path (used after patching)
    fn load_rom_from_path(&mut self, path: &PathBuf) {
        match std::fs::read(path) {
            Ok(data) => {
                // Get filename for library entry
                let filename = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown.gb");

                // Auto-import to library
                match self.library_manager.import_or_get_entry(&data, filename) {
                    Ok(entry) => {
                        self.load_game_from_entry(&entry, data);
                    }
                    Err(e) => {
                        // Fall back to direct load if import fails
                        eprintln!("Library import failed: {}", e);
                        self.load_rom_directly(data, path.clone());
                    }
                }
            }
            Err(e) => {
                self.gui.show_status(format!("Failed to read file: {}", e));
            }
        }
    }

    fn save_battery(&self) {
        if let (Some(path), Some(data)) = (&self.save_path, self.emu.save_data()) {
            let _ = std::fs::write(path, data);
        }
    }

    fn get_state_path(&self, slot: u8) -> Option<PathBuf> {
        // Use library path if game is from library
        if let Some(ref id) = self.current_game {
            if let Some(entry) = self.library_manager.library.find_by_id(id) {
                return Some(self.library_manager.get_state_path(entry, slot));
            }
        }
        // Fall back to ROM path for non-library games
        self.gui.rom_path.as_ref().map(|rom| {
            rom.with_extension(format!("slot{}.state", slot))
        })
    }

    fn save_state_to_slot(&mut self, slot: u8) {
        if !self.rom_loaded {
            self.gui.show_status("No ROM loaded".to_string());
            return;
        }

        // Prepare MBC state before serialization
        self.emu.bus.prepare_for_save();

        if let Some(state_path) = self.get_state_path(slot) {
            match serde_json::to_string(&self.emu) {
                Ok(json) => {
                    match std::fs::write(&state_path, json) {
                        Ok(()) => self.gui.show_status(format!("Saved to slot {}", slot)),
                        Err(e) => self.gui.show_status(format!("Save failed: {}", e)),
                    }
                }
                Err(e) => self.gui.show_status(format!("Serialize failed: {}", e)),
            }
        }
    }

    fn load_state_from_slot(&mut self, slot: u8) {
        if !self.rom_loaded {
            self.gui.show_status("No ROM loaded".to_string());
            return;
        }

        if let Some(state_path) = self.get_state_path(slot) {
            if !state_path.exists() {
                self.gui.show_status(format!("Slot {} is empty", slot));
                return;
            }

            match std::fs::read_to_string(&state_path) {
                Ok(json) => {
                    match serde_json::from_str::<Emulator>(&json) {
                        Ok(mut loaded_emu) => {
                            // Restore framebuffer which is skipped in serde
                            loaded_emu.ppu.framebuffer = vec![255; gbc_core::SCREEN_WIDTH * gbc_core::SCREEN_HEIGHT * 3];

                            // Re-create MBC from original ROM before restoring state
                            if let Some(ref cart) = self.emu.cartridge {
                                let mbc = gbc_core::memory::mbc::create_mbc(cart);
                                loaded_emu.bus.set_mbc(mbc);
                                loaded_emu.bus.restore_from_save();
                                loaded_emu.cartridge = Some(cart.clone());
                            }

                            self.emu = loaded_emu;
                            self.gui.show_status(format!("Loaded slot {}", slot));
                        }
                        Err(e) => self.gui.show_status(format!("Load failed: {}", e)),
                    }
                }
                Err(e) => self.gui.show_status(format!("Read failed: {}", e)),
            }
        }
    }

    fn run_frame_with_breakpoints(&mut self) {
        use gbc_core::link::LinkState;

        let mut frame_cycles = 0u32;
        let _use_link = self.link_relay.state() == LinkState::Connected
            || self.link_direct.state() == LinkState::Connected;

        while frame_cycles < gbc_core::CYCLES_PER_FRAME {
            // Check breakpoint before each instruction
            if !self.debugger.breakpoints.is_empty() &&
               self.debugger.check_breakpoint(self.emu.cpu.regs.pc) {
                self.gui.paused = true;
                return;
            }

            // Use network-aware step when link is connected
            frame_cycles += if self.link_relay.state() == LinkState::Connected {
                self.emu.step_with_link(&mut self.link_relay)
            } else if self.link_direct.state() == LinkState::Connected {
                self.emu.step_with_link(&mut self.link_direct)
            } else {
                self.emu.step()
            };
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Process input (keyboard and gamepad)
        self.input_mapper.process_input(ctx, &mut self.emu);

        // Handle save/load slot keyboard shortcuts
        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            let shift = i.modifiers.shift;

            for (key, slot) in [
                (egui::Key::Num1, 1u8),
                (egui::Key::Num2, 2),
                (egui::Key::Num3, 3),
                (egui::Key::Num4, 4),
                (egui::Key::Num5, 5),
            ] {
                if i.key_pressed(key) && ctrl {
                    if shift {
                        // Ctrl+Shift+N = Load slot N
                        self.load_state_from_slot(slot);
                    } else {
                        // Ctrl+N = Save slot N
                        self.save_state_to_slot(slot);
                    }
                }
            }
        });

        // Menu bar
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            match self.gui.menu_bar(ui) {
                GuiAction::OpenRom => self.open_rom(),
                GuiAction::ApplyPatch => {
                    self.patcher_ui.show_window = true;
                }
                GuiAction::SaveStateSlot(slot) => {
                    self.save_state_to_slot(slot);
                }
                GuiAction::LoadStateSlot(slot) => {
                    self.load_state_from_slot(slot);
                }
                GuiAction::Reset => {
                    if let Some(ref cart) = self.emu.cartridge {
                        let rom = cart.rom.clone();
                        let _ = self.emu.load_rom(rom);
                    }
                }
                GuiAction::Quit => {
                    self.save_battery();
                    std::process::exit(0);
                }
                GuiAction::ShowGameLibrary => {
                    self.library_ui.show_window = true;
                }
                GuiAction::ShowLinkCable => {
                    self.link_ui.show_window = true;
                }
                GuiAction::ShowConnectionSettings => {
                    self.link_settings.show_window = true;
                }
                GuiAction::ShowCast => {
                    self.cast_ui.show_window = true;
                }
                GuiAction::None => {}
            }
        });

        // Game Library window
        if self.library_ui.show_window {
            match self.library_ui.show(ctx, &self.library_manager) {
                library_ui::LibraryAction::PlayGame(id) => {
                    self.library_ui.show_window = false;
                    self.load_game_from_library(&id);
                }
                library_ui::LibraryAction::ImportRom => {
                    self.import_rom_to_library();
                }
                library_ui::LibraryAction::DeleteGame(id) => {
                    self.library_manager.delete_game(&id);
                }
                library_ui::LibraryAction::DeleteGameWithSaves(id) => {
                    self.library_manager.delete_game_with_saves(&id);
                }
                library_ui::LibraryAction::None => {}
            }
        }

        // ROM Patcher window
        if self.patcher_ui.show_window {
            match self.patcher_ui.show(ctx) {
                patcher_ui::PatcherAction::SelectRom => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Game Boy ROMs", &["gb", "gbc"])
                        .pick_file()
                    {
                        self.patcher_ui.set_rom_path(path);
                    }
                }
                patcher_ui::PatcherAction::SelectPatch => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Patch files", &["ips", "ups", "bps"])
                        .pick_file()
                    {
                        self.patcher_ui.set_patch_path(path);
                    }
                }
                patcher_ui::PatcherAction::Apply => {
                    let load_after = self.patcher_ui.load_after_patch();
                    if let Some(output_path) = self.apply_patch_to_file() {
                        if load_after {
                            self.load_rom_from_path(&output_path);
                            self.patcher_ui.show_window = false;
                            self.patcher_ui.reset();
                        }
                    }
                }
                patcher_ui::PatcherAction::None => {}
            }
        }

        // Run emulation with audio-driven frame pacing
        if self.rom_loaded && !self.gui.paused {
            // Check for breakpoints before running
            if self.debugger.check_breakpoint(self.emu.cpu.regs.pc) {
                self.gui.paused = true;
            } else if self.skip_next_frame {
                // Skip frame to let audio buffer drain (overflow recovery)
                self.skip_next_frame = false;
            } else {
                // Audio-driven pacing: run frame only if audio buffer needs samples
                // This prevents buffer overflow (crackling) and underrun (silence)
                let should_run = if let Some(ref audio) = self.audio {
                    if self.gui.fast_forward {
                        true  // Always run in fast-forward
                    } else {
                        !audio.should_throttle()  // Run if buffer < 50%
                    }
                } else {
                    true  // No audio, just run
                };

                if should_run {
                    // Run frames - fast forward runs 4x
                    let frames = if self.gui.fast_forward { 4 } else { 1 };
                    for _ in 0..frames {
                        self.run_frame_with_breakpoints();
                    }

                    // Handle audio samples
                    let mut samples = self.emu.drain_audio_samples();

                    // Apply volume control
                    let volume = self.gui.volume;
                    for sample in &mut samples {
                        sample.0 *= volume;
                        sample.1 *= volume;
                    }

                    if let Some(ref audio) = self.audio {
                        if !self.gui.fast_forward {
                            // Blocking push with 5ms timeout - creates backpressure like Android
                            let queued = audio.queue_samples_blocking(&samples, Duration::from_millis(5));
                            if queued < samples.len() {
                                // Buffer overflow - skip next frame to let audio catch up
                                self.skip_next_frame = true;
                            }
                        }
                        // Fast-forward: discard audio to prevent overflow
                        // The samples are already drained above, so we just don't queue them
                    }

                    // Send to Chromecast if casting (only in normal mode)
                    if self.cast_manager.is_casting() && !self.gui.fast_forward {
                        self.cast_manager.send_frame(self.emu.framebuffer());
                        self.cast_manager.send_audio(&samples);
                    }

                    // Fast-forward only: use spin-wait to prevent runaway speed
                    // Normal mode relies on blocking audio push for timing
                    if self.gui.fast_forward {
                        // Cap fast-forward at ~4x speed
                        let frame_start = Instant::now();
                        let deadline = frame_start + Duration::from_micros(4186); // ~16.7ms / 4
                        spin_sleep_until(deadline);
                    }
                }
            }

            // Always request repaint for continuous emulation
            ctx.request_repaint();
        }

        // Render screen
        self.renderer.update_texture(ctx, self.emu.framebuffer());

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ref tex) = self.renderer.texture {
                let available = ui.available_size();

                // Calculate scale to fit while maintaining aspect ratio
                let scale_x = available.x / SCREEN_WIDTH as f32;
                let scale_y = available.y / SCREEN_HEIGHT as f32;
                let scale = scale_x.min(scale_y).max(1.0); // At least 1x scale

                let size = egui::vec2(SCREEN_WIDTH as f32 * scale, SCREEN_HEIGHT as f32 * scale);

                // Center the image
                ui.centered_and_justified(|ui| {
                    ui.image(egui::load::SizedTexture::new(tex.id(), size));
                });

                // Display status message overlay
                if let Some(status) = self.gui.get_status() {
                    let screen_rect = ui.max_rect();
                    let text_pos = egui::pos2(screen_rect.left() + 10.0, screen_rect.bottom() - 30.0);
                    ui.painter().text(
                        text_pos,
                        egui::Align2::LEFT_BOTTOM,
                        &status,
                        egui::FontId::proportional(16.0),
                        egui::Color32::WHITE,
                    );
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("No ROM loaded. File > Open ROM...");
                });
            }
        });

        // Debugger window
        if self.gui.show_debugger {
            self.debugger.show(ctx, &self.emu);
        }

        // Controls window
        if self.gui.show_controls {
            // Try to capture key/gamepad button if rebinding
            self.input_mapper.try_capture_key(ctx);
            self.input_mapper.try_capture_gamepad_button();

            egui::Window::new("Controls")
                .open(&mut self.gui.show_controls)
                .resizable(true)
                .default_width(400.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        // === Connected Gamepads Section ===
                        ui.heading("Connected Controllers");
                        ui.add_space(4.0);

                        let gamepads = self.input_mapper.get_connected_gamepads();
                        if gamepads.is_empty() {
                            ui.label("No controllers detected.");
                            ui.label("Connect a Bluetooth or USB controller to use it.");
                        } else {
                            for gamepad in &gamepads {
                                ui.horizontal(|ui| {
                                    let status = if gamepad.is_connected { "[Connected]" } else { "[Disconnected]" };
                                    ui.label(format!("{} {}", status, gamepad.name));
                                });
                            }
                        }
                        ui.add_space(8.0);

                        ui.separator();
                        ui.add_space(8.0);

                        // === Keyboard Controls Section ===
                        ui.heading("Keyboard Controls");
                        ui.add_space(4.0);

                        egui::Grid::new("keyboard_controls_grid")
                            .num_columns(3)
                            .spacing([20.0, 4.0])
                            .striped(true)
                            .show(ui, |ui| {
                                ui.strong("Button");
                                ui.strong("Key");
                                ui.strong("");
                                ui.end_row();

                                for &button in input::InputMapper::all_buttons() {
                                    ui.label(input::InputMapper::get_button_name(button));

                                    let is_waiting = self.input_mapper.waiting_for_key == Some(button);
                                    if is_waiting {
                                        ui.strong("Press any key...");
                                    } else if let Some(key) = self.input_mapper.get_binding(button) {
                                        ui.label(input::InputMapper::get_key_name(key));
                                    } else {
                                        ui.label("Unbound");
                                    }

                                    let rebind_text = if is_waiting { "Cancel" } else { "Rebind" };
                                    if ui.button(rebind_text).clicked() {
                                        if is_waiting {
                                            self.input_mapper.waiting_for_key = None;
                                        } else {
                                            self.input_mapper.cancel_rebinding();
                                            self.input_mapper.waiting_for_key = Some(button);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });

                        ui.add_space(4.0);
                        if ui.button("Reset Keyboard to Defaults").clicked() {
                            self.input_mapper.reset_keyboard_to_defaults();
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        // === Gamepad Controls Section ===
                        ui.heading("Gamepad Controls");
                        ui.add_space(4.0);
                        ui.label("Supports PlayStation, Xbox, Switch, and generic controllers.");
                        ui.add_space(4.0);

                        egui::Grid::new("gamepad_controls_grid")
                            .num_columns(3)
                            .spacing([20.0, 4.0])
                            .striped(true)
                            .show(ui, |ui| {
                                ui.strong("Button");
                                ui.strong("Gamepad Button");
                                ui.strong("");
                                ui.end_row();

                                for &button in input::InputMapper::all_buttons() {
                                    ui.label(input::InputMapper::get_button_name(button));

                                    let is_waiting = self.input_mapper.waiting_for_gamepad_button == Some(button);
                                    if is_waiting {
                                        ui.strong("Press gamepad button...");
                                    } else if let Some(gp_btn) = self.input_mapper.get_gamepad_binding(button) {
                                        ui.label(input::InputMapper::get_gilrs_button_name(gp_btn));
                                    } else {
                                        ui.label("Unbound");
                                    }

                                    let rebind_text = if is_waiting { "Cancel" } else { "Rebind" };
                                    if ui.button(rebind_text).clicked() {
                                        if is_waiting {
                                            self.input_mapper.waiting_for_gamepad_button = None;
                                        } else {
                                            self.input_mapper.cancel_rebinding();
                                            self.input_mapper.waiting_for_gamepad_button = Some(button);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });

                        ui.add_space(4.0);
                        if ui.button("Reset Gamepad to Defaults").clicked() {
                            self.input_mapper.reset_gamepad_to_defaults();
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);

                        if ui.button("Reset All to Defaults").clicked() {
                            self.input_mapper.reset_to_defaults();
                        }
                    });
                });
        }

        // Settings window
        if self.gui.show_settings {
            egui::Window::new("Settings")
                .open(&mut self.gui.show_settings)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("Audio");
                    ui.add_space(4.0);
                    ui.add(egui::Slider::new(&mut self.gui.volume, 0.0..=1.0).text("Volume"));
                });
        }

        // Connection settings window
        if self.link_settings.show(&ctx) {
            // Settings were saved, update the relay config
            let config = self.link_settings.to_config();
            self.link_relay.set_config(config);
        }

        // Link Cable window
        if self.link_ui.show_window {
            // Update player name in link adapters
            self.link_relay.set_player_name(&self.link_ui.player_name);
            self.link_direct.set_player_name(self.link_ui.player_name.clone());

            match self.link_ui.show(ctx, &self.link_relay) {
                link::ui::LinkAction::CreateRoom => {
                    match self.link_relay.create_room() {
                        Ok(code) => {
                            self.link_ui.set_status(&format!("Room created: {}", code), false);
                        }
                        Err(e) => {
                            self.link_ui.set_status(&e, true);
                        }
                    }
                }
                link::ui::LinkAction::JoinRoom(code) => {
                    if let Err(e) = self.link_relay.join_room(&code) {
                        self.link_ui.set_status(&e, true);
                    }
                }
                link::ui::LinkAction::Host(port) => {
                    if let Err(e) = self.link_direct.host(port) {
                        self.link_ui.set_status(&e, true);
                    }
                }
                link::ui::LinkAction::Connect(addr) => {
                    if let Err(e) = self.link_direct.connect(&addr) {
                        self.link_ui.set_status(&e, true);
                    }
                }
                link::ui::LinkAction::Disconnect => {
                    self.link_relay.disconnect();
                    self.link_direct.disconnect();
                }
                link::ui::LinkAction::CopyRoomCode => {
                    if let Some(code) = self.link_relay.room_code() {
                        ctx.copy_text(code.to_string());
                        self.link_ui.set_status("Room code copied!", false);
                    }
                }
                link::ui::LinkAction::None => {}
            }
        }

        // Tick link adapters
        self.link_relay.tick();
        self.link_direct.tick();

        // Check for relay errors and display them
        if let Some(error) = self.link_relay.last_error() {
            self.link_ui.set_status(error, true);
            self.link_relay.clear_error();
        }

        // Cast window
        // Poll cast events
        self.cast_manager.poll_events();

        if self.cast_ui.show_window {
            match self.cast_ui.show(ctx, &self.cast_manager) {
                cast::ui::CastAction::StartDiscovery => {
                    self.cast_manager.start_discovery();
                }
                cast::ui::CastAction::Connect(device) => {
                    self.cast_manager.connect(device);
                }
                cast::ui::CastAction::Disconnect => {
                    self.cast_manager.disconnect();
                }
                cast::ui::CastAction::None => {}
            }
        }

    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_battery();
        self.cast_manager.shutdown();
    }
}
