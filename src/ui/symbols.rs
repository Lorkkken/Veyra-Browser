//! Local Lucide SVG symbols, shared with the internal WebView2 pages.
use windows::{Win32::Graphics::Direct2D::*, core::Result};

macro_rules! native_icons {
    ($($icon:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        pub(crate) enum Icon { $($icon),+ }
        const NAMES: &[&str] = &[$($name),+];
    }
}
native_icons! {
    Back => "arrow-left", Forward => "arrow-right", Reload => "rotate-cw",
    Close => "x", Privacy => "shield-check", Plus => "plus", Minus => "minus",
    Square => "square", Copy => "copy", Down => "chevron-down", Star => "star",
    Download => "download", Menu => "menu", Puzzle => "puzzle", Search => "search",
    Lock => "lock", Warning => "triangle-alert", Info => "info", Globe => "globe",
    Folder => "folder", More => "chevrons-right", Private => "glasses",
    History => "history", Library => "library", Cpu => "cpu", Settings => "settings",
    Check => "check", External => "external-link", Pencil => "pencil", Trash => "trash-2",
    NewFolder => "folder-plus", Panel => "panel-top", Ban => "ban", Restore => "rotate-ccw",
}

pub struct Symbols {
    pub paths: Vec<ID2D1PathGeometry>,
    pub stroke: ID2D1StrokeStyle,
}

impl Symbols {
    pub fn new(factory: &ID2D1Factory) -> Result<Self> {
        let sprite = include_str!("../../assets/icons/lucide.svg");
        let paths = NAMES
            .iter()
            .map(|name| {
                let id = format!("id=\"lucide-{name}\"");
                let path = sprite
                    .lines()
                    .find(|line| line.contains(&id))
                    .and_then(|line| line.split_once(" d=\""))
                    .and_then(|(_, data)| data.split_once('"'))
                    .expect("native symbol missing in embedded Lucide sprite")
                    .0;
                super::vectors::geometry(factory, path)
            })
            .collect::<Result<_>>()?;
        let stroke = unsafe {
            factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.,
                    ..Default::default()
                },
                None,
            )?
        };
        Ok(Self { paths, stroke })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_paths_fit_the_lucide_viewbox() -> Result<()> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let symbols = Symbols::new(&factory)?;
            for (name, path) in NAMES.iter().zip(symbols.paths) {
                let width = crate::theme::metrics::ICON_STROKE * 24. / crate::theme::metrics::ICON;
                let r = path.GetWidenedBounds(width, &symbols.stroke, None, 0.01)?;
                assert!(
                    r.left >= 0. && r.top >= 0. && r.right <= 24. && r.bottom <= 24.,
                    "{name}: {r:?}"
                );
                assert!(
                    (r.left + r.right - 24.).abs() <= 4. && (r.top + r.bottom - 24.).abs() <= 4.,
                    "{name}: {r:?}"
                );
            }
        }
        Ok(())
    }
}
