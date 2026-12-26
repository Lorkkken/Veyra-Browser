mod bookmarks;
mod menu;
use super::{
    State,
    layout::{Button, rect},
    vectors::Vectors,
};
use crate::theme::{self, Color, metrics::*, radius};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
    core::{Result, w},
};
use windows_numerics::Matrix3x2;

type Rect = D2D_RECT_F;

fn rgb(value: Color) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((value >> shift) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.,
    }
}

pub fn font_family() -> windows::core::PCWSTR {
    static VARIABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *VARIABLE.get_or_init(|| unsafe {
        let mut collection = None;
        let mut exists = windows::core::BOOL::default();
        let Ok(write) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else {
            return false;
        };
        let _ = write.GetSystemFontCollection(&mut collection, false);
        if let Some(fonts) = collection {
            let _ = fonts.FindFamilyName(w!("Segoe UI Variable"), &mut 0, &mut exists);
        }
        exists.as_bool()
    }) {
        w!("Segoe UI Variable")
    } else {
        w!("Segoe UI")
    }
}

pub struct Renderer {
    brand: std::rc::Rc<[u8]>,
    write_factory: IDWriteFactory,
    symbols: Vec<ID2D1PathGeometry>,
    icons: std::collections::HashMap<Vec<u8>, ID2D1Bitmap>,
    pub(super) motion: super::motion::Motion,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    vectors: Vectors,
    label: IDWriteTextFormat,
    text: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    small: IDWriteTextFormat,
    system: IDWriteTextFormat,
}

impl Renderer {
    pub fn new(dark: bool) -> Result<Self> {
        // Factories, device resources and formats stay on the window STA.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                ..Default::default()
            })?;
            let brush = target.CreateSolidColorBrush(&rgb(0), None)?;
            let vectors = Vectors::new(&factory)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font = |size, weight, icon| -> Result<IDWriteTextFormat> {
                let name = if icon {
                    w!("Segoe MDL2 Assets")
                } else {
                    font_family()
                };
                let format = write.CreateTextFormat(
                    name,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                if icon {
                    format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                } else {
                    let ellipsis = write.CreateEllipsisTrimmingSign(&format)?;
                    format.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &ellipsis,
                    )?;
                }
                Ok(format)
            };
            Ok(Self {
                brand: crate::engine::brand_icon()?.into(),
                write_factory: write.clone(),
                symbols: super::symbols::load(&factory)?,
                icons: Default::default(),
                motion: super::motion::Motion::new(dark),
                target,
                brush,
                vectors,
                label: font(LABEL, DWRITE_FONT_WEIGHT_NORMAL, false)?,
                text: font(TEXT, DWRITE_FONT_WEIGHT_NORMAL, false)?,
                icon: font(ICON, DWRITE_FONT_WEIGHT_NORMAL, true)?,
                small: font(SMALL_ICON, DWRITE_FONT_WEIGHT_NORMAL, true)?,
                system: font(SYSTEM_ICON, DWRITE_FONT_WEIGHT_NORMAL, true)?,
            })
        }
    }

    fn ink(&self, color: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&rgb(color)) };
        &self.brush
    }

    fn fill(&self, bounds: Rect, radius: f32, color: Color) {
        unsafe {
            self.target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: bounds,
                    radiusX: radius,
                    radiusY: radius,
                },
                self.ink(color),
            )
        }
    }

    fn write(&self, content: &[u16], bounds: Rect, format: &IDWriteTextFormat, color: Color) {
        if bounds.right <= bounds.left {
            return;
        }
        unsafe {
            self.target.DrawText(
                content,
                format,
                &bounds,
                self.ink(color),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        }
    }

    fn image(&mut self, data: &[u8], dst: Rect, opacity: f32) -> bool {
        use crate::engine::{ICON_BYTES, ICON_SIZE};
        if data.len() != ICON_BYTES {
            return false;
        }
        unsafe {
            if !self.icons.contains_key(data) {
                let Ok(bitmap) = self.target.CreateBitmap(
                    D2D_SIZE_U {
                        width: ICON_SIZE,
                        height: ICON_SIZE,
                    },
                    Some(data.as_ptr().cast()),
                    ICON_SIZE * 4,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: BASE_DPI,
                        dpiY: BASE_DPI,
                    },
                ) else {
                    return false;
                };
                if self.icons.len() >= 128 {
                    self.icons.clear();
                }
                self.icons.insert(data.to_vec(), bitmap);
            }
            self.target.DrawBitmap(
                &self.icons[data],
                Some(&dst),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        true
    }
    pub fn finish_motion(&mut self) {
        self.motion.enabled = false;
    }
    pub fn running(&self) -> bool {
        self.motion.running
    }
    pub fn preferences_changed(&mut self) {
        self.motion.preferences_changed()
    }
    // The paint DC is valid only between BeginPaint and EndPaint. Bind just
    // the header, leaving WebView2's child window out of the render target.
    pub fn paint(
        &mut self,
        dc: HDC,
        area: RECT,
        dpi: u32,
        state: &State,
        maximized: bool,
    ) -> Result<()> {
        let layout = state.layout(area.right, dpi);
        use crate::animation::mix;
        let colors = theme::Palette::transition(self.motion.advance(state, &layout));
        let empty = super::Page::default();
        let page = state.tabs.current().unwrap_or(&empty);
        let address = layout.address;
        unsafe {
            self.target.BindDC(dc, &area)?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(colors.background)));
        }
        for (index, item) in state
            .tabs
            .pages
            .iter()
            .enumerate()
            .skip(layout.first)
            .take(layout.count)
        {
            let (selected, enter) = self.motion.tab(item.id);
            let mut tab = layout.tab_rect(index);
            if tab.left >= self.motion.close_x {
                let dx = GAP * self.motion.shift.value;
                tab.left += dx;
                tab.right += dx;
            }
            let (hover, close_hover) = self.motion.hover(item.id);
            let surface = mix(
                mix(colors.background, colors.hover, hover),
                colors.active_tab,
                selected,
            );
            self.fill(tab, radius::CONTROL, surface);
            if selected > 0. {
                self.fill(
                    rect(
                        tab.left + GAP,
                        tab.bottom - INDICATOR,
                        tab.right - tab.left - 2. * GAP,
                        INDICATOR,
                    ),
                    INDICATOR / 2.,
                    mix(surface, colors.primary, selected),
                );
            }
            let label = mix(surface, colors.text, enter);
            let icon = rect(
                tab.left
                    + if tab.right - tab.left < 64. {
                        GAP
                    } else {
                        EDGE
                    },
                tab.top + S,
                FAVICON,
                FAVICON,
            );
            if item.url == crate::navigation::HOME
                || crate::settings::internal(&item.url)
                || crate::downloads::is_page(&item.url)
            {
                let brand = self.brand.clone();
                self.image(&brand, icon, enter);
            } else if !self.image(item.icon.as_deref().unwrap_or_default(), icon, enter) {
                self.write(
                    &[0xE774],
                    icon,
                    &self.small,
                    mix(surface, colors.icon, enter),
                );
            }
            self.write(
                if item.title.is_empty() {
                    &item.host
                } else {
                    &item.title
                },
                Rect {
                    left: icon.right + GAP,
                    right: tab.right - TAB_CLOSE - 2. * GAP,
                    ..tab
                },
                &self.label,
                label,
            );
            let close = super::layout::Layout::close(tab);
            if close_hover > 0. {
                self.fill(
                    close,
                    radius::SMALL,
                    mix(
                        surface,
                        if state.pressed == Some(Button::TabClose(index)) {
                            colors.pressed
                        } else {
                            colors.hover
                        },
                        close_hover,
                    ),
                );
            }
            self.write(
                &[0xE8BB],
                close,
                &self.system,
                mix(surface, colors.icon, enter),
            );
        }
        self.fill(
            address,
            radius::ADDRESS,
            if state.editing {
                colors.primary
            } else {
                colors.subtle
            },
        );
        self.fill(
            Rect {
                left: address.left + DIVIDER,
                top: address.top + DIVIDER,
                right: address.right - DIVIDER,
                bottom: address.bottom - DIVIDER,
            },
            radius::ADDRESS - DIVIDER,
            colors.address,
        );
        if !state.editing {
            let mut bounds = layout.address_text();
            if page.address.is_empty() {
                self.write(
                    &[0xE721],
                    rect(bounds.left, address.top, SMALL_ICON, ADDRESS_HEIGHT),
                    &self.small,
                    colors.secondary,
                );
                bounds.left += SMALL_ICON + S;
                self.write(
                    &"Поиск или адрес".encode_utf16().collect::<Vec<_>>(),
                    bounds,
                    &self.text,
                    colors.secondary,
                );
            } else {
                self.write(&page.address, bounds, &self.text, colors.text);
            }
            let t = self.motion.toast.value;
            if t > 0. {
                let badge = rect(
                    bounds.right - 148.,
                    address.top + (ADDRESS_HEIGHT - XL) / 2.,
                    148.,
                    XL,
                );
                let bg = mix(colors.address, colors.primary_container, t);
                self.fill(badge, radius::CONTROL, bg);
                self.write(
                    &"Закладка добавлена".encode_utf16().collect::<Vec<_>>(),
                    Rect {
                        left: badge.left + M,
                        ..badge
                    },
                    &self.label,
                    mix(bg, colors.on_container, t),
                );
            }
        }
        self.bookmarks(&layout, &colors);
        let starred = crate::settings::marked(&page.url);
        for (i, (button, bounds)) in layout.buttons.into_iter().enumerate() {
            use Button::*;
            let enabled = state.enabled(button);
            let (hover, pressed) = self.motion.button(i);
            let system = matches!(button, Minimize | Maximize | Close);
            if bounds.right <= bounds.left {
                continue;
            }
            let color = match button {
                Security if page.https && page.success => colors.primary,
                Security if page.url.starts_with("http://") => colors.warning,
                Security => colors.icon,
                Star if starred => colors.primary,
                Close if hover > 0. => colors.text,
                _ if !enabled => colors.disabled,
                _ => colors.icon,
            };
            if hover > 0. {
                let base = if button == Star {
                    colors.address
                } else {
                    colors.background
                };
                let target = if button == Close {
                    colors.error
                } else {
                    mix(colors.hover, colors.pressed, pressed)
                };
                self.fill(
                    bounds,
                    if system { 0. } else { radius::CONTROL },
                    mix(base, target, hover),
                );
            }
            if button == Extensions {
                unsafe {
                    self.target.SetTransform(&Matrix3x2::translation(
                        bounds.left + (BUTTON - 20.) / 2.,
                        bounds.top + (BUTTON - 20.) / 2.,
                    ));
                    self.target
                        .DrawGeometry(&self.vectors.puzzle, self.ink(color), 1.5, None);
                    self.target.SetTransform(&Matrix3x2::identity());
                }
                continue;
            }
            let glyph = match button {
                Back => 0xE72B,
                Forward => 0xE72A,
                Reload if page.loading.is_some() => 0xE711,
                Reload => 0xE72C,
                Security if page.https && page.success => 0xE72E,
                Security => 0xE946,
                NewTab => 0xE710,
                Close => 0xE8BB,
                Minimize => 0xE921,
                Maximize if maximized => 0xE923,
                Maximize => 0xE922,
                TabList => 0xE70D,
                Star if starred => 0xE735,
                Star => 0xE734,
                Downloads => 0xE896,
                Menu => 0xE700,
                _ => unreachable!(),
            };
            let format = if system { &self.system } else { &self.icon };
            self.write(&[glyph], bounds, format, color);
            if button == Downloads && state.download_in_progress {
                let badge = rect(bounds.right - EDGE, bounds.top + GAP, GAP, GAP);
                self.fill(badge, GAP / 2., colors.primary);
            }
        }
        unsafe { self.target.EndDraw(None, None) }
    }
}
