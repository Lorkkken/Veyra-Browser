use super::*;
#[test]
fn chromium_wal_and_repeat() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Default");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("Bookmarks"),r#"{"roots":{"bar":{"name":"A","children":[{"name":"B","children":[{"name":"Example","url":"https://example.org/"}]}]}}}"#).unwrap();
    let db = Connection::open(path.join("History")).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE urls(id,url);CREATE TABLE visits(url,visit_time);INSERT INTO urls VALUES(1,'https://example.org/');INSERT INTO visits VALUES(1,13344473600000000);").unwrap();
    assert_eq!(discover(root.path(), false).len(), 1);
    let data =
        BrowserImportManager::read(&path, false, opts(), &Cancel::default(), |_| {}).unwrap();
    let mut p = Preferences::default();
    assert_eq!(data.merge(&mut p), 2);
    assert_eq!(data.merge(&mut p), 0);
    assert_eq!(p.groups, ["A / B"]);
    assert_eq!(p.visits[0].1, 1700000000);
    let stop = Cancel::default();
    stop.store(true, Ordering::Relaxed);
    assert!(BrowserImportManager::read(&path, false, opts(), &stop, |_| {}).is_err());
}
fn opts() -> Options {
    Options {
        marks: true,
        visits: true,
        search: false,
        bar: false,
        tabs: false,
    }
}
#[test]
fn firefox_places() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("test");
    fs::create_dir(&path).unwrap();
    fs::write(
        root.path().join("profiles.ini"),
        "[Profile0]\nName=Test\nPath=test",
    )
    .unwrap();
    let db = Connection::open(path.join("places.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE moz_places(id,url);CREATE TABLE moz_historyvisits(place_id,visit_date);CREATE TABLE moz_bookmarks(id,parent,type,fk,title,position);INSERT INTO moz_places VALUES(1,'https://example.org/');INSERT INTO moz_historyvisits VALUES(1,1700000000000000);INSERT INTO moz_bookmarks VALUES(1,0,2,NULL,'',0),(2,1,2,NULL,'Tools',0),(3,2,1,1,'Example',0);").unwrap();
    assert_eq!(discover(root.path(), true).len(), 1);
    let data = BrowserImportManager::read(&path, true, opts(), &Cancel::default(), |_| {}).unwrap();
    assert_eq!(data.marks[0].group, "Tools");
    assert_eq!(data.visits[0].1, 1700000000);
}

#[test]
fn discovery_preview_restart_and_suggestions() {
    let _apt = crate::app::Apartment::init().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let path = root.join("Profile 2");
    fs::create_dir(&path).unwrap();
    fs::write(
        root.join("Local State"),
        r#"{"profile":{"info_cache":{"Profile 2":{"name":"Учёба"}}}}"#,
    )
    .unwrap();
    fs::write(path.join("Bookmarks"),r#"{"roots":{"bookmark_bar":{"name":"Ссылки","children":[{"name":"Пример","type":"url","url":"https://example.org/"}]}}}"#).unwrap();
    fs::write(path.join("Preferences"),r#"{"bookmark_bar":{"show_on_all_tabs":true},"default_search_provider_data":{"template_url_data":{"url":"https://www.bing.com/search?q={searchTerms}"}}}"#).unwrap();
    let db = Connection::open(path.join("History")).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE urls(id,url);CREATE TABLE visits(url,visit_time);INSERT INTO urls VALUES(1,'https://example.org/visited');INSERT INTO visits VALUES(1,13344473600000000);").unwrap();
    drop(db);
    let list = discover(root, false);
    assert_eq!(list[0].0, "Учёба (Profile 2)");
    let profile = Profile {
        browser: "Chrome".into(),
        path: path.clone(),
        name: list[0].0.clone(),
    };
    let info = profile.preview(&Cancel::default()).unwrap();
    assert_eq!(info["available"].as_array().unwrap().len(), 4, "{info}");
    let file = root.join("dest.json");
    crate::settings::load(file.clone()).unwrap();
    for expected in [2, 0] {
        let data = BrowserImportManager::read(
            &path,
            false,
            Options {
                search: true,
                bar: true,
                ..opts()
            },
            &Cancel::default(),
            |_| {},
        )
        .unwrap();
        crate::settings::transaction(|p| {
            p.suggestions = true;
            assert_eq!(data.merge(p), expected);
            Ok(())
        })
        .unwrap();
        crate::settings::load(file.clone()).unwrap();
        assert!(crate::settings::read(|p| matches!(p.search, Search::Bing)
            && !p.hide_bar
            && p.bookmarks.len() == 1
            && p.visits.len() == 1));
        assert_eq!(
            crate::suggestions::suggest("visited"),
            ["https://example.org/visited"]
        );
    }
    assert!(!path.join("History-wal").exists() && !path.join("History-shm").exists());
}
#[test]
fn install_ini_and_unicode_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("Переносной профиль");
    fs::create_dir(&path).unwrap();
    fs::write(
        root.join("installs.ini"),
        "[123ABC]\r\nDefault=Переносной профиль\r\n",
    )
    .unwrap();
    fs::write(
        path.join("prefs.js"),
        "user_pref(\"browser.toolbars.bookmarks.visibility\", \"always\");",
    )
    .unwrap();
    assert_eq!(discover(root, true)[0].1, path);
    let db = Connection::open(path.join("places.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE t(x);BEGIN EXCLUSIVE; INSERT INTO t VALUES(1)")
        .unwrap();
    assert_eq!(
        snapshot(&path.join("places.sqlite"), &Cancel::default()).unwrap_err(),
        LOCKED
    );
    db.execute_batch("ROLLBACK").unwrap();
    drop(db);
    assert!(snapshot(&path.join("places.sqlite"), &Cancel::default()).is_ok());
}
#[test]
fn preview_partial_and_failed_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("Bookmarks"), "not-json").unwrap();
    fs::write(
        path.join("Preferences"),
        r#"{"bookmark_bar":{"show_on_all_tabs":false}}"#,
    )
    .unwrap();
    let p = Profile {
        browser: "Opera GX".into(),
        name: "Default".into(),
        path: path.to_owned(),
    };
    let preview = p.preview(&Cancel::default()).unwrap();
    assert_eq!(preview["available"], serde_json::json!(["bar"]));
    assert!(
        preview["categories"]["marks"]
            .as_str()
            .unwrap()
            .contains("JSON")
    );
    crate::settings::load(path.join("missing/dest.json")).unwrap();
    assert!(
        crate::settings::transaction(|p| {
            p.hide_bar = true;
            Ok(())
        })
        .is_err()
    );
    assert!(!crate::settings::read(|p| p.hide_bar));
}

#[test]
fn discovery_uses_custom_names_and_nonstandard_chromium_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for name in ["Profile 1", "Default", "Работа"] {
        let dir = root.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("Preferences"),
            r#"{"profile":{"name":"Свой профиль"}}"#,
        )
        .unwrap();
    }
    let list = discover(root, false);
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].0, "Свой профиль (Default)");
    fs::write(
        root.join("profiles.ini"),
        "[InstallABC]\nDefault=Работа\n[Profile0]\nName=Основной\nPath=Работа",
    )
    .unwrap();
    fs::write(root.join("Работа/prefs.js"), "").unwrap();
    assert_eq!(discover(root, true)[0].0, "Основной");
}
