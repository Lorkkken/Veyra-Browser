//! Opt-in end-to-end test. Only the child process sees the disposable profiles.
#[path = "settings_fixture.rs"]
mod fixture;
use super::*;
use crate::{settings, window};
use std::fs;
use webview2_com::{ExecuteScriptCompletedHandler, WebMessageReceivedEventHandler};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {static TEST:Cell<bool>=const{Cell::new(false)};}
pub(super) fn attach(engine: &Engine) -> Result<()> {
    if !TEST.get() {
        return Ok(());
    }

    let controller = engine.controller.cast::<ICoreWebView2Controller3>()?;
    unsafe {
        let mut token = 0;
        controller.SetShouldDetectMonitorScaleChanges(false)?;
        controller.SetRasterizationScale(1.)?;
        engine.view.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let mut value = PWSTR::null();
                if let Some(args) = args
                    && args.TryGetWebMessageAsString(&mut value).is_ok()
                {
                    let text = take_pwstr(value);
                    let mut parent = HWND::default();
                    controller.ParentWindow(&mut parent)?;
                    let hwnd = GetAncestor(parent, GA_ROOT);
                    match text.as_str() {
                        "test:notice-off" | "test:notice-on" | "test:prompt-off" | "test:never" => {
                            window::test_notice(hwnd, &text)?
                        }
                        "test:parallel" | "test:close-tab" => {
                            window::test_transfer(hwnd, text == "test:parallel")?
                        }
                        "test:empty" | "test:folder" => {
                            window::test_folder(hwnd, text == "test:empty")?
                        }
                        "test:panel100" | "test:panel125" | "test:panel150" | "test:panel175"
                        | "test:panel200" => {
                            let scale = text[10..].parse::<f64>().unwrap() / 100.;
                            controller.SetRasterizationScale(scale)?;
                            controller.SetBounds(RECT {
                                left: 0,
                                top: 0,
                                right: (380. * scale) as i32,
                                bottom: (440. * scale) as i32,
                            })?;
                        }
                        "test:ok" => {
                            TEST.set(false);
                            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                        }
                        "test:125" | "test:150" | "test:175" | "test:200" => {
                            controller
                                .SetRasterizationScale(text[5..].parse::<f64>().unwrap() / 100.)?;
                            SetWindowPos(hwnd, None, 0, 0, 1040, 740, SWP_NOMOVE | SWP_NOZORDER)?;
                        }
                        "test:reset" => {
                            controller.SetRasterizationScale(1.)?;
                            SetWindowPos(hwnd, None, 0, 0, 1200, 820, SWP_NOMOVE | SWP_NOZORDER)?;
                        }
                        s if s.starts_with("test:") => {
                            eprintln!("{s}");
                            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                        }
                        _ => {}
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        engine.view.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |view, _| {
                if let Some(view) = view {
                    let url = start_page::source_url(&view)?;
                    if settings::internal(&url) || crate::downloads::is_page(&url) {
                        view.ExecuteScript(
                            &HSTRING::from(
                                include_str!("settings_test.js")
                                    .replace("@fixture@", &std::env::var("VEYRA_FIXTURE").unwrap())
                                    .replace(
                                        "@restart@",
                                        &std::env::var("VEYRA_TEST_RESTART").unwrap(),
                                    ),
                            ),
                            &ExecuteScriptCompletedHandler::create(Box::new(|r, _| r)),
                        )?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}
#[test]
#[ignore = "opens the Windows integration test window"]
fn settings_flow() {
    if let Some(tmp) = std::env::var_os("VEYRA_UI_TEST_DIR") {
        let tmp = PathBuf::from(tmp);
        assert_eq!(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()),
            tmp
        );
        assert_eq!(PathBuf::from(std::env::var_os("APPDATA").unwrap()), tmp);
        assert!(tmp.join("veyra-test-only").is_file());
        use windows::Win32::UI::HiDpi::*;
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).unwrap()
        };
        let _apt = crate::app::Apartment::init().unwrap();

        TEST.set(true);
        let restart = std::env::var("VEYRA_TEST_RESTART").unwrap() == "1";
        window::run(
            if restart {
                crate::navigation::HOME
            } else {
                settings::GENERAL
            }
            .into(),
        )
        .unwrap();
        assert!(!TEST.get(), "UI scenario failed");
        assert_eq!(
            crate::suggestions::suggest("firefox"),
            ["https://example.org/firefox"]
        );
        return;
    }
    let origin = fixture::start();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let save = root.join("save");
    fs::create_dir(&save).unwrap();
    fs::write(save.join("sample.txt"), "original").unwrap();
    fs::write(root.join("veyra-test-only"), "").unwrap();
    let prefs = root.join("Veyra Browser/WebView2/VeyraPreferences.json");
    fs::create_dir_all(prefs.parent().unwrap()).unwrap();
    fs::write(
        &prefs,
        serde_json::json!({"updates":{"automatic":false,"latest":"0.1.6"},"suggestions":true,"folder":save})
            .to_string(),
    )
    .unwrap();
    let chrome = root.join("Google/Chrome/User Data/Default");
    fs::create_dir_all(&chrome).unwrap();
    fs::write(chrome.join("Bookmarks"),r#"{"roots":{"bookmark_bar":{"name":"Бар","children":[{"name":"Chrome test","url":"https://example.org/chrome"}]}}}"#).unwrap();
    fs::write(chrome.join("Preferences"),r#"{"default_search_provider":{"search_url":"https://www.bing.com/search?q={searchTerms}"}}"#).unwrap();
    let db = rusqlite::Connection::open(chrome.join("History")).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE urls(id,url);CREATE TABLE visits(url,visit_time);INSERT INTO urls VALUES(1,'https://example.org/chrome');INSERT INTO visits VALUES(1,13344473600000000);").unwrap();
    let ff = root.join("Mozilla/Firefox/Profiles/Тест");
    fs::create_dir_all(&ff).unwrap();
    fs::write(
        root.join("Mozilla/Firefox/profiles.ini"),
        "[Profile0]\nName=Проверка\nPath=Profiles/Тест\n",
    )
    .unwrap();
    let places = rusqlite::Connection::open(ff.join("places.sqlite")).unwrap();
    places.execute_batch("CREATE TABLE moz_places(id,url);CREATE TABLE moz_historyvisits(place_id,visit_date);CREATE TABLE moz_bookmarks(id,parent,type,fk,title,position);INSERT INTO moz_places VALUES(1,'https://example.org/firefox');INSERT INTO moz_historyvisits VALUES(1,1700000000000000);INSERT INTO moz_bookmarks VALUES(1,0,2,NULL,'',0),(2,1,2,NULL,'Tools',0),(3,2,1,1,'Firefox test',0);").unwrap();
    for restart in ["0", "1"] {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "engine::settings_test::settings_flow",
                "--nocapture",
            ])
            .env("VEYRA_FIXTURE", &origin)
            .env("VEYRA_TEST_RESTART", restart)
            .env("LOCALAPPDATA", root)
            .env("APPDATA", root)
            .env("VEYRA_UI_TEST_DIR", root)
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                if restart == "0" {
                    let mut data: serde_json::Value =
                        serde_json::from_slice(&fs::read(&prefs).unwrap()).unwrap();
                    let redirect = data["bookmarks"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|b| b["title"] == "Redirect")
                        .unwrap();
                    assert_eq!(
                        redirect["icon"].as_array().map(Vec::len),
                        Some(super::ICON_BYTES),
                        "cached redirect icon"
                    );
                    assert_eq!(
                        fs::read_to_string(save.join("sample.txt")).unwrap(),
                        "original"
                    );
                    assert_eq!(
                        fs::read_to_string(save.join("sample (2).txt")).unwrap(),
                        "test"
                    );
                    assert_eq!(fs::read_dir(&save).unwrap().count(), 2);
                    // Exercise the real session restore path on the second launch.
                    data["session"] = serde_json::json!({"urls":[crate::navigation::HOME,settings::BOOKMARKS],"active":1});
                    fs::write(&prefs, data.to_string()).unwrap();
                }
                break;
            }
            if start.elapsed().as_secs() > 45 {
                let _ = child.kill();
                panic!("UI timeout")
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let json: serde_json::Value = serde_json::from_slice(&fs::read(prefs).unwrap()).unwrap();
    assert_eq!(json["visits"].as_array().unwrap().len(), 2);
    assert_eq!(json["bookmarks"].as_array().unwrap().len(), 2);
    assert_eq!(json["hide_default_prompt"], true);
    assert_eq!(json["updates"]["notify"], true);
    assert_eq!(json["updates"]["automatic"], false);
    assert_eq!(json["search"], "Bing");
    assert_eq!(json["home"]["size"], 67);
    assert_eq!(json["home"]["dim"], 80);
    assert_eq!(json["home"]["image"], true);
}
