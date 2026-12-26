# Changelog

## 0.1.0-beta — Veyra Browser

Beta · Lorkken · Windows 10/11 x64 (x86_64)

- Integrated the official logo, native PE version resources and About page with the running WebView2 version.
- Added an English/Russian per-user installer, upgrade and removal support, Runtime detection and SHA-256 packaging.
- Bundled the MSVC runtime through static linking. Microsoft WebView2 Evergreen remains required.
- Includes the redesigned DPI-aware header, local new tab, native menus, themed startup, bookmark bar, folders and atomic background persistence from Stage 2.1.

## 0.1.0-alpha — Stage 8

- Packaged Veyra.exe for Windows x64 with local assets, third-party notices and build instructions.
- Requested lower WebView2 memory usage for hidden views and normal usage on return. No forced suspension.
- Overlapped initial controller creation with preference loading. Deferred download history until first use and removed redundant visibility changes.
- Disabled native host objects and scoped settings mutations and preference payloads to their respective internal pages.
- Enabled ThinLTO, one code generation unit and symbol stripping for Release. Added a repeatable local profiling script.

### Included from stages 1–7

Native browser frame, DPI-aware themes and motion, tabs and shortcuts, local new tab and search, engine downloads, bookmark management, settings, site permissions, profile clearing and unpacked extension controls.
