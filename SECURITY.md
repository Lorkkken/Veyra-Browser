# Veyra Browser v.0.1.5-stable security notes

The dependency review and performance figures below refer to the earlier Alpha build. No new security audit is implied.

## Controls reviewed

- WebView2 owns TLS validation, process isolation, sandboxing and reputation checks. No certificate bypass, sandbox exceptions or security-disabling launch switches were added.
- Top-level navigation is restricted to HTTP(S) without embedded credentials. New web windows require a user-initiated request. Address input rejects unsupported schemes. The address indicator is a navigation hint, not a certificate viewer.
- No native host objects are exposed. Internal pages use reserved URLs, CSP, no framing and no external page assets. The message handler compares sender and current top-level URL. Mutating settings commands check the active tab and the page that owns the command. Preference payloads separate bookmarks from general settings.
- Clearing data, changing permissions and managing unpacked extensions require native confirmation. Camera, microphone, location and notifications can be managed per origin.
- Download paths are checked for local drive syntax, reserved names, alternate streams and existing targets. Automatic transfers use per-download staging directories and a same-volume move without replacement. Files never open automatically. Direct opening uses an extension allowlist. Filename checks cannot guarantee file safety or rule out filesystem races.
- Resource review covered controller Close, download event unsubscription, deferred requests, WIC icon bounds, timers and GDI object cleanup. See [measurements](PERFORMANCE.md).

## Dependencies and limitations

All five direct crates are referenced. Cargo resolves two syn major versions through different procedural macros. No direct dependency was removable. A local comparison of Cargo metadata against [RustSec](https://github.com/RustSec/advisory-db) matched four crate advisories. Locked serde_json 1.0.157 falls in the patched ranges for RUSTSEC-2026-0649, 0650 and 0659. Locked windows 0.62.2 falls in the patched range for RUSTSEC-2022-0008. The advisory archive SHA-256 was `7E5914FB8F8024F5222BE2E21C18EB5F4FDB57791CE25F4BA629E4CE01113C6B`.

This was a source review, regression test and advisory comparison. No penetration testing, formal verification or long-running leak analysis was performed. Unpacked extensions run with their granted access and must be trusted. Runtime security depends on Microsoft updates and machine policy. The application and per-user installer are unsigned. The installer can open the Microsoft WebView2 page with permission.

## GitHub updates

The updater checks Cargo against the running executable's ProductVersion and compares SemVer tags by precedence. It accepts only the official Lorkkken/Veyra-Browser HTTPS release path and restricts redirects to GitHub asset hosts. Release notes render as plain text. Packages must match the declared size, version and SHA-256. Only the exact Veyra-<tag>-Setup.exe and legacy Veyra_Setup.exe filenames are eligible for the installation prompt. An exact Veyra-<tag>.exe asset can be saved with a Windows Internet zone marker. The updater never launches standalone files. A digest or SHA256SUMS.txt is required and both must agree when present. These values share the repository trust boundary. A compromised publisher account could replace both binary and checksums.

Signed installers must pass Windows trust verification and match the Cargo author display name (Lorkken). This is not a certificate pin. Unsigned packages trigger a warning. A separate native confirmation defaults to No. Windows opens the verified file normally with the Internet zone marker after the session is saved and the browser window closes.
