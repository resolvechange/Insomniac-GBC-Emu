# Insomniac Panda GBC/GBA Emulator

A full-featured Game Boy Color and Game Boy Advance emulator for Windows, macOS, Linux, and Android.

## Features

- Accurate Game Boy, Game Boy Color, and Game Boy Advance emulation
- Auto-detects ROM type (GB/GBC/GBA) and uses the appropriate emulator core
- Save states (5 slots)
- Game library with auto-import
- Link cable multiplayer (online via Firebase relay or direct P2P)
- Chromecast support
- ROM patching (IPS, UPS, BPS)
- Gamepad support (PlayStation, Xbox, Switch, generic controllers)
- GBA shoulder button support (L/R)
- Fast forward mode

## Download

Get the latest release for your platform from the [Releases page](https://github.com/resolvechange/Insomniac-GBC-Emu/releases).

| Platform | File |
|----------|------|
| Windows | `Insomniac-Panda-GBC-Emu-Windows-x64.msi` |
| macOS (Apple Silicon M1/M2/M3) | `Insomniac-Panda-GBC-Emu-macOS-arm64.dmg` |
| Android | `Insomniac-Panda-GBC-Emu-Android.apk` |
| Linux | `Insomniac-Panda-GBC-Emu-Linux-x64.tar.gz` |

## Installation

### Windows

1. Download the `.msi` installer
2. Double-click to install
3. Launch from Start Menu

### macOS (Apple Silicon)

1. Download `Insomniac-Panda-GBC-Emu-macOS-arm64.dmg`
2. Open the DMG file
3. Drag the app to your Applications folder
4. **First launch only:** Right-click the app → select "Open"
   - This is required because the app is not signed with an Apple Developer certificate
   - You only need to do this once; after that it opens normally

### Android

1. Download `Insomniac-Panda-GBC-Emu-Android.apk`
2. Open the APK file on your Android device
3. If prompted, enable "Install from unknown sources" in Settings
4. Install and launch the app
5. Use on-screen touch controls or connect a Bluetooth controller

### Linux

1. Download the `.tar.gz` archive
2. Extract: `tar -xzvf Insomniac-Panda-GBC-Emu-Linux-x64.tar.gz`
3. Run: `./gbc-desktop`

## Controls

### Keyboard (Default)

| Button | Key |
|--------|-----|
| D-Pad | Arrow Keys |
| A | Z |
| B | X |
| Start | Enter |
| Select | Backspace |
| L (GBA) | Q |
| R (GBA) | E |

### Save States

- **Save:** Ctrl + 1-5
- **Load:** Ctrl + Shift + 1-5

### Gamepad

Supports PlayStation, Xbox, Switch Pro, and generic USB/Bluetooth controllers. Bindings can be customized in Settings → Controls.

## Link Cable Multiplayer

Play multiplayer games like Pokemon trades or Tetris battles (GBC and GBA):

1. Both players load the same game
2. Go to **Link Cable** menu
3. Choose connection method:
   - **Online Room:** One player creates a room, shares the code, other player joins
   - **Direct P2P:** Connect directly via IP address (same network)

## Building from Source

### Prerequisites

- Rust (latest stable)
- SDL2 development libraries

### Build

```bash
# Clone the repository
git clone https://github.com/resolvechange/Insomniac-GBC-Emu.git
cd Insomniac-GBC-Emu

# Build release binary
cargo build --package gbc-desktop --release

# Run
./target/release/gbc-desktop
```

## License

This project is provided as-is for personal use.
