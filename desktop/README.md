# GBC Desktop - Windows Installer

## Prerequisites

1. **Rust** - Install from https://rustup.rs
2. **cargo-wix** - Install with: `cargo install cargo-wix`
3. **WiX Toolset v3** - Download from https://wixtoolset.org/releases/

## Building the Installer

### 1. Build the Release Binary

```bash
cargo build --release
```

### 2. Download OpenH264 DLL

Download the OpenH264 DLL from Cisco's releases:
https://github.com/cisco/openh264/releases

Place `openh264-2.x.x-win64.dll` as `openh264.dll` in `target/release/`

### 3. Create Application Icon

Create `assets/icon.ico` with the following sizes:
- 16x16
- 32x32
- 48x48
- 256x256

You can use tools like ImageMagick or online ICO converters.

### 4. Create Installer Graphics (Optional)

For custom installer graphics:
- `wix/Banner.bmp` - 493x58 pixels
- `wix/Dialog.bmp` - 493x312 pixels

### 5. Build MSI Installer

```bash
cargo wix --nocapture
```

The installer will be created at: `target/wix/gbc-desktop-{version}-x86_64.msi`

## Installer Features

- **Start Menu shortcut** - "Insomniac Panda GBC Emu" in Start Menu
- **Desktop shortcut** - Optional desktop shortcut
- **File associations** - Double-click .gb/.gbc files to open
- **Per-user installation** - No admin rights required
- **Clean uninstall** - Removes all files and registry entries

## File Associations

After installation, the following file types will be associated:
- `.gb` - Game Boy ROM
- `.gbc` - Game Boy Color ROM

## Verification

1. Install MSI on a clean Windows system
2. Check Start Menu for shortcut
3. Double-click a .gb or .gbc file
4. Verify the emulator opens with the ROM loaded
5. Test uninstall removes all files

## Upgrading

The installer supports in-place upgrades. Installing a new version will:
1. Detect the existing installation
2. Uninstall the old version
3. Install the new version
4. Preserve user settings (in AppData)
