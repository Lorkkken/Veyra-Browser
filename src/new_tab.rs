use crate::theme::{DARK, LIGHT, Palette, Scheme, VEYRA};

pub const URL: &str = "https://newtab.veyra.invalid/";
pub const ORIGIN_FILTER: &str = "https://newtab.veyra.invalid/*";

fn css(selector: &str, palette: &Palette) -> String {
    use std::fmt::Write;
    let mut css = format!("{selector} {{");
    for (name, value) in [
        ("background", palette.background),
        ("search-bg", palette.address),
        ("subtle", palette.outline),
        ("pressed", palette.pressed),
        ("primary-hover", palette.primary_hover),
        ("primary-pressed", palette.primary_pressed),
        ("selection", palette.primary_container),
        ("on-selection", palette.on_container),
        ("surface", palette.surface),
        ("container", palette.container),
        ("active", palette.active_tab),
        ("text", palette.text),
        ("primary", palette.primary),
        ("on-primary", palette.on_primary),
        ("secondary", palette.secondary),
        ("outline", palette.outline),
        ("hover", palette.hover),
        ("icon", palette.icon),
        ("error", palette.error),
        ("progress-track", palette.progress_track),
    ] {
        write!(css, "--{name}:#{value:06x};").expect("writing to a String is infallible");
    }
    css.push('}');
    css
}

pub fn themed_html(template: &str, scheme: Scheme) -> String {
    let light = css(":root,.preview.Light", &LIGHT);
    let dark_css = css(":root[data-theme=dark],.preview.Dark", &DARK);
    let veyra = css(":root[data-theme=veyra],.preview.Veyra", &VEYRA);
    template
        .replace("@controls-css@", include_str!("controls.css"))
        .replace("@controls-script@", include_str!("controls.js"))
        .replace("@theme@", scheme.name())
        .replace("@home-css@", include_str!("home.css"))
        .replace("@home-script@", include_str!("home.js"))
        .replace("@icons@", include_str!("../assets/icons/lucide.svg"))
        .replace("@theme-script@", include_str!("theme.js"))
        .replace(
            "@colors@",
            &format!(
                "{light}\n{dark_css}\n{veyra}\n{}\n{}",
                crate::theme::radius::css(),
                crate::animation::css()
            ),
        )
}

pub fn settings_html(scheme: Scheme) -> String {
    themed_html(include_str!("settings.html"), scheme)
        .replace("@import-script@", include_str!("import.js"))
        .replace("@customize-script@", include_str!("customize.js"))
        .replace("@settings-css@", include_str!("settings.css"))
}

pub fn html(scheme: Scheme) -> String {
    themed_html(include_str!("new_tab.html"), scheme)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_pages_resolve_their_tokens_and_svg_references() {
        for scheme in [Scheme::Light, Scheme::Dark, Scheme::Veyra] {
            for page in [
                html(scheme),
                settings_html(scheme),
                crate::downloads::html(scheme, true),
                crate::downloads::html(scheme, false),
            ] {
                assert!(page.contains(&format!("data-theme=\"{}\"", scheme.name())));
                for token in [
                    "@controls-css@",
                    "@controls-script@",
                    "@colors@",
                    "@theme@",
                    "@icons@",
                    "@theme-script@",
                    "@home-script@",
                    "@home-css@",
                    "@import-script@",
                    "@customize-script@",
                    "@settings-css@",
                    "@view@",
                ] {
                    assert!(!page.contains(token), "{token}");
                }
                for reference in page.split("<use href=\"#").skip(1) {
                    let id = reference.split('"').next().unwrap();
                    assert!(page.contains(&format!("<symbol id=\"{id}\"")), "{id}");
                }
                assert!(page.contains("prefers-reduced-motion"));
            }
        }
    }

    #[test]
    fn embedded_page_uses_only_local_assets_and_all_palettes() {
        let page = html(Scheme::Dark);
        assert!(page.contains("data-theme=\"dark\""));
        assert!(page.contains("--primary:#b9a5f5;"));
        assert!(page.contains("--primary:#6750a4;"));
        assert!(page.contains("--primary:#a5a3d9;"));
        assert!(page.contains("src=\"/veyra-128.png\""));
        assert!(page.contains("href=\"/veyra-32.png\""));
        for remote_asset in [
            " src=\"http",
            " src=\"//",
            "@import",
            "url(https:",
            "rel=\"stylesheet\"",
        ] {
            assert!(!page.contains(remote_asset));
        }
    }
}
