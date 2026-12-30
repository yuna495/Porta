# Repository audit for v0.2.0

## Scope

The initial worktree contained only the user-provided, untracked `docs/screenshots/manager.png`. No user changes were discarded. Git status, tracked files and tracked-but-ignored files were inspected before cleanup. No local file was deleted, no history was rewritten, and no release/tag was published.

Environment-variable files were excluded from every inventory/content/history search under the workspace rules. This audit cannot establish their contents or history. Secret-pattern scanning is a limited check, not a guarantee that every possible secret has been detected.

## Before and after

The original layout already had src/, assets/icons/, tools/ and historical validation records. These were kept. Added public material consists of LICENSE, THIRD_PARTY_NOTICES.md, licenses/, English README.md, Japanese README.ja.md, ARCHITECTURE.md, BUILD.md and release-note drafts. The supplied manager screenshot is used unchanged by both READMEs. No launcher/appearance screenshot was added.

All Rust sources, Cargo.lock, build.rs, the committed ICO, master SVG/PNG, optical SVGs, official preview and the README's 64px logo remain necessary. Normal Cargo builds read the ICO directly and do not invoke Node.js.

## Tracking changes

The following intermediate PNGs were individually removed from the index with `git rm --cached`; their local files were preserved:

- assets/icons/porta-16.png
- assets/icons/porta-20.png
- assets/icons/porta-24.png
- assets/icons/porta-32.png
- assets/icons/porta-40.png
- assets/icons/porta-48.png
- assets/icons/porta-128.png
- assets/icons/porta-256.png

References were checked: build.rs and icon tests require porta.ico, and the generator produces the preview from in-memory frames. These PNGs are reproducible outputs, not source-build prerequisites. The 64px PNG remains tracked because both READMEs display it.

.gitignore now groups Rust/distribution artifacts, validation/tool caches, exact intermediate image paths, personal editor/OS state and secret material. Cargo.lock and required artwork are retained. No image extension is globally ignored. No previously tracked build output or verification cache required removal.

## Privacy and history

Eight existing commits were scanned within selected source/document/manifest paths for common GitHub/AWS/API-token patterns and private-key headers. No matches were found. Checks for the known local user/workspace path forms also produced no matches; synthetic Unicode test paths and generic cache paths were retained when meaningful. Historical validation records were not deleted merely for age.

The supplied manager.png was reviewed. It shows a drive-root target and application UI, with no visible credentials, personal name or user-profile path. Upstream authors' names in license notices are intentionally preserved attribution, not local-user metadata to sanitize.

No claim is made about excluded environment-variable files or secrets outside the selected patterns/paths. No history-removal operation was performed.

## Follow-up verification

The final validation record contains clean-source build, artwork regeneration, link checking, tracked-input checks and binary/package hashes. Distribution binaries and ZIPs stay ignored and are intended for a future GitHub Releases attachment, after user approval.
