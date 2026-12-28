# Changelog

## v.0.1.5-stable — Veyra Browser

Stable · Lorkken · Windows 10/11 x64

- Fix folder menu spacing and focus, align the download SVG and composite a single antialiased panel edge.
- Query Windows defaults asynchronously at startup with optional session or persistent dismissal.
- Schedule checks from the last successful response and add an independent persistent update indicator.
- Always offer directory selection and produce versioned portable and installer filenames.

- Replaced per-folder delete buttons with compact rows, rename and removal actions. Folder menus anchor to the bookmark bar and show an explicit empty state.
- Refresh cached bookmark icons asynchronously after navigation, redirects and icon changes.
- Save downloads automatically with collision protection and an optional Save As prompt. Keep the compact panel footer visible and animate the toolbar icon on start.
- Aligned Windows default-app actions and added wrapping on narrow screens.
- Normalize dotted v prefixes and stable suffixes, honor GitHub channel flags and report empty, failed and successful checks separately. Support verified standalone downloads alongside installers.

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
