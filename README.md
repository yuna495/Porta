[English](README.md) · [日本語](README.ja.md)

# Porta

![Porta](assets/icons/porta-64.png)

A lightweight icon-palette launcher for Windows. Press **Shift + Space** to bring your apps to the cursor, then click an icon to open it. Porta lives in the notification area and leaves your taskbar and desktop in place.

![Porta manager and live launcher preview](docs/screenshots/manager.png)

## Features

- Native Rust + Win32 application; no Electron or WebView.
- Runs from a single EXE with an embedded icon and no installer.
- Register apps, folders, Windows shortcuts and URL shortcuts, including multiple files by drag and drop.
- Edit and reorder icons in the live preview. Drag to insert; use the wheel to move between pages.
- Customize icon/cell sizes, columns, background opacity/color, padding, corners, hover appearance and borders.
- Global shortcut capture, optional launch at sign-in, single-instance handoff and tray restoration after Explorer restarts.
- Dark settings/tray menus, keyboard navigation, English and Japanese UI.

On the tested Windows 10 system, the final candidate used **1.33 MiB Private Working Set at startup** (3 entries); a separate short ordinary-idle sample recorded **0.000% CPU**. Final memory/CPU measurements and conditions are recorded in [validation](docs/VALIDATION-v0.2.0.md). Private Working Set is distinguished from total Working Set; results are specific to the test environment, not a guaranteed footprint.

## Download

Release files will be offered through [GitHub Releases](https://github.com/yuna495/Porta/releases). This checkout prepares v0.2.0; it does not publish a release or create a release tag. No unpublished download asset is linked here.

The prepared package is named `Porta-v0.2.0-windows-x64.zip`. Extract it and run `porta.exe`. Keep the included license notices when redistributing. The executable needs no external icon files or additional app runtime.

## Requirements

- Target: Windows 10 version 1703 or later, **x64**.
- Tested: Windows 10 22H2, build 19045, x64.
- Windows 10 1703 itself and Windows 11 have not been verified on real machines.

## Getting started

1. Run `porta.exe`. Click its notification-area icon to open the manager; check the tray overflow area if needed.
2. Choose **Add files** or **Add folder**, or drop files/shortcuts onto the preview. Several files can be added together.
3. Press **Shift + Space** to show the launcher near the cursor. Click an icon to launch it. Esc, loss of focus or a successful launch closes the palette.
4. Click a preview icon to edit it. **Save** stores details. **Delete** removes only the registration after confirmation; the original file is preserved.
5. Drag preview icons to reorder them. Use the wheel or page buttons for more entries; Esc cancels a drag.

Right-click the tray icon for **Open launcher**, **Manage apps** or **Exit**. Closing the manager keeps Porta running.

## Settings and appearance

The gear button opens the compact settings menu:

- **Launch at Windows sign-in** registers the current EXE for the current user. It is off until explicitly registered. Windows-side disabling is respected; stale paths can be updated explicitly.
- **Language** selects English or Japanese immediately. New configurations start in English; existing saved choices are preserved.
- **Launcher shortcut** opens key capture. Press the combination, or Esc to cancel. A conflict leaves the previous shortcut in place.

Appearance changes update the preview immediately. Choose **Apply** to save and update the real launcher. Closing the manager discards unapplied appearance changes. **Appearance details** contains colors, corners, padding, hover/border settings and an appearance-only reset.

Settings are stored in `%LOCALAPPDATA%\Porta\config.json`, including registration order, language and appearance.

## Uninstall

1. Turn off **Launch at Windows sign-in**.
2. Exit Porta from its tray menu.
3. Delete the EXE and extracted package files.
4. Only if you also want to erase settings, delete `%LOCALAPPDATA%\Porta\`. This removes registered entries and appearance preferences.

## Build

Use Rust 1.95 or later with the Windows x64 GNU toolchain and GNU `windres` on PATH. Node.js and image-generation tools are **not** required for a normal build.

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --locked
```

See [BUILD](docs/BUILD.md) for prerequisites, tests, artwork regeneration and packaging.

## Technical documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Build and packaging](docs/BUILD.md)
- [Validation and limitations](docs/VALIDATION-v0.2.0.md)
- [Repository audit](docs/REPOSITORY-AUDIT.md)
- [Release notes draft](docs/RELEASE-NOTES-v0.2.0.md)

## License

Porta is licensed under the [MIT License](LICENSE), copyright 2026 yuna495. Dependencies retain their own licenses; see [third-party notices](THIRD_PARTY_NOTICES.md) and [license texts](licenses/).
