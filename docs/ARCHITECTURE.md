# Architecture

Porta is a Windows x64 Rust executable using Win32 directly. There is no browser runtime, render loop, resident worker thread or filesystem polling loop. The main thread blocks in GetMessageW between events. Short tooltip/tray-retry timers stop when their work is finished.

## Windows and input

`native.rs` owns a hidden top-level manager window, a layered topmost launcher and transient controls. The hidden manager receives TaskbarCreated broadcasts; it is not a message-only window. Manager controls/theme/preview buffers are created on demand and released on close. The launcher keeps a small shared icon cache.

`resident.rs` acquires a session-local named mutex containing the user's SID before UI, hotkey, tray or configuration writes. A ready event bounds duplicate-start handoff to 1.5 seconds. Manual duplicates asynchronously request the existing manager; `--autostart` duplicates exit silently. OS handle cleanup permits restart after a crash.

Hotkey registration uses RegisterHotKey. The existing key-capture screen enables a keyboard hook only during capture, preserving conflict detection and cancellation. New configurations use English. Explicit saved language choices remain unchanged.

## Rendering

`manager_layout.rs` calculates logical-pixel manager placement. `layout.rs` owns launcher grid geometry, pages, hit testing and insertion. `reorder.rs` inserts items rather than swapping them.

`scene.rs` converts settings and DPI into a common scene. `composite.rs` performs premultiplied BGRA composition for background opacity, anti-aliased corners, hover and an optional inner border. Icons retain their opacity. Launcher and preview share this path; management selection/drag decoration is separate. `graphics.rs` owns paint-scoped buffers and GDI handles.

`icons.rs` extracts suitable source resolutions through Shell/icon APIs, respects shortcut-specific icons and downsamples premultiplied pixels. Acquisition occurs on registration or necessary refresh, not each paint. Source/size caches are shared where possible.

## Settings and tray menus

`menu.rs` implements a compact owned popup with native owner-drawn button rows. Settings, language submenu and tray share measuring, drawing, positioning, focus and input. One popup contains both submenu panels, so focus between panels does not dismiss it. Resources are transient and independent of manager controls; the tray menu does not build management UI.

Native buttons expose names/current values, enabled state and focus through Windows accessibility. Arrows, Enter, left/right and Esc are handled explicitly. This is a button-based popup, not a full UI Automation menu provider; screen-reader behavior needs real-device testing. Mouse capture consumes dismissal clicks within the app. Lost activation/capture cancels the popup. Placement uses work areas and DPI, with a narrow-area fallback.

Important save/validation/hotkey failures queue an immediate translated dialog. Routine successes do not recreate the removed status strip. Settings retains the latest error and conditional startup repair/removal actions.

## Configuration and OS integration

`config.rs` reads `%LOCALAPPDATA%\Porta\config.json`: ordered entries, hotkey, language and appearance. Missing fields receive defaults; corrupt data retains protection behavior. App names/arguments/paths are not translated. Appearance is a draft until Apply; closing discards it. Reordering saves immediately.

`startup.rs` reads the actual current-user Run value named Porta. Explicit actions set a quoted absolute EXE plus `--autostart`, or remove only that value. StartupApproved is read only, with unknown formats treated conservatively. No startup JSON flag is used and no Run write happens on ordinary launch.

Initial tray registration and TaskbarCreated restoration share MODIFY/add/version logic. Version-4 callbacks preserve mouse/keyboard actions. Failure retries once per second, at most three attempts. Hotkeys/configuration are not rewritten on restoration.

## Embedded icon and diagnostics

`build.rs` uses GNU windres to embed the committed ICO and Cargo-generated VERSIONINFO. No image tool or build crate is required. `app_icon.rs` supplies class defaults and DPI-sized owned icons for WM_SETICON and the tray. Equal sizes share handles; owned and LR_SHARED lifetimes are distinct. No logo entry is added to the palette.

`metrics.rs` is opt-in. Ordinary operation does not query Working Set or spawn measurement processes. Validation distinguishes Private Working Set, total Working Set, Private Bytes, CPU and GDI/USER counts. Synthetic messages are distinguished from real Explorer/login tests.
