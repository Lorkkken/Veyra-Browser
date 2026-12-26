# Windows x64 measurements — historical 0.1.0-alpha builds

These figures predate the Beta UI, static MSVC runtime and full LTO. They do not measure 0.1.0-beta.

Windows 10 build 19045, 8 logical processors visible, WebView2 159.0.4402.55, Rust 1.101.0 MSVC. One Release run per build with a fresh profile and no external page navigation. Baseline is Stage 7. The final build includes both code and Cargo changes. Differences cannot be attributed to individual changes.

## Local new tabs

Run `pwsh -NoProfile -File tools/profile.ps1` from the source root. The script starts its own window, posts the native new/close actions five times per direction and repeats the cycle. Allow the window to run unattended. It samples the app plus recursive msedgewebview2.exe children through CIM. The generated probe profiles are left under target/release for inspection.

| Stage | Processes | Working set MiB | Private bytes MiB | CPU % of one logical core | Host handles | GDI / USER |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline 1 | 7 | 333.9 | 235.5 | 0.00 | 485 | 11 / 19 |
| Baseline 6 | 12 | 623.6 | 372.1 | 2.66 | 551 | 11 / 34 |
| Baseline back to 1 | 7 | 350.3 | 255.4 | 0.87 | 486 | 11 / 19 |
| Baseline 6 again | 12 | 637.8 | 372.3 | 0.00 | 549 | 11 / 34 |
| Baseline back to 1 | 7 | 362.6 | 256.9 | 0.30 | 484 | 11 / 19 |
| Final 1 | 7 | 331.9 | 230.5 | 1.18 | 491 | 11 / 19 |
| Final 6 | 12 | 365.1 | 384.9 | 1.19 | 557 | 11 / 34 |
| Final back to 1 | 7 | 305.6 | 248.3 | 1.79 | 492 | 11 / 19 |
| Final 6 again | 12 | 391.0 | 378.4 | 0.00 | 555 | 11 / 34 |
| Final back to 1 | 7 | 324.2 | 254.4 | 0.59 | 490 | 11 / 19 |

Memory is a snapshot at the end of each idle sample. Summed working sets double-count shared pages. Private bytes measure committed memory, including nonresident pages. CPU uses the process-time delta over at least five seconds for processes present at both endpoints. Zero can reflect sampling granularity. Handle and GUI counts are for Veyra alone.

The six-tab working sets fell by about 39–41%. Six-tab private bytes increased by 6.1–12.8 MiB. No consistent CPU improvement was observed. WebView2's [memory target](https://learn.microsoft.com/microsoft-edge/webview2/reference/winrt/microsoft_web_webview2_core/corewebview2#memoryusagetargetlevel) is a hint. Returning to a tab can require paging memory back in.

Both runs returned to seven processes, eleven GDI and nineteen USER objects after each close cycle. No sampled process remained two seconds after shutdown. Final private bytes after the second cycle exceeded the initial value by 23.9 MiB. Caches and allocations were not separated. This short run cannot exclude leaks or predict heavy sites, video and large transfers.

## Startup and size

Five additional starts per binary, alternating order by pair, fresh profile each time. Stopwatch started before Start-Process and stopped on the first nonzero MainWindowHandle polled every 10 ms. Baseline samples were 91, 30, 32, 31, 33 ms. Final samples were 30, 44, 29, 30, 30 ms. Medians were 32 and 30 ms. The difference is below the polling interval. This measures a native window only. No claim is made about time to interactive or cold disk startup.

Executable size fell from 887,808 to 832,000 bytes (6.3%). Normal release optimization was retained with ThinLTO, one codegen unit and stripped symbols. Build time can increase. No GPU or frame-time benchmark was run.
