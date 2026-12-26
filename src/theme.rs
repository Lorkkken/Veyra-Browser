use windows::UI::ViewManagement::{UIColorType, UISettings};

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    pub fn is_dark(self) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => UISettings::new()
                .and_then(|settings| settings.GetColorValue(UIColorType::Background))
                .map_or(true, |color| color.G < 128),
        }
    }
}

pub type Color = u32;

// Window, strip, toolbar, inactive tabs and bookmarks share background.
// Search uses address. Dialog uses surface. Accent, focus and indicator use primary.
// Selection uses primary_container.
macro_rules! palette {
    ($($name:ident: $dark:expr, $light:expr,)+) => {
        pub struct Palette { $(pub $name: Color,)+ }
        pub const DARK: Palette = Palette { $($name:$dark,)+ };
        pub const LIGHT: Palette = Palette { $($name:$light,)+ };
        impl Palette {
            pub fn transition(dark:f32)->Self {
                Self { $($name:crate::animation::mix(LIGHT.$name,DARK.$name,dark),)+ }
            }
        }
    };
}
palette! {
    background: 0x080809, 0xF5F4F8,
    content: 0x0D0D0F, 0xFCFBFF,
    address: 0x141416, 0xEBE9F0,
    active_tab: 0x222225, 0xE6E3ED,
    surface: 0x1C1C1E, 0xF0EDF5,
    container: 0x222225, 0xEAE7F0,
    high: 0x29292D, 0xE1DEE8,
    hover: 0x29292D, 0xE2DFE9,
    pressed: 0x343438, 0xD6D2E0,
    primary: 0xB5A4FF, 0x6750A4,
    primary_hover: 0xC5B8FF, 0x594393,
    primary_pressed: 0x9D89EB, 0x4F378B,
    primary_container: 0x44357C, 0xEADDFF,
    on_primary: 0x201443, 0xFFFFFF,
    on_container: 0xE8DEFF, 0x21005D,
    logo: 0x44357C, 0x6750A4,
    logo_text: 0xD1C4FF, 0xFFFFFF,
    text: 0xE8E6EF, 0x1D1B20,
    secondary: 0x8C8998, 0x625F69,
    disabled: 0x5F5D68, 0x98949F,
    icon: 0xB5B2C0, 0x625F69,
    outline: 0x303035, 0xCAC5D2,
    subtle: 0x202024, 0xE0DCE6,
    success: 0x81C995, 0x287D46,
    warning: 0xF2C879, 0x926000,
    error: 0xF28B82, 0xBA1A1A,
}
pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub mod radius {
    pub const SMALL: f32 = 6.;
    pub const CONTROL: f32 = 8.;
    pub const CONTENT: f32 = 10.;
    pub const MENU: f32 = 12.;
    pub const PANEL: f32 = 14.;
    pub const ADDRESS: f32 = 17.;
    pub const CSS: &str = ":root{--card:16px;--dialog:20px;--input:12px;--button:10px;--pill:999px;--search:22px;--logo-radius:16px;--customize:20px}";
}

pub mod metrics {
    // All layout and text sizes are device-independent pixels (96 DPI).
    pub const BASE_DPI: f32 = 96.;
    pub const MIN_WIDTH: f32 = 560.;
    pub const MIN_HEIGHT: f32 = 260.;
    pub const DOWNLOAD_PANEL_WIDTH: f32 = 400.;
    pub const DOWNLOAD_PANEL_HEIGHT: f32 = 420.;
    pub const WIDTH: f32 = 1200.;
    pub const HEIGHT: f32 = 800.;
    pub const STRIP: f32 = 40.;
    pub const TOOLBAR: f32 = 44.;
    pub const BAR: f32 = 28.;
    pub const HEADER: f32 = STRIP + TOOLBAR;
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 12.;
    pub const L: f32 = 16.;
    pub const XL: f32 = 24.;
    pub const XXL: f32 = 32.;
    pub const GAP: f32 = XS;
    pub const EDGE: f32 = S;
    pub const BUTTON: f32 = XXL;
    pub const STEP: f32 = BUTTON + GAP;
    pub const CAPTION: f32 = 46.;
    pub const TAB_START: f32 = EDGE;
    pub const MIN_TAB_WIDTH: f32 = 48.;
    pub const MAX_TAB_WIDTH: f32 = 240.;
    pub const TAB_WIDTH: f32 = 180.;
    pub const TAB_HEIGHT: f32 = XXL;
    pub const NEW_TAB: f32 = 28.;
    pub const TAB_CLOSE: f32 = 20.;
    pub const INDICATOR: f32 = 2.;
    pub const ADDRESS_HEIGHT: f32 = 34.;
    pub const TEXT: f32 = 13.;
    pub const LABEL: f32 = 12.;
    pub const ICON: f32 = 18.;
    pub const FAVICON: f32 = L;
    pub const SMALL_ICON: f32 = 14.;
    pub const SYSTEM_ICON: f32 = 10.;
    pub const DIVIDER: f32 = 1.;
    pub const MENU_WIDTH: f32 = 240.;
    pub const MENU_PAD: f32 = 6.;
    pub const MENU_ROW: f32 = 36.;
}
