# Veyra Browser v.0.1.5-stable

Lightweight and privacy-focused web browser built with Rust and Material Design 3.

**Application** Veyra · **Channel** Stable · **Author and publisher** Lorkken  
**Platform** Windows 10/11 x64 (x86_64) · Copyright © 2026 Lorkken

## Install and run

1. Compare the SHA-256 of `Veyra-v.0.1.5-stable-Setup.exe` with `SHA256SUMS.txt` using `Get-FileHash .\Veyra-v.0.1.5-stable-Setup.exe -Algorithm SHA256`. Both release executables are unsigned.
2. Run **Veyra-v.0.1.5-stable-Setup.exe** as the current user. Select English or Russian and choose the installation directory. The default is `%LOCALAPPDATA%\Programs\Veyra Browser`.
3. Install the [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/#download-section) if missing, then rerun Setup. Setup only offers to open Microsoft's page with your consent.
4. Launch **Veyra Browser** from Start or the optional desktop shortcut. Settings → О браузере shows the application and runtime versions.

You can also run `Veyra-v.0.1.5-stable.exe` directly with the Runtime installed. Keep the third-party notices with it. Run `.\Veyra-v.0.1.5-stable.exe https://example.org/` to open an initial URL.

Close Veyra before upgrading. Run the new installer over the same installation. Uninstall through Windows Settings → Apps. The installer leaves the browser profile and default-browser choice alone. New profiles use `%LOCALAPPDATA%\Veyra Browser\WebView2`. When this folder is absent, existing `Veyra Browser Alpha\WebView2` profiles are reused in place. Avoid simultaneous instances sharing one profile.

## Browser features and limits

Native Win32 tabs and navigation, light, dark, Veyra and system themes, optional session recovery, a customizable new tab page and local search suggestions, bookmark folders, downloads, site permissions and supported unpacked extensions. Private windows and the task manager remain unavailable. Ctrl+H lists imported visits only. Bookmark folder nesting is unavailable.

Opening Settings → Данные automatically discovers local profiles and previews available categories. Select a profile, check categories and click Импортировать. Use Дополнительные параметры to choose a nonstandard folder. If the source database is locked, close that browser and refresh the list. Supported sources include Chrome, Edge, Brave, compatible Opera and Opera GX layouts and Firefox. Folder paths are displayed as flat groups. The preview covers up to 20,000 bookmarks and the latest 50,000 visits. Search provider detection uses known Chromium templates only. Toolbar visibility requires an explicit preference. Tab import supports up to 20 HTTP(S) addresses from legacy Firefox sessionstore.js JSON. Opening them contacts those sites.

Downloads always ask for a destination and support filename and status filters. The installer registers HTTP, HTTPS, HTM and HTML for the current user. Choose Veyra in Windows Default apps from Advanced settings.

General settings include GitHub Releases checks. New profiles use Stable. Existing channel preferences are retained. Beta also includes stable releases. Stable excludes previews. A versioned standalone EXE can be saved without launching it. Automatic checks run daily with retry after failures. The toolbar indicator and automatic checks have separate switches. You can check manually, defer for a day or skip a version. Downloads require a click and installation requires separate confirmation. Save work before closing. A one-time session restore uses the usual URL privacy filters and cannot restore unsaved forms or running transfers.

Advanced settings control the startup check for HTTP and HTTPS defaults. The prompt opens Windows Default apps. Choosing “Не сейчас” dismisses it for this run, and “Больше не показывать” disables the check.

Enable session restoration under Settings → Основные. Главная previews changes immediately and saves automatically after 250 ms of inactivity. Enter or leaving the numeric field commits clock size or dimming. Under Поиск, choose a provider or enter an HTTPS template containing one `%s` after the host. Local suggestions are opt-in. Use the arrow keys to select, Enter to open, Escape to dismiss and Shift+Delete to remove a recent suggestion. Clear imported visits from the privacy page.

## Controls

| Task | Shortcut or control |
| --- | --- |
| New, close, reopen | Ctrl+T, Ctrl+W, Ctrl+Shift+T |
| Switch | Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 through Ctrl+9 |
| Move or manage a tab | Drag or right-click it |
| Address and search | Ctrl+L, F6 or Alt+D |
| Back, forward, home | Alt+Left, Alt+Right, Alt+Home |
| Reload | F5 or Ctrl+R |
| Downloads | Toolbar arrow or Ctrl+J |
| Save a bookmark, then edit or remove it | Star or Ctrl+D, repeat to open the menu |
| Show or hide the bookmarks bar | Ctrl+Shift+B |
| Organize bookmarks | Main menu → Library, or right-click the bar |
| Open a bookmark in a new tab | Middle-click it |
| Theme, search, folder, permissions and clearing | Main menu → Settings |

Downloads use your chosen local folder or Windows Downloads. Name conflicts receive numbered suffixes. Enable the prompt in Downloads settings to choose a new local filename each time. Resume depends on the server and runtime. Reopening a closed tab restores its URL and position only. Install only trusted unpacked extensions. WebView2 implements a subset of extension APIs.

## Privacy and release notes

Veyra includes Microsoft Defender SmartScreen through WebView2. SmartScreen collects and sends information to Microsoft as described in the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement) and [Edge privacy documentation](https://learn.microsoft.com/microsoft-edge/privacy-whitepaper/). Read [Privacy](PRIVACY.md) before use.

See [Build](BUILD.md), [measurements](PERFORMANCE.md), [security review](SECURITY.md), [changes](CHANGELOG.md) and [third-party notices](THIRD_PARTY_NOTICES.txt). No project redistribution license has been specified by the owner.
