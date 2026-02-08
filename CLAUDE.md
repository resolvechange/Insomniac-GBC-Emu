# Project Build Instructions

## CRITICAL: Changes Are NOT Complete Until Installer Is Rebuilt

Code changes alone are not testable. The user runs the MSI/APK installer, not cargo builds.

**A fix is only "done" when the installer has been rebuilt.**

---

## Desktop (Windows MSI)

After making desktop code changes, ALWAYS run these commands before telling user changes are ready:

```bash
cargo build --package gbc-desktop --release
```

Then build the MSI:

```bash
cd D:\myemu\gbc-emulator\desktop\wix
wix build -o gbc-desktop.msi main.wxs -d "ExeDir=D:\myemu\gbc-emulator\target\release"
```

**Output:** `D:\myemu\gbc-emulator\desktop\wix\gbc-desktop.msi`

---

## Android (APK)

After making Android/core code changes for mobile, ALWAYS rebuild the APK:

```bash
cd D:\myemu\gbc-emulator\android
./gradlew assembleRelease
```

**Output:** `D:\myemu\gbc-emulator\android\app\build\outputs\apk\release\app-release.apk`

For debug builds:
```bash
./gradlew assembleDebug
```

---

## Checklist Before Saying "Ready to Test"

1. Code changes made
2. Build succeeded (cargo build / gradlew)
3. Installer rebuilt (MSI / APK)
4. Confirm installer timestamp is current
5. THEN tell user it's ready
