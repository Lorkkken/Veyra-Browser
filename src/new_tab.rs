use crate::theme::{DARK, LIGHT, Palette};

pub const URL: &str = "https://newtab.veyra.invalid/";
pub const ORIGIN_FILTER: &str = "https://newtab.veyra.invalid/*";

pub fn scheme(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

fn css(selector: &str, palette: &Palette) -> String {
    use std::fmt::Write;
    let mut css = format!("{selector} {{");
    for (name, value) in [
        ("background", palette.content),
        ("search-bg", palette.address),
        ("logo", palette.logo),
        ("logo-text", palette.logo_text),
        ("subtle", palette.subtle),
        ("pressed", palette.pressed),
        ("primary-hover", palette.primary_hover),
        ("primary-pressed", palette.primary_pressed),
        ("selection", palette.primary_container),
        ("on-selection", palette.on_container),
        ("surface", palette.surface),
        ("container", palette.container),
        ("text", palette.text),
        ("primary", palette.primary),
        ("on-primary", palette.on_primary),
        ("secondary", palette.secondary),
        ("outline", palette.outline),
        ("hover", palette.hover),
    ] {
        write!(css, "--{name}:#{value:06x};").expect("writing to a String is infallible");
    }
    css.push('}');
    css
}

pub fn themed_html(template: &str, dark: bool) -> String {
    let light = css(":root", &LIGHT);
    let dark_css = css(":root[data-theme=\"dark\"]", &DARK);
    template.replace("@theme@", scheme(dark)).replace(
        "@colors@",
        &format!(
            "{light}\n{dark_css}\n{}\n{}",
            crate::theme::radius::CSS,
            crate::animation::css()
        ),
    )
}

pub fn html(dark: bool) -> String {
    themed_html(include_str!("new_tab.html"), dark)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_page_uses_only_local_assets_and_both_palettes() {
        let page = html(true);
        assert!(page.contains("data-theme=\"dark\""));
        assert!(page.contains("--primary:#b5a4ff;"));
        assert!(page.contains("--primary:#6750a4;"));
        assert!(page.contains("src=\"/veyra-128.png\""));
        assert!(page.contains("href=\"/veyra-32.png\""));
        for remote_asset in [
            " src=\"http",
            " src=\"//",
            "@import",
            "url(",
            "rel=\"stylesheet\"",
        ] {
            assert!(!page.contains(remote_asset));
        }
    }
}
