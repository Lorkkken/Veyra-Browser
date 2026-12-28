# Privacy in Veyra Browser v.0.1.5-stable

Veyra adds no analytics SDK, account or developer reporting endpoint. The WebView2 Runtime has independent network behavior.

## Local data

Fresh profiles use `%LOCALAPPDATA%\Veyra Browser\WebView2`. If absent, Veyra reuses the existing `%LOCALAPPDATA%\Veyra Browser Alpha\WebView2` profile. Setup and uninstall preserve both locations. WebView2 environment overrides can redirect it. The folder contains:

- `VeyraPreferences.json` with bookmark titles, URLs, folders, locally cached favicon pixels supplied by WebView2, bar visibility, search engine, download folder and prompt preference, latest eligible release and last successful check, theme, home preferences and quick links.
- Optional session recovery uses the same JSON file. It stores window placement and ordered tab addresses, excluding query strings, fragments, credentials and some common secret-bearing paths. Other paths may contain personal data. Disable restoration in General to discard the saved session.
- Optional local suggestions store up to 50 recent queries and 200 site origins with visit counts. Disabling suggestions clears these entries. Search and browsing history can be cleared separately. Shift+Delete removes a selected history item. Bookmarks remain available separately.
- `VeyraBackground.txt` contains the selected local image re-encoded as a WebP data URL. Resetting the home page removes the saved copy.
- `VeyraDownloads.json` with up to 200 persisted records including filenames, paths, times and progress.
- WebView2 storage, including site data, cache, permissions, history, extensions and potentially crash reports.

Veyra JSON files are plaintext. Protect the Windows account and backups. Up to 25 closed tabs are remembered in memory. Settings can clear cookies, storage, cache, visits, searches and download history for an hour, day, week, four weeks or all time. Untimed legacy entries and site permissions require all time. Clearing records preserves files, active transfers, bookmarks and the closed-tab stack. Close the app before managing a profile manually. There is no private browsing mode.

## Profile import

Opening the Data section starts local profile discovery. The selected profile is inspected automatically to preview categories and counts. JSON files and read-only SQLite backups are processed locally. SQLite may use temporary disk storage during preview and import. Only selected categories are saved after confirmation. It does not import login databases, session cookies or saved credentials. URLs in bookmarks, visits and optional legacy Firefox tabs may contain sensitive parameters. Imported visits are stored in plaintext with Unix timestamps and participate in opt-in local suggestions. Clear browsing history to remove them. Previewing a profile does not open tabs. Applying selected tabs initiates normal web navigation.

The startup default-browser check queries Windows associations locally and can be disabled in Advanced settings. Only Windows changes the selected browser.

## GitHub Releases

Automatic checks are enabled by default. Disable them in General settings. Checks run when due at startup or 24 hours after the last success. Network failures are retried after 15 minutes, subject to GitHub rate limits. The toolbar indicator can be disabled separately. Manual checks can run sooner subject to GitHub rate limits. Requests to api.github.com include a versioned User-Agent and may include a cached ETag. GitHub receives the network address. No account token, browsing history or profile identifier is attached. Channel filtering happens locally. Check times, retry deadlines, channel, deferral and skipped version are saved locally. Release metadata is cached in memory.

Only a user request downloads the installer or versioned standalone EXE and available checksums from GitHub and its asset hosts. Windows signature and reputation checks may make separate requests. The temporary directory is retained after successful launch so Setup can reopen its files. Confirmation saves a filtered session even when normal session recovery is off. In that case recovery is for one launch.

## Requests and diagnostics

New Tab, Settings, Bookmarks, Extensions and Downloads are served from memory. Submitting a search sends the query to the chosen provider (Google by default, Bing, DuckDuckGo, Yandex, Brave or a custom HTTPS template). Suggestion matching runs locally. Navigation, downloads, websites and installed extensions can make requests. Extensions may be able to access sensitive content.

Veyra enables WebView2 custom crash reporting before creating the shared environment and implements no upload handler. Local dumps may contain private content. [Microsoft documents](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy) that overall diagnostic collection is outside the app's control. Optional diagnostics follow Windows Settings → Privacy (or Privacy & security) → Diagnostics & feedback. Required diagnostics can remain active. Veyra does not change Windows settings or use undocumented Chromium switches.

Microsoft Defender SmartScreen is retained. It collects and sends information to Microsoft for reputation checks. See the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement) and [SmartScreen details](https://learn.microsoft.com/microsoft-edge/privacy-whitepaper/). Engine security, diagnostics and runtime update traffic may occur separately from page requests.

## Network observations

The [local-tab test](PERFORMANCE.md) sampled process-owned TCP/UDP rows with netstat. Both runs showed an established WebView2 TCP connection to `127.0.0.1:7890`. No socket owned directly by the Rust host was observed. The destination beyond loopback, protocol contents and purpose were not established. Short connections, DNS, UDP destinations, system services, proxy forwarding and independent updaters can escape this check. These observations cannot establish absence of telemetry.
