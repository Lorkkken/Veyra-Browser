use windows::UI::ViewManagement::{UIColorType, UISettings};

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
    Veyra,
}

// Resolve System once per settings change, never during a paint.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Scheme {
    #[default]
    Light,
    Dark,
    Veyra,
}

impl Mode {
    pub fn resolve(self) -> Scheme {
        match self {
            Self::Veyra => Scheme::Veyra,
            Self::Dark => Scheme::Dark,
            Self::Light => Scheme::Light,
            Self::System => UISettings::new()
                .and_then(|settings| settings.GetColorValue(UIColorType::Background))
                .map_or(Scheme::Dark, |color| {
                    if color.G < 128 {
                        Scheme::Dark
                    } else {
                        Scheme::Light
                    }
                }),
        }
    }
}

impl Scheme {
    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Veyra => "veyra",
        }
    }
    pub fn palette(self) -> &'static Palette {
        match self {
            Self::Light => &LIGHT,
            Self::Dark => &DARK,
            Self::Veyra => &VEYRA,
        }
    }
}

pub type Color = u32;
macro_rules! palette {
    ($($name:ident: $dark:expr, $light:expr, $veyra:expr,)+) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub struct Palette { $(pub $name: Color,)+ }
        pub const DARK: Palette = Palette { $($name:$dark,)+ };
        pub const LIGHT: Palette = Palette { $($name:$light,)+ };
        pub const VEYRA: Palette = Palette { $($name:$veyra,)+ };
        impl Palette {
            pub fn transition(&self, to:&Self, progress:f32)->Self {
                Self { $($name:crate::animation::mix(self.$name,to.$name,progress),)+ }
            }
        }
    };
}
palette! {
    //             Dark      Light     Veyra
    background: 0x050505, 0xF5F5F7, 0x14141F,
    address: 0x141414, 0xFFFFFF, 0x1C1D2D,
    address_focus: 0x202020, 0xFFFFFF, 0x292B40,
    active_tab: 0x202020, 0xFFFFFF, 0x292B40,
    surface: 0x141414, 0xFFFFFF, 0x1C1D2D,
    container: 0x202020, 0xF5F5F7, 0x292B40,
    hover: 0x292929, 0xEDEDF2, 0x32354D,
    pressed: 0x353535, 0xDFDFE9, 0x3D405A,
    primary: 0xB9A5F5, 0x6750A4, 0xA5A3D9,
    primary_hover: 0xC5B8FF, 0x594393, 0xB5B3E3,
    primary_pressed: 0x9D89EB, 0x4F378B, 0x9694C9,
    primary_container: 0x44357C, 0xEADDFF, 0x414264,
    on_primary: 0x201443, 0xFFFFFF, 0x14141F,
    on_container: 0xE8DEFF, 0x21005D, 0xE4E2F0,
    text: 0xE6E1E9, 0x202027, 0xE4E2F0,
    secondary: 0xA8A5AF, 0x625F69, 0xA1A3BA,
    disabled: 0x77747F, 0x85838F, 0x74768F,
    icon: 0xB8B5C0, 0x56545F, 0xB7B9CF,
    outline: 0x303030, 0xD8D8E0, 0x383B52,
    warning: 0xF2C879, 0x926000, 0xE3C397,
    error: 0xF2B8B5, 0xBA1A1A, 0xE7B8BE,
    progress_track: 0x35323D, 0xD6D2E0, 0x383B52,
}
pub const CLOSE_HOVER: Color = 0xC42B1C;
pub const ON_CLOSE: Color = 0xFFFFFF;

pub mod radius {
    pub const SMALL: f32 = 6.;
    pub const CONTROL: f32 = 8.;
    pub const CONTENT: f32 = 10.;
    pub const MENU: f32 = 12.;
    pub const PANEL: f32 = MENU;
    pub const ADDRESS: f32 = 18.;
    pub fn css() -> String {
        use super::metrics::{ICON, ICON_STROKE, TOOL_WIDTH};
        format!(
            ":root{{--icon-size:{ICON}px;--stroke:{ICON_STROKE}px;--target:{TOOL_WIDTH}px;--card:{MENU}px;--dialog:20px;--input:12px;--button:{CONTROL}px;--control:{CONTROL}px;--pill:999px;--search:22px;--logo-radius:16px;--customize:20px}}"
        )
    }
}

pub mod metrics {
    // All layout and text sizes are device-independent pixels (96 DPI).
    pub const BASE_DPI: f32 = 96.;
    pub const MIN_WIDTH: f32 = 560.;
    pub const MIN_HEIGHT: f32 = 260.;
    pub const DOWNLOAD_PANEL_WIDTH: f32 = 380.;
    pub const DOWNLOAD_PANEL_HEIGHT: f32 = 440.;
    pub const WIDTH: f32 = 1200.;
    pub const HEIGHT: f32 = 800.;
    pub const STRIP: f32 = 42.;
    pub const TOOLBAR: f32 = 44.;
    pub const BAR: f32 = 28.;
    pub const UPDATE_WIDTH: f32 = 180.;
    pub const UPDATE_PADDING: f32 = 10.;
    pub const PROMPT_WIDE: f32 = 1000.;
    pub const PROMPT_HEIGHT: f32 = 64.;
    pub const PROMPT_STACKED: f32 = 102.;
    pub const HEADER: f32 = STRIP + TOOLBAR;
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 12.;
    pub const L: f32 = 16.;
    pub const XL: f32 = 24.;
    pub const XXL: f32 = 32.;
    pub const GAP: f32 = XS;
    pub const EDGE: f32 = S;
    pub const TOOL_WIDTH: f32 = 28.;
    pub const TOOL_HEIGHT: f32 = TOOL_WIDTH;
    pub const TOOL_GAP: f32 = GAP;
    pub const TOOL_STEP: f32 = TOOL_WIDTH + TOOL_GAP;
    pub const CAPTION: f32 = 46.;
    pub const TAB_START: f32 = S;
    pub const MIN_TAB_WIDTH: f32 = 60.;
    pub const MAX_TAB_WIDTH: f32 = 240.;
    pub const TAB_WIDTH: f32 = 192.;
    pub const TAB_HEIGHT: f32 = 36.;
    pub const NEW_TAB: f32 = XXL;
    pub const TAB_CLOSE: f32 = TOOL_WIDTH;
    pub const TAB_CLOSE_ICON: f32 = 10.;
    pub const INDICATOR: f32 = 2.;
    pub const ADDRESS_HEIGHT: f32 = 36.;
    pub const ADDRESS_MARGIN: f32 = M;
    pub const ADDRESS_ICON: f32 = ICON;
    pub const TEXT: f32 = 13.;
    pub const LABEL: f32 = 12.;
    pub const ICON: f32 = 14.;
    pub const FAVICON: f32 = L;
    pub const ICON_STROKE: f32 = 1.5;
    pub const DIVIDER: f32 = 1.;
    pub const MENU_WIDTH: f32 = 240.;
    pub const MENU_PAD: f32 = 6.;
    pub const MENU_ROW: f32 = 34.;
}
