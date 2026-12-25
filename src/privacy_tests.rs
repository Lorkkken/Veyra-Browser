//! Regression checks for connections removed from the original application.
use std::{fs, path::Path};

fn inspect_sources(dir: &Path) -> std::io::Result<()> {
    let forbidden = [
        ["mylife", "itsbest"].concat(),
        ["axiom-browser", ".workers.dev"].concat(),
        ["sslip", ".io"].concat(),
    ];
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            inspect_sources(&path)?;
        } else if path != Path::new("src/privacy_tests.rs")
            && matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("rs" | "js" | "html" | "css" | "c")
            )
        {
            let text = fs::read_to_string(&path)?.to_lowercase();
            for name in &forbidden {
                assert!(!text.contains(name), "{} contains {name}", path.display());
            }
        }
    }
    Ok(())
}

#[test]
fn original_infrastructure_is_absent() -> std::io::Result<()> {
    inspect_sources(Path::new("src"))?;
    inspect_sources(Path::new("ui"))
}

#[test]
fn remote_reporting_and_update_checks_are_not_automatic() {
    for source in [
        include_str!("agent.rs"),
        include_str!("reports/mod.rs"),
        include_str!("reports/answers.rs"),
        include_str!("update.rs"),
    ] {
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(!production.contains("https://"));
        assert!(!production.contains("--data-binary"));
        assert!(!production.contains("--data-raw"));
    }
}

#[test]
fn network_features_require_opt_in() {
    let settings = crate::settings::Settings::default();
    assert!(!settings.check_updates);
    assert!(!settings.crash_reports);
    assert!(!settings.usage_stats);
    assert!(!settings.adblock_updates);
    assert!(!settings.search_suggest);
    assert!(!settings.double_search);
    assert!(!settings.helper_ai);
    assert!(!settings.proxy_on);
}

#[test]
fn interface_resources_are_local() {
    let html = include_str!("../ui/index.html").to_lowercase();
    assert!(!html.contains("src=\"https://"));
    assert!(!html.contains("href=\"https://"));
    assert!(!html.contains("src=\"http://"));
}
