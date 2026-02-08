# Application Icon

Place `icon.ico` in this directory.

## Requirements

The ICO file should include the following sizes:
- 16x16 pixels
- 32x32 pixels
- 48x48 pixels
- 256x256 pixels (for high-DPI displays)

## Creating the Icon

### Option 1: Online Converter

1. Create a 256x256 PNG with your logo
2. Use an online ICO converter like https://icoconvert.com
3. Select all required sizes
4. Download and save as `icon.ico`

### Option 2: ImageMagick

```bash
# From a 256x256 PNG source
convert icon-256.png -define icon:auto-resize=256,48,32,16 icon.ico
```

### Option 3: GIMP

1. Open your source image in GIMP
2. File > Export As > icon.ico
3. Select the sizes to include
4. Export

## Placeholder

If no icon is available, the build will use the default Rust/Cargo icon.
