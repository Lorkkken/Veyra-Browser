# Privacy in Veyra Browser 0.1.0-beta

Veyra adds no analytics SDK, account, developer reporting endpoint or application update service. The WebView2 Runtime has independent network behavior.

## Local data

Fresh profiles use `%LOCALAPPDATA%\Veyra Browser\WebView2`. If absent, Veyra reuses the existing `%LOCALAPPDATA%\Veyra Browser Alpha\WebView2` profile. Setup and uninstall preserve both locations. WebView2 environment overrides can redirect it. The folder contains:

- `VeyraPreferences.json` with bookmark titles, URLs, folders, locally cached favicon pixels supplied by WebView2, bar visibility, search engine, download folder and theme.
- `VeyraDownloads.json` with up to 200 persisted records including filenames, paths, times and progress.
- WebView2 storage, including site data, cache, permissions, history, extensions and potentially crash reports.

Veyra JSON files are plaintext. Protect the Windows account and backups. Up to 25 closed tabs are remembered in memory. Settings can clear engine history, disk cache and site data for all time. This does not erase bookmarks, Veyra download records, downloaded files, extensions or the closed-tab stack. Close the app before managing a profile manually. There is no private browsing mode.

## Requests and diagnostics

New Tab, Settings, Bookmarks, Extensions and Downloads are served from memory. Submitting a search sends the query to the chosen provider (Google by default, Bing or DuckDuckGo). Navigation, downloads, websites and installed extensions can make requests. Extensions may be able to access sensitive content.

Veyra enables WebView2 custom crash reporting before creating the shared environment and implements no upload handler. Local dumps may contain private content. [Microsoft documents](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy) that overall diagnostic collection is outside the app's control. Optional diagnostics follow Windows Settings → Privacy (or Privacy & security) → Diagnostics & feedback. Required diagnostics can remain active. Veyra does not change Windows settings or use undocumented Chromium switches.

Microsoft Defender SmartScreen is retained. It collects and sends information to Microsoft for reputation checks. See the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement) and [SmartScreen details](https://learn.microsoft.com/microsoft-edge/privacy-whitepaper/). Engine security, diagnostics and runtime update traffic may occur separately from page requests.

## Network observations

The [local-tab test](PERFORMANCE.md) sampled process-owned TCP/UDP rows with netstat. Both runs showed an established WebView2 TCP connection to `127.0.0.1:7890`. No socket owned directly by the Rust host was observed. The destination beyond loopback, protocol contents and purpose were not established. Short connections, DNS, UDP destinations, system services, proxy forwarding and independent updaters can escape this check. These observations cannot establish absence of telemetry.
