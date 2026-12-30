# Porta v0.2.0 — final distribution-candidate validation

This is a prepared candidate, not a published GitHub Release. No release tag was created. English is the initial language for new configurations; saved language selections are preserved. Copyright 2026 yuna495, MIT License.

## Implementation

Settings, the language submenu and tray menu now share `src/menu.rs`: a small top-level, owned GDI popup with owner-drawn native button rows. Compared with owner-drawn HMENU, this allows the outer background/border/corners to be controlled without undocumented Windows theme APIs. Fonts and palette reuse existing graphics definitions. Native buttons expose names, current values, enabled state and focus to accessibility clients; full menu-provider/screen-reader compatibility is not claimed.

Rows support arrows, Enter, right/left submenu navigation and Esc. Native mouse capture consumes dismissal clicks inside the application. Loss of activation/capture closes the popup; it does not steal foreground from another application. A single popup contains both panels. Work-area placement handles monitor edges, negative coordinates and a narrow-area fallback. Transient windows, fonts, brushes, regions and controls are released on close. The tray path does not create manager controls.

Startup state still comes from the actual current-user Run/StartupApproved values. Disabled/stale/unknown states and removal/update actions remain available. A registry-read failure disables startup editing but leaves language and hotkey access available. Tray-menu DPI follows the tray window rather than an unrelated manager monitor. Important save/validation/hotkey failures notify immediately; ordinary success messages do not restore the removed status strip.

The management layout, launcher, preview, editor, approved icon and hotkey input screen were retained. No runtime dependency, render loop or background watcher was added.

## Visual and input checks

In an isolated profile, the English dark settings menu, highlighted keyboard selection, current language/hotkey, dark language submenu and checked English item were observed. Right/Enter selected Japanese and updated the manager. A missing-name Save displayed its translated error immediately, without opening Settings. No new public screenshot was taken or substituted; both READMEs use the supplied `docs/screenshots/manager.png` unchanged.

Real taskbar mouse interaction, screen readers and real 125/150/200% OS scaling remain manual checks. Forced native drawing and geometry tests cover 96/120/144/192 DPI and negative/edge work areas; these are not real mixed-monitor tests. Synthetic tray callbacks/TaskbarCreated messages are distinguished from an actual Explorer restart.

## Tests and build

The final source is checked with the GNU toolchain, locked cached dependencies, release build and cargo fmt. The normal suite has 38 tests; eight excluded tests are individually exercised: manager, appearance, resident, icon, popup keyboard/lifetime, registration flow, actual Run roundtrip, and Shell launch using a harmless probe. Detailed completion results and hashes are recorded below/in the final JSON.

The popup test dispatches native key messages deterministically after opening, so desktop foreground policy/user movement cannot invalidate the state test. It verifies submenu entry/back/selection, disabled-item handling paths and resource ownership. Native GDI drawing is exercised at 100/125/150/200% equivalents, with 100 opening/submenu/closing cycles after warm-up. Production has no test hook. Real keyboard selection/submenu operation was checked separately through the GUI.

A clean-source copy was made from 101 explicitly staged Git inputs, excluding environment files, ignored PNG frames, caches and builds. It resides under the workspace's ignored validation directory. Builds use a distinct Cargo target directory on the data drive. Both release build and normal tests work without Node.js or pre-existing validation files. After final source updates the same isolated copy is synchronized from the index and checked again.

All retained artwork was regenerated in an isolated directory using the documented pinned tools; master SVG/PNG, ICO, preview, 64px logo and optical SVGs matched byte-for-byte. Thus the approved design was not changed and ignored intermediate PNGs are not build prerequisites.

## Repository and licensing

See REPOSITORY-AUDIT.md for the inventory and exact tracking changes. Eight reproducible PNG frames were removed from the index only; every local file was retained. Required artwork, Cargo.lock, sources and historical records remain tracked. No build output/cache was tracked. Both READMEs reference the single supplied screenshot. The screenshot contains no visible credentials, personal name or user-profile path.

Eight existing commits were scanned in selected source/docs/manifest paths for common credential/private-key patterns, with no matches. Environment-variable files were excluded completely; this is not an exhaustive secret guarantee. No history was rewritten. Upstream copyright/author text was retained in licenses rather than sanitized.

Porta's standard MIT LICENSE uses the user-confirmed holder yuna495. Cargo declares MIT. Cargo dependency MIT notices, the additional Unicode notice, Rust library notices and conservative GNU/native-runtime notices are included. Build-only procedural macros and asset tools are distinguished from executable dependencies in THIRD_PARTY_NOTICES.md. Imported DLL inspection showed Windows system DLLs, not Electron, WebView or Node runtimes.

## Measurement methods

Historical icon-implementation and compact-manager results are preserved in [the historical record](VALIDATION-v0.2.0-history.md), v0.2.0-metrics.json and v0.2.0-ui-build.json. They must not be treated as measurements of this menu-improved candidate.

Final staged measurements use the release candidate with three synthetic entries (Notepad, Explorer and a workspace folder), default appearance, 96 DPI, Windows 10 x64 build 19045 and Rust 1.100.1 GNU. Private Working Set is calculated from non-shared resident pages by a separate measurement process, so the QueryWorkingSet scratch allocation is outside the target. No Working Set trimming is used. Private Bytes and total Working Set remain separate fields.

The opt-in --final-metrics path samples every requested stage and checks the configuration remains byte-identical. It measures at 100 and 200 settings/tray opens to distinguish warm-up from cumulative growth. Its CPU interval includes creation/coordination of the measurement helper and diagnostic message dispatch; do not equate that with ordinary resident idle CPU. A separate ordinary-process CPU observation is also recorded. No helper is spawned in ordinary operation.

Prior v0.1.6/icon results used accessibility-observed interactive windows; the staged final diagnostic run may load different Shell/UIA/heap caches. Cross-build differences are descriptive, not evidence of a general memory improvement. MiB means 1024 squared bytes, and CPU percentages use one logical CPU as 100% over short sample intervals.

## Remaining manual checks

- User's final package/design approval, actual Explorer restart, real sign-out/sign-in, sleep/resume and long-duration running.
- Oldest Windows 10 1703 and Windows 11 real machines; OS scaling/mixed DPI, screen-reader behavior, actual tray mouse interaction in both taskbar themes.
- Explorer icon caching can retain an old image. Embedded resource/ICO data and WM_GETICON were verified; no cache deletion or Explorer restart was performed.
- Very small/high-scale work areas use a compact submenu fallback; real-device visual checks remain advisable.
- Drag edge auto-scroll is not implemented; use the wheel. Native file/folder/color dialogs keep Windows appearance.

## Distribution

The intended package is dist/Porta-v0.2.0-windows-x64.zip with porta.exe, LICENSE, THIRD_PARTY_NOTICES.md and the full licenses directory. SHA256SUMS.txt records EXE and ZIP hashes. Packaging builds the latest source; it does not publish or tag. The extracted package is smoke-tested with an isolated LOCALAPPDATA profile. Final measurements/package verification are appended below.

## Final measured candidate

EXE: 822,784 bytes; SHA-256 `d98ee02dbe8b9a699f87f5d3b77fe8b159b0dcbb99f68fe634345911af73c469`. ZIP: 671,447 bytes; SHA-256 `860c200fbc1d295f0468a50c1ed7d688b613e6c392281a4876bee5ba05434768`.

Normal tests: **38 passed**. All **8 ignored native/integration tests passed individually**. Format check, GNU release and isolated-source release/38-test suite passed. The popup resource test initially rejected a decrease of one USER object; its assertion was corrected to reject growth while allowing Windows to release cached objects, then it passed (GDI 16→16, USER 21→21).

| Stage | Private WS (MiB) | Total WS (MiB) | Private Bytes (MiB) | GDI | USER | Diagnostic CPU % |
|---|---:|---:|---:|---:|---:|---:|
| startup | 1.324 | 9.730 | 1.867 | 19 | 10 | 0.756 |
| manager_visible | 2.164 | 16.023 | 2.965 | 37 | 88 | 0.000 |
| settings_menu_visible | 2.168 | 16.129 | 2.969 | 45 | 92 | 0.000 |
| after_100_settings_menus | 2.172 | 16.145 | 2.973 | 41 | 88 | 0.000 |
| after_200_settings_menus | 2.172 | 16.145 | 2.973 | 41 | 88 | 0.000 |
| manager_closed | 2.102 | 16.074 | 2.965 | 35 | 22 | 0.000 |
| launcher_visible | 2.121 | 16.109 | 2.965 | 35 | 22 | 0.000 |
| after_30_launcher_cycles | 2.121 | 16.152 | 2.965 | 35 | 22 | 0.000 |
| after_100_tray_menus | 2.164 | 16.207 | 3.031 | 35 | 22 | 0.000 |
| after_200_tray_menus | 2.164 | 16.211 | 3.031 | 35 | 22 | 0.000 |

Settings 100→200: Private Working Set, Private Bytes, GDI and USER remain unchanged. Tray 100→200: those values remain unchanged. Initial cache warming increases objects before this plateau; these short tests do not prove unlimited leak-free operation.

An ordinary extracted-package process, measured externally after startup without diagnostic helpers in the target, used 1.332 MiB Private Working Set and 0.000% CPU during 2.26 seconds. This is a short observation, not an always-zero guarantee.

### Historical comparison

| Candidate | EXE bytes | Startup Private WS (MiB) | Manager Private WS (MiB) | Manager closed Private WS (MiB) |
|---|---:|---:|---:|---:|
| v0.1.6 (historical/UIA) | 591872 | 1.246 | 3.547 | 3.766 |
| v0.2.0 icon phase (historical/UIA) | 700928 | 1.332 | 3.656 | 3.898 |
| Final menu candidate (staged) | 822784 | 1.324 | 2.164 | 2.102 |

Different cache/accessibility observation conditions limit direct comparison; no universal memory reduction is claimed. Historical ordinary idle samples reported 0.000%; final ordinary startup also reported 0.000% in its short interval. Raw values and timing are retained in [final JSON](v0.2.0-final-metrics.json) and historical JSON.

The ZIP was extracted to a fresh validation directory: its EXE hash matches dist/porta.exe, it starts without external icon assets, and a second --autostart instance exits within five seconds. Normal waiting CPU was sampled on this extracted binary. All test processes were stopped afterward.

Additional drawing stress passed: 200 preview updates retained GDI 37 (USER 87→85); 500 launcher cycles retained GDI/USER 31/21; manager cycles 20→40 retained GDI/USER 31/20. Private Bytes between the last manager samples increased by 12 KiB, so a perfectly flat heap footprint is not claimed.

## Subsequent preview context-menu unification

The preview Edit/Delete popup was the remaining application-owned HMENU. `src/native.rs::preview_menu` now calls the existing `src/menu.rs::show` with the same commands, owner, cursor/keyboard anchor and DPI. Target selection, drag cancellation and the existing asynchronous Edit/Delete command handling remain unchanged. Shared palette, font, rounded border/hover, keyboard/capture handling and monitor-work-area placement are reused; no dependencies or second renderer were added. Source inspection found no remaining CreatePopupMenu/TrackPopupMenu/AppendMenu or other application-owned standard menus. System/window and native edit-control menus, along with OS dialogs, are intentionally retained.

An isolated profile on the latest release verified the dark popup, selecting a different right-clicked icon, Down moving to Delete, Esc dismissing, and Enter on Edit focusing the selected display-name field. Actual deletion was not repeated; its handler is unchanged. Screen-edge/DPI/focus-loss handling is inherited from the already validated shared implementation, not re-tested on every real monitor here. `cargo fmt -- --check` and the GNU release build passed. Full regression, integration, stress, performance and clean builds were not repeated, as requested.

Latest EXE: **822,784 bytes**, SHA-256 `4618585da32c653e000bfa15658ca48dcadfd6e28444077943bd5287727bb3e3`. Latest ZIP: **671,545 bytes**, SHA-256 `841ed3c0c3ecac9d77d188bed1704b4b374d116d3a8377837adc9e4e760703ec`. ZIP EXE bytes match dist/porta.exe. The prior performance tables/JSON above describe the earlier measured hash and remain unchanged; they are not new measurements of this update. See [updated package metadata](v0.2.0-context-menu-build.json). README contains no changed file-size/hash fields, so it was retained. Version remains 0.2.0; no release/tag was published.
