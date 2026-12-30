# Third-party notices

Porta itself is licensed under the MIT License; see LICENSE. The following notices do not replace the licenses of upstream components.

## Cargo dependencies

The versions below come from Cargo.lock and the Windows x64 GNU dependency graph. For dual-licensed crates we distribute under their MIT option and retain the upstream MIT notice in licenses/<crate>-<version>/. unicode-ident additionally requires its Unicode-3.0 notice. Build-time procedural macros are distinguished from runtime code; notices for generated bindings are retained conservatively.

| Component | Version | Upstream license expression | Role |
| --- | --- | --- | --- |
| itoa | 1.0.19 | MIT OR Apache-2.0 | Executable / native bindings |
| memchr | 2.8.4 | Unlicense OR MIT | Executable / native bindings |
| proc-macro2 | 1.0.113 | MIT OR Apache-2.0 | Build-time / generated bindings |
| quote | 1.0.47 | MIT OR Apache-2.0 | Build-time / generated bindings |
| serde | 1.0.230 | MIT OR Apache-2.0 | Executable / native bindings |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | Executable / native bindings |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | Build-time / generated bindings |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | Executable / native bindings |
| syn | 2.0.119 | MIT OR Apache-2.0 | Build-time / generated bindings |
| syn | 3.0.12 | MIT OR Apache-2.0 | Build-time / generated bindings |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Build-time / generated bindings |
| windows | 0.58.0 | MIT OR Apache-2.0 | Executable / native bindings |
| windows-core | 0.58.0 | MIT OR Apache-2.0 | Executable / native bindings |
| windows-implement | 0.58.0 | MIT OR Apache-2.0 | Build-time / generated bindings |
| windows-interface | 0.58.0 | MIT OR Apache-2.0 | Build-time / generated bindings |
| windows-result | 0.2.0 | MIT OR Apache-2.0 | Executable / native bindings |
| windows-strings | 0.1.0 | MIT OR Apache-2.0 | Executable / native bindings |
| windows-sys | 0.59.0 | MIT OR Apache-2.0 | Executable / native bindings |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | Executable / native bindings |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | Executable / native bindings |
| zmij | 1.0.23 | MIT | Executable / native bindings |

## Rust and native toolchain runtime

The Rust standard library and its bundled components are covered by licenses/rust/COPYRIGHT-library.html and the accompanying license texts. This is the installed Rust 1.100.1 GNU toolchain library notice, retained as an upstream document. Native runtime notices for MinGW-w64, GCC (with its Runtime Library Exception), and winpthreads are retained conservatively in licenses/native/. Inclusion of a notice does not assert that every upstream component was linked. The compiler, linker and windres executables are build tools and are not redistributed.

Windows system DLLs are supplied by Windows and are not included in the ZIP. The executable does not redistribute a WebView, Electron, Node.js, or SVG renderer.

## Asset-generation tools only

- @resvg/resvg-js 2.6.2: MPL-2.0; licenses/asset-tools/resvg-js-MPL-2.0.txt.
- pngjs 7.0.0: MIT; licenses/asset-tools/pngjs-MIT.txt.

These tools are used only to regenerate artwork. Their executables, JavaScript packages and Rust dependency graphs are not shipped in porta.exe or required for a normal Cargo build. Their notices are supplied for development provenance. The shipped files are the rendered artwork and the editable vector assets.

## Distribution

Keep LICENSE, this file, and the complete licenses/ directory with redistributed binary packages. The runtime does not need to load these files; they preserve attribution and redistribution terms. This inventory is not a claim that Porta inherits the license of every development tool.
