# Build, test and package

## Requirements

- Windows x64, Rust 1.95 or newer (validated with 1.100.1).
- Rust `stable-x86_64-pc-windows-gnu` toolchain.
- MinGW-w64 GNU `windres` on PATH, or process `WINDRES` pointing to it.

A normal build uses the committed ICO and needs neither Node.js nor image tools. Keep Cargo.lock tracked and use `--locked`. Existing CARGO_TARGET_DIR/cache paths are respected. Keep large build artifacts off a space-constrained system drive.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu build --release --locked
cargo fmt -- --check
cargo +stable-x86_64-pc-windows-gnu test --locked
```

Use `--offline` when dependencies are already cached. `build.rs` copies the committed ICO into OUT_DIR and generates ICON/VERSIONINFO resources. Version data comes from Cargo.toml. No external icon is needed beside the EXE.

## Native tests

Exit Porta first: tests exercise global hotkeys and single-instance state. Run ignored tests individually with one thread, from the repository root:

```powershell
cargo +stable-x86_64-pc-windows-gnu test --locked v013_manager_regression -- --ignored --test-threads=1
cargo +stable-x86_64-pc-windows-gnu test --locked v015_appearance_regression -- --ignored --test-threads=1
cargo +stable-x86_64-pc-windows-gnu test --locked v016_resident_regression -- --ignored --test-threads=1
cargo +stable-x86_64-pc-windows-gnu test --locked v020_icon_regression -- --ignored --test-threads=1
cargo +stable-x86_64-pc-windows-gnu test --locked popup_keyboard_and_lifetime -- --ignored --test-threads=1
cargo +stable-x86_64-pc-windows-gnu test --locked manager_flow_regression -- --ignored --test-threads=1
cargo +stable-x86_64-pc-windows-gnu test --locked actual_run_roundtrip_restores_original -- --ignored --test-threads=1
```

The Run-value test temporarily changes the current user's Porta value and restores its original type/bytes, including on Rust panic. Do not run it across sign-out/shutdown. Other native tests use isolated `.verification` files. Synthetic TaskbarCreated tests do not restart Explorer.

`shell_launch_smoke` launches process variable `PORTA_SMOKE_TARGET`, otherwise Notepad. For automation use a dedicated harmless probe EXE; it is not bundled. Do not target a program with unintended side effects.

## Regenerate artwork (optional)

The approved SVG/optical variants remain in assets/icons. Regeneration needs Node.js only for this optional step:

```powershell
npm install --prefix .verification/v020/tools --cache D:\DevCache\npm --ignore-scripts --no-audit --no-fund @resvg/resvg-js@2.6.2 pngjs@7.0.0
node tools/generate-icons.cjs
```

The tool directory can be supplied as the script's first argument. Segoe UI is used only for preview labels. Intermediate size PNGs are ignored, except the README's 64px logo. SVG/PNG/ICO extensions are not globally ignored.

## Package

`tools/package.ps1` builds the current GNU release and creates dist/porta.exe, the ZIP and SHA256SUMS.txt. It respects CARGO_TARGET_DIR and publishes/tags nothing. With a populated cache:

```powershell
powershell -ExecutionPolicy Bypass -File tools/package.ps1 -Offline
```

The ZIP contains LICENSE, THIRD_PARTY_NOTICES.md and the complete licenses directory. Windows supplies system DLLs; no extra app runtime or icon file is needed to start it. Preserve legal documents when redistributing.

## Clean-source check

Create an isolated copy of explicitly tracked staged source, excluding environment-variable files and ignored artifacts. Build there with a separate Cargo target directory. Do not clean or reset the user's worktree. The final validation record describes the exact result. Normal build/tests must work without Node.js or pre-existing `.verification` files.
