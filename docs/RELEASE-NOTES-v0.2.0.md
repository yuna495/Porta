# Porta v0.2.0 — release notes draft

**Draft: package prepared for review; not published or tagged by this work.**

Porta is a lightweight Windows icon-palette launcher. Run porta.exe, then press Shift + Space to show registered apps near the cursor. Click its notification-area icon to manage entries.

- Native Rust + Win32 implementation, with no Electron or WebView.
- Apps, folders and shortcuts; multi-file drag/drop registration and insertion reordering.
- Live appearance preview, customizable colors/sizes/opacity/corners and embedded Porta artwork.
- Dark settings/tray menus with keyboard navigation.
- English initial UI, optional Japanese, editable global shortcut.
- Optional current-user sign-in startup, single-instance handoff and Explorer tray restoration.

Target: Windows 10 1703 or later, x64. Real-machine validation used Windows 10 22H2 build 19045. Windows 11 and the oldest target version have not been verified. Final resource measurements and conditions are linked in [validation](VALIDATION-v0.2.0.md), with Private Working Set and total Working Set distinguished.

Extract `Porta-v0.2.0-windows-x64.zip` and run porta.exe. No installer, external icon or extra app runtime is needed. Preserve LICENSE, THIRD_PARTY_NOTICES.md and licenses/ when redistributing. SHA256SUMS.txt records the EXE and ZIP hashes.

Known limits: OS DPI changes/mixed monitors, long-duration operation, real Explorer restart and real sign-in still require manual checks. Preview edge auto-scrolling is not implemented; use the wheel. Standard file/folder/color dialogs retain Windows appearance. Menu accessibility uses native button names/focus, with screen-reader testing pending.

License: MIT, copyright 2026 yuna495. Third-party components retain their own terms. Download assets will be attached only after the user's final review; no unpublished asset URL is advertised.
