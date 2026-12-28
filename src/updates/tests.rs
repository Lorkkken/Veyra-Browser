use super::*;
use api::{Cache, Reply, scan};
use serde_json::{Value, json};
fn release(tag: &str, pre: bool) -> Value {
    json!({"tag_name":tag,"prerelease":pre,"draft":false,"body":"<script>notes</script>",
        "assets":[{"name":SETUP,"size":3,"browser_download_url":format!("{BASE}/{tag}/{SETUP}"),"digest":format!("sha256:{}","0".repeat(64))}]})
}
fn page(values: Value) -> Reply {
    Reply {
        status: 200,
        headers: Default::default(),
        body: values.to_string().into_bytes(),
    }
}
fn mock(data: Value, channel: Channel) -> Catalog {
    scan(&mut Cache::default(), channel, |_, _| {
        Ok(page(data.clone()))
    })
    .unwrap()
}
fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}
#[test]
fn semver_order_and_channels() {
    let ordered = [
        "0.1.0-beta",
        "0.1.0-beta.2",
        "0.1.0-rc.1",
        "0.1.0",
        "0.2.0-beta",
    ];
    for pair in ordered.windows(2) {
        assert!(v(pair[0]) < v(pair[1]));
    }
    let data = json!([
        release("v0.2.0-beta.1", true),
        release("0.1.0", false),
        release("0.1.1", true)
    ]);
    let current = v("0.1.0-beta");
    let stable = mock(data.clone(), Channel::Stable);
    assert_eq!(stable.best(&current, None).unwrap().version, v("0.1.0"));
    let beta = mock(data, Channel::Beta);
    assert_eq!(
        beta.best(&current, None).unwrap().version,
        v("0.2.0-beta.1")
    );
    assert_eq!(
        beta.best(&current, Some("0.2.0-beta.1")).unwrap().version,
        v("0.1.1")
    );
    assert!(beta.best(&v("1.0.0"), None).is_none());
    assert!(
        mock(json!([release("1.0.0+build", false)]), Channel::Stable)
            .best(&v("1.0.0"), None)
            .is_none()
    );
}
#[test]
fn empty_draft_legacy_missing_and_foreign_assets() {
    let mut draft = release("1.0.0", false);
    draft["draft"] = json!(true);
    let mut missing = release("2.0.0", false);
    missing["assets"] = json!([]);
    let mut external = release("3.0.0", false);
    external["assets"][0]["browser_download_url"] = json!("https://example.org/Veyra_Setup.exe");
    let mut legacy = release("beta", true);
    legacy["name"] = json!("9.0.0");
    let c = mock(json!([draft, missing, external, legacy]), Channel::Beta);
    assert!(c.offers.is_empty());
    assert!(c.diagnostics[0].contains("beta"));
    assert!(mock(json!([]), Channel::Beta).offers.is_empty());
}
#[test]
fn conditional_pages() {
    let mut cache = Cache::default();
    let c = scan(&mut cache, Channel::Beta, |i, _| {
        let mut r = page(json!([release(
            if i == 1 { "beta" } else { "v1.0.0" },
            false
        )]));
        if i == 1 {
            r.headers
                .insert("link", "<next>; rel=\"next\"".parse().unwrap());
        }
        r.headers
            .insert("etag", format!("page{i}").parse().unwrap());
        Ok(r)
    })
    .unwrap();
    assert_eq!(c.offers.len(), 1);
    let cached = scan(&mut cache, Channel::Stable, |i, tag| {
        assert_eq!(tag.unwrap(), format!("page{i}"));
        Ok(Reply {
            status: 304,
            ..page(json!(null))
        })
    })
    .unwrap();
    assert_eq!(cached.offers[0].version, v("1.0.0"));
}
#[test]
fn offline_and_rate_limits() {
    let mut cache = Cache::default();
    assert!(scan(&mut cache, Channel::Beta, |_, _| Err("offline".into())).is_err());
    for code in [403, 429] {
        let at = now();
        let err = scan(&mut cache, Channel::Beta, |_, _| {
            let mut r = page(json!(null));
            r.status = code;
            r.headers.insert("retry-after", "300".parse().unwrap());
            Ok(r)
        })
        .unwrap_err();
        assert!(err.retry >= at + 300);
    }
    let p = Preferences {
        successful: 1000,
        ..Default::default()
    };
    assert!(!p.due(87399));
    assert!(p.due(87400));
}
#[test]
fn digest_agreement_and_exact_size() {
    let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let digest = format!("sha256:{hash}");
    let file = format!("{hash}  {SETUP}");
    assert_eq!(package::expected(Some(&digest), Some(&file)).unwrap(), hash);
    assert_eq!(package::expected(None, Some(&file)).unwrap(), hash);
    assert!(package::expected(None, None).is_err());
    assert!(
        package::expected(Some(&digest), Some(&format!("{}  {SETUP}", "0".repeat(64)))).is_err()
    );
    assert!(package::verify(&b"abc"[..], 3, hash).is_ok());
    assert!(package::verify(&b"abd"[..], 3, hash).is_err());
    assert!(package::verify(&b"abc"[..], 4, hash).is_err());
    assert!(package::verify(&b"abc!"[..], 3, hash).is_err());
}
#[test]
fn running_binary_matches_manifest() {
    assert_eq!(installed().unwrap(), v(VERSION));
}

#[test]
fn rejects_bad_digest_and_respects_defer_time() {
    let mut bad = release("v1.0.0", false);
    bad["assets"][0]["digest"] = json!("sha256:abc");
    assert!(mock(json!([bad]), Channel::Beta).offers.is_empty());
    let p = Preferences {
        later: 100000,
        ..Default::default()
    };
    assert!(!p.due(99999));
    assert!(p.due(100000));
}

#[test]
fn veyra_tags_and_precedence() {
    for tag in ["v.0.1.5-stable", "v0.1.5", "v.0.1.5", "0.1.5"] {
        assert_eq!(normalize(tag).unwrap(), v("0.1.5"));
    }
    for tag in ["v.0.1.5-beta", "v0.1.5-beta", "0.1.5-beta"] {
        assert_eq!(normalize(tag).unwrap(), v("0.1.5-beta"));
    }
    assert!(normalize("beta").is_err());
    let data = json!([
        release("v.0.1.2-beta", true),
        release("v.0.1.1-beta", true),
        release("beta", true)
    ]);
    let c = mock(data.clone(), Channel::Beta);
    assert_eq!(
        c.best(&v("0.1.0-beta"), None).unwrap().version,
        v("0.1.2-beta")
    );
    assert!(mock(data, Channel::Stable).latest().is_none());
    let both = json!([
        release("v.0.1.5-stable", false),
        release("v.0.1.10-beta", false),
        release("v.0.1.9-stable", true)
    ]);
    let stable = mock(both.clone(), Channel::Stable);
    assert_eq!(stable.latest(), Some(&v("0.1.5")));
    assert!(stable.best(&v("0.1.5"), None).is_none());
    assert_eq!(mock(both, Channel::Beta).latest(), Some(&v("0.1.10-beta")));
}

#[test]
fn malformed_catalog_is_a_failure() {
    let err = scan(&mut Cache::default(), Channel::Stable, |_, _| {
        Ok(page(json!({"error":"bad response"})))
    })
    .unwrap_err();
    assert!(err.message.contains("обработать"));
}

#[test]
fn versioned_exe_only_matches_its_exact_tag() {
    let tag = "v.0.1.2-beta";
    let mut item = release(tag, true);
    let name = format!("Veyra-{tag}.exe");
    item["assets"][0]["name"] = json!(name);
    item["assets"][0]["browser_download_url"] = json!(format!("{BASE}/{tag}/{name}"));
    let c = mock(json!([item.clone()]), Channel::Beta);
    assert_eq!(c.best(&v("0.1.0-beta"), None).unwrap().binary.name, name);
    item["tag_name"] = json!("v.0.1.9-beta");
    assert!(mock(json!([item]), Channel::Beta).offers.is_empty());
}

#[test]
#[ignore = "reads official GitHub release metadata"]
fn live_channels() {
    let mut cache = Cache::default();
    for channel in [Channel::Stable, Channel::Beta] {
        let c = api::check(&mut cache, channel).unwrap();
        eprintln!(
            "{channel:?}: {} packages, latest {:?}",
            c.offers.len(),
            c.latest().map(ToString::to_string)
        );
        if channel == Channel::Stable {
            assert!(c.offers.iter().all(|o| o.version.pre.is_empty()));
        }
        if let Some(o) = c.best(&v(VERSION), None) {
            assert!(o.version.cmp_precedence(&v(VERSION)).is_gt());
        }
    }
}

#[test]
fn daily_schedule_and_persistent_notice() {
    let mut prefs: Preferences =
        serde_json::from_str(r#"{"automatic":false,"channel":"Stable","last":150}"#).unwrap();
    assert!(prefs.notify && !prefs.due(999999));
    prefs.automatic = true;
    assert!(prefs.due(151));
    prefs.success(Some("0.1.6".into()), 200);
    prefs.last = 400;
    assert!(!prefs.due(86599) && prefs.due(86600));
    prefs.retry_network = 87500;
    let mut loaded: Preferences =
        serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    assert!(!loaded.due(86601) && loaded.due(87500));
    assert!(loaded.badge(&v("0.1.5")) && !loaded.badge(&v("0.1.6")));
    loaded.notify = false;
    assert!(!loaded.badge(&v("0.1.5")) && loaded.due(87500));
    loaded.notify = true;
    loaded.automatic = false;
    assert!(loaded.badge(&v("0.1.5")) && !loaded.due(87500));
}
#[test]
fn versioned_installer_precedes_portable() {
    let tag = "v.0.1.5-stable";
    let mut r = release(tag, false);
    r["assets"]=json!([format!("Veyra-{tag}.exe"),format!("Veyra-{tag}-Setup.exe")].map(|name|json!({"name":name,"size":123,"browser_download_url":format!("{BASE}/{tag}/{name}"),"digest":format!("sha256:{}","0".repeat(64))})));
    let c = mock(json!([r]), Channel::Stable);
    assert!(c.best(&v("0.1.5-beta"), None).unwrap().installer());
}

#[test]
fn legacy_notice_survives_an_empty_catalog() {
    let mut p: Preferences =
        serde_json::from_str(r#"{"latest":"0.1.6","channel":"Stable"}"#).unwrap();
    p.success(None, 999);
    assert!(p.badge(&v("0.1.5")));
    assert!(!p.badge(&v("0.1.6")));
}
