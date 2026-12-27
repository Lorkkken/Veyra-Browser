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
        last: 1000,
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
