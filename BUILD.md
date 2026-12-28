# Building Veyra Browser v.0.1.5-stable

Stable · Lorkken · Windows 10/11 x64 (x86_64)

Use Windows x64, Visual Studio Build Tools with **Desktop development with C++**, the Windows SDK, Rust stable MSVC and the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Tested with rustc and Cargo 1.101.0. The project links the WebView2 loader and MSVC runtime statically. WebView2 Evergreen must still be installed. The executable embeds HTML, CSS, PNGs, a seven-size ICO and VERSIONINFO.

Install PowerShell 7.4+, Inno Setup 7 with Russian language support, and the Rust documentation component for redistribution notices. The build looks for rc.exe in RC, PATH or the Windows SDK. To use a nonstandard Windows SDK, set WindowsSdkDir or RC. Run commands from the repository root so Cargo reads .cargo/config.toml.

From the repository root in PowerShell:

~~~powershell
rustup toolchain install stable-x86_64-pc-windows-msvc
rustup override set stable-x86_64-pc-windows-msvc
rustup component add rustfmt clippy rust-docs
cargo fetch --locked
cargo fmt --all -- --check
cargo check --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --release --locked
.\target\release\Veyra.exe
~~~

Use `cargo run` for Debug or `cargo run -- https://example.org/` with an initial URL. No Node.js, external assets or development server are required.

## Local package

Run `pwsh -NoProfile -File ./build-release.ps1`. The script discovers MSVC dumpbin and ISCC.exe, checks the artwork, builds Release, audits native imports and publishes the local package to dist. It calls packaging/veyra.iss and writes SHA256SUMS.txt for Veyra-v.0.1.5-stable.exe and Veyra-v.0.1.5-stable-Setup.exe. It never signs, installs or uploads files. Use Inno Setup 7 for a native x64 installer. Recent Inno Setup 6 installations are also searched as a fallback.

Version strings come from Cargo.toml for the application. Keep AppVersion and FileVersion in packaging/veyra.iss synchronized. Preserve the installer AppId across updates. See [installation and upgrade instructions](README.md#install-and-run).

Keep THIRD_PARTY_NOTICES.txt with the binary. Refresh notices on dependency changes using the exact package licenses from Cargo metadata, the webview2-rs repository license and the matching Microsoft.Web.WebView2 NuGet LICENSE.txt and NOTICE.txt. The current loader is 1.0.3800.47.

For a reproducible local workload, see [Performance](PERFORMANCE.md). The optional profiling tool requires PowerShell 7.4+, interactive desktop access and permission to read Win32_Process and netstat. It does not change the default profile.

## Optional integration tests

Run `cargo test engine::settings_test::settings_flow -- --ignored --exact` in an interactive Windows session with WebView2. It creates disposable profiles and serves test data on loopback. Run `cargo test updates::tests::live_channels -- --ignored --exact --nocapture` to check GitHub release metadata without downloading packages.
