use std::path::PathBuf;

pub struct PatcherUI {
    pub show_window: bool,
    rom_path: Option<PathBuf>,
    patch_path: Option<PathBuf>,
    output_name: String,
    load_after_patch: bool,
    status_message: Option<(String, bool)>, // (message, is_error)
}

pub enum PatcherAction {
    None,
    SelectRom,
    SelectPatch,
    Apply,
}

impl PatcherUI {
    pub fn new() -> Self {
        Self {
            show_window: false,
            rom_path: None,
            patch_path: None,
            output_name: String::new(),
            load_after_patch: true,
            status_message: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> PatcherAction {
        let mut action = PatcherAction::None;

        let mut open = self.show_window;
        egui::Window::new("ROM Patcher")
            .open(&mut open)
            .resizable(false)
            .default_width(400.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);

                // Source ROM selection
                ui.label("Source ROM:");
                ui.horizontal(|ui| {
                    let rom_text = self.rom_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("No ROM selected");

                    ui.add_sized(
                        [280.0, 20.0],
                        egui::TextEdit::singleline(&mut rom_text.to_string())
                            .interactive(false)
                    );

                    if ui.button("Select ROM...").clicked() {
                        action = PatcherAction::SelectRom;
                    }
                });

                ui.add_space(8.0);

                // Patch file selection
                ui.label("Patch File:");
                ui.horizontal(|ui| {
                    let patch_text = self.patch_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("No patch selected");

                    ui.add_sized(
                        [280.0, 20.0],
                        egui::TextEdit::singleline(&mut patch_text.to_string())
                            .interactive(false)
                    );

                    if ui.button("Select Patch...").clicked() {
                        action = PatcherAction::SelectPatch;
                    }
                });

                ui.add_space(8.0);

                // Output filename
                ui.label("Output Filename:");
                ui.add_sized(
                    [ui.available_width(), 20.0],
                    egui::TextEdit::singleline(&mut self.output_name)
                );

                ui.add_space(8.0);

                // Load after patch checkbox
                ui.checkbox(&mut self.load_after_patch, "Load patched ROM after creation");

                ui.add_space(12.0);

                // Apply button
                let can_apply = self.rom_path.is_some()
                    && self.patch_path.is_some()
                    && !self.output_name.is_empty();

                ui.add_enabled_ui(can_apply, |ui| {
                    if ui.add_sized([ui.available_width(), 30.0], egui::Button::new("Apply Patch")).clicked() {
                        action = PatcherAction::Apply;
                    }
                });

                ui.add_space(8.0);

                // Status message
                if let Some((ref msg, is_error)) = self.status_message {
                    let color = if is_error {
                        egui::Color32::from_rgb(255, 100, 100)
                    } else {
                        egui::Color32::from_rgb(100, 255, 100)
                    };
                    ui.colored_label(color, msg);
                } else {
                    ui.label("Status: Ready");
                }
            });

        self.show_window = open;
        action
    }

    pub fn set_rom_path(&mut self, path: PathBuf) {
        // Generate default output name based on ROM name
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            let ext = path.extension()
                .and_then(|s| s.to_str())
                .unwrap_or("gbc");
            self.output_name = format!("{}_patched.{}", stem, ext);
        }
        self.rom_path = Some(path);
        self.status_message = None;
    }

    pub fn set_patch_path(&mut self, path: PathBuf) {
        self.patch_path = Some(path);
        self.status_message = None;
    }

    pub fn set_status(&mut self, message: &str, is_error: bool) {
        self.status_message = Some((message.to_string(), is_error));
    }

    pub fn rom_path(&self) -> Option<&PathBuf> {
        self.rom_path.as_ref()
    }

    pub fn patch_path(&self) -> Option<&PathBuf> {
        self.patch_path.as_ref()
    }

    pub fn load_after_patch(&self) -> bool {
        self.load_after_patch
    }

    /// Generate the full output path, handling name conflicts
    pub fn get_output_path(&self) -> Option<PathBuf> {
        let rom_path = self.rom_path.as_ref()?;
        let parent = rom_path.parent()?;

        let base_output = parent.join(&self.output_name);

        // If file doesn't exist, use as-is
        if !base_output.exists() {
            return Some(base_output);
        }

        // File exists, find a unique name
        let stem = base_output.file_stem()?.to_str()?;
        let ext = base_output.extension().and_then(|s| s.to_str()).unwrap_or("gbc");

        for i in 2..100 {
            let new_name = format!("{}_{}.{}", stem, i, ext);
            let new_path = parent.join(&new_name);
            if !new_path.exists() {
                return Some(new_path);
            }
        }

        None
    }

    /// Reset state after successful patch
    pub fn reset(&mut self) {
        self.rom_path = None;
        self.patch_path = None;
        self.output_name.clear();
        self.status_message = None;
    }
}
