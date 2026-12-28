mod bookmarks;
mod menu;
mod notices;
use super::{
    State,
    layout::{Button, rect},
    symbols::{Icon, Symbols},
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
use windows_numerics::{Matrix3x2, Vector2};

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
    factory: ID2D1Factory,
    brand: std::rc::Rc<[u8]>,
    write_factory: IDWriteFactory,
    symbols: Symbols,
    icons: std::collections::HashMap<Vec<u8>, ID2D1Bitmap>,
    pub(super) motion: super::motion::Motion,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    label: IDWriteTextFormat,
    text: IDWriteTextFormat,
}

impl Renderer {
    pub fn new(scheme: theme::Scheme) -> Result<Self> {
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
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font = |size| -> Result<IDWriteTextFormat> {
                let format = write.CreateTextFormat(
                    font_family(),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let ellipsis = write.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &ellipsis,
                )?;
                Ok(format)
            };
            Ok(Self {
                brand: crate::engine::brand_icon()?.into(),
                write_factory: write.clone(),
                symbols: Symbols::new(&factory)?,
                factory,
                icons: Default::default(),
                motion: super::motion::Motion::new(scheme),
                target,
                brush,
                label: font(LABEL)?,
                text: font(TEXT)?,
            })
        }
    }

    fn icon(&self, icon: Icon, bounds: Rect, size: f32, color: Color) {
        let scale = size / 24.;
        let x = (bounds.left + bounds.right - size) / 2.;
        let y = (bounds.top + bounds.bottom - size) / 2.;
        unsafe {
            self.target
                .SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(x, y)));
            // The stroke is specified in DIPs, independent of the SVG viewport.
            self.target.DrawGeometry(
                &self.symbols.paths[icon as usize],
                self.ink(color),
                ICON_STROKE / scale,
                &self.symbols.stroke,
            );
            self.target.SetTransform(&Matrix3x2::identity());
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
    pub fn close_tab(&mut self, page: super::Page) {
        self.motion.close_tab(page);
    }

    pub fn address_colors(&self) -> (Color, Color) {
        let colors = self.motion.theme();
        (
            colors.text,
            crate::animation::mix(
                colors.address,
                colors.address_focus,
                self.motion.focus.value,
            ),
        )
    }

    pub fn hit(
        &self,
        layout: &super::layout::Layout,
        state: &State,
        x: i32,
        y: i32,
    ) -> Option<Button> {
        use super::layout::Layout;
        if !self.motion.running {
            return layout.hit(x, y);
        }
        let (x, y) = (x as f32 / layout.scale, y as f32 / layout.scale);
        let max_x = layout.width - CAPTION * 3.;
        let range = layout.first..layout.first + layout.count;
        let dragged = state.drag_x.and_then(|_| {
            range
                .contains(&state.tabs.active)
                .then_some(state.tabs.active)
        });
        if x < max_x && y >= layout.tab.top && y < layout.tab.bottom {
            for index in dragged
                .into_iter()
                .chain(range.rev().filter(|i| Some(*i) != dragged))
            {
                if let Some(bounds) = self
                    .motion
                    .bounds(state.tabs.pages[index].id, layout.tab.top)
                    && let Some(hit) = Layout::hit_tab(bounds, index, x, y)
                {
                    return Some(hit);
                }
            }
        }
        layout.hit_controls(x, y, self.motion.new_tab_x.value.min(max_x - NEW_TAB))
    }

    fn download_ring(&self, bounds: Rect, colors: &theme::Palette) {
        use crate::animation::mix;
        let alpha = self.motion.progress_alpha.value;
        let center = Vector2::new(
            (bounds.left + bounds.right) / 2.,
            (bounds.top + bounds.bottom) / 2.,
        );
        let radius = 11.;
        let ring = D2D1_ELLIPSE {
            point: center,
            radiusX: radius,
            radiusY: radius,
        };
        let progress = self.motion.progress.value;
        let ink = |color| self.ink(mix(colors.background, color, alpha));
        unsafe {
            self.target
                .DrawEllipse(&ring, ink(colors.progress_track), ICON_STROKE, None);
            if progress >= 0.999 {
                self.target
                    .DrawEllipse(&ring, ink(colors.primary), ICON_STROKE, None);
            } else if progress > 0.
                && let Ok(path) = self.factory.CreatePathGeometry()
                && let Ok(sink) = path.Open()
            {
                let angle = std::f32::consts::TAU * progress;
                sink.BeginFigure(
                    Vector2::new(center.X, center.Y - radius),
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: Vector2::new(
                        center.X + radius * angle.sin(),
                        center.Y - radius * angle.cos(),
                    ),
                    size: D2D_SIZE_F {
                        width: radius,
                        height: radius,
                    },
                    rotationAngle: 0.,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if progress > 0.5 {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    self.target
                        .DrawGeometry(&path, ink(colors.primary), ICON_STROKE, None);
                }
            }
        }
    }

    fn draw_tab(&mut self, item: &super::Page, top: f32, pressed: bool, colors: &theme::Palette) {
        use crate::animation::mix;
        let (selected, enter) = self.motion.tab(item.id);
        let tab = self.motion.bounds(item.id, top).unwrap();
        let width = tab.right - tab.left;
        if enter <= 0. || width <= 0. {
            return;
        }
        let (hover, close_hover) = self.motion.hover(item.id);
        let surface = mix(
            mix(colors.background, colors.hover, hover),
            colors.active_tab,
            selected,
        );
        let surface = mix(colors.background, surface, enter);
        self.fill(tab, radius::CONTROL.min(width / 2.), surface);
        if selected > 0. && width > 2. * GAP {
            let bottom = rect(tab.left, tab.bottom - INDICATOR, width, INDICATOR);
            unsafe {
                self.target
                    .PushAxisAlignedClip(&bottom, D2D1_ANTIALIAS_MODE_ALIASED)
            };
            self.fill(
                tab,
                radius::CONTROL.min(width / 2.),
                mix(surface, colors.primary, selected * enter),
            );
            unsafe { self.target.PopAxisAlignedClip() };
        }
        unsafe {
            self.target
                .PushAxisAlignedClip(&tab, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        };
        let label = mix(surface, colors.text, enter);
        let icon = rect(
            tab.left
                + if tab.right - tab.left < 64. {
                    GAP
                } else {
                    EDGE
                },
            tab.top + (TAB_HEIGHT - FAVICON) / 2.,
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
            self.icon(Icon::Globe, icon, ICON, mix(surface, colors.icon, enter));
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
        if width >= MIN_TAB_WIDTH * 0.75 {
            let close = super::layout::Layout::close(tab);
            if close_hover > 0. {
                self.fill(
                    close,
                    radius::SMALL,
                    mix(
                        surface,
                        if pressed {
                            colors.pressed
                        } else {
                            colors.hover
                        },
                        close_hover,
                    ),
                );
            }
            self.icon(
                Icon::Close,
                close,
                TAB_CLOSE_ICON,
                mix(surface, colors.icon, enter),
            );
        }
        unsafe { self.target.PopAxisAlignedClip() };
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
        let colors = self.motion.advance(state, &layout);
        let empty = super::Page::default();
        let page = state.tabs.current().unwrap_or(&empty);
        let address = layout.address;
        unsafe {
            self.target.BindDC(dc, &area)?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target
                .SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(colors.background)));
        }
        let strip = rect(0., 0., layout.width - 3. * CAPTION, STRIP);
        unsafe {
            self.target
                .PushAxisAlignedClip(&strip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        };
        for page in self.motion.removed() {
            self.draw_tab(&page, layout.tab.top, false, &colors);
        }
        let visible = layout.first..layout.first + layout.count;
        let dragged = state.drag_x.and_then(|_| {
            visible
                .contains(&state.tabs.active)
                .then_some(state.tabs.active)
        });
        for index in visible
            .filter(|index| Some(*index) != dragged)
            .chain(dragged)
        {
            self.draw_tab(
                &state.tabs.pages[index],
                layout.tab.top,
                state.pressed == Some(Button::TabClose(index)),
                &colors,
            );
        }
        unsafe { self.target.PopAxisAlignedClip() };
        self.fill(
            address,
            radius::ADDRESS,
            mix(colors.outline, colors.primary, self.motion.focus.value),
        );
        self.fill(
            Rect {
                left: address.left + DIVIDER,
                top: address.top + DIVIDER,
                right: address.right - DIVIDER,
                bottom: address.bottom - DIVIDER,
            },
            radius::ADDRESS - DIVIDER,
            mix(
                colors.address,
                colors.address_focus,
                self.motion.focus.value,
            ),
        );
        let (security_icon, security_color) = if page.address.is_empty() {
            (Icon::Search, colors.secondary)
        } else if page.https && page.success {
            (Icon::Lock, colors.icon)
        } else if page.url.starts_with("http://") {
            (Icon::Warning, colors.warning)
        } else {
            (Icon::Info, colors.icon)
        };
        self.icon(
            security_icon,
            rect(address.left + M, address.top, ADDRESS_ICON, ADDRESS_HEIGHT),
            ADDRESS_ICON,
            security_color,
        );
        if !state.editing {
            let bounds = layout.address_text();
            if page.address.is_empty() {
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
        for (i, (button, mut bounds)) in layout.buttons.into_iter().enumerate() {
            use Button::*;
            let enabled = state.enabled(button);
            let (hover, pressed) = self.motion.button(i);
            let system = matches!(button, Minimize | Maximize | Close);
            if bounds.right <= bounds.left {
                continue;
            }
            if button == NewTab {
                let end = layout.width - CAPTION * 3. - NEW_TAB;
                bounds = rect(
                    self.motion.new_tab_x.value.min(end),
                    bounds.top,
                    NEW_TAB,
                    NEW_TAB,
                );
            }
            let color = match button {
                Downloads => mix(colors.icon, colors.primary, self.motion.pulse),
                Star if starred => colors.primary,
                Close if hover > 0. => theme::ON_CLOSE,
                _ if !enabled => colors.disabled,
                _ => colors.icon,
            };
            if hover > 0. {
                let base = if button == Star {
                    mix(
                        colors.address,
                        colors.address_focus,
                        self.motion.focus.value,
                    )
                } else {
                    colors.background
                };
                let target = if button == Close {
                    theme::CLOSE_HOVER
                } else {
                    mix(colors.hover, colors.pressed, pressed)
                };
                self.fill(
                    bounds,
                    if system { 0. } else { radius::CONTROL },
                    mix(base, target, hover),
                );
            }
            let icon = match button {
                Back => Icon::Back,
                Forward => Icon::Forward,
                Reload if page.loading.is_some() => Icon::Close,
                Reload => Icon::Reload,
                Privacy => Icon::Privacy,
                NewTab => Icon::Plus,
                Close => Icon::Close,
                Minimize => Icon::Minus,
                Maximize if maximized => Icon::Copy,
                Maximize => Icon::Square,
                TabList => Icon::Down,
                Star => Icon::Star,
                Extensions => Icon::Puzzle,
                Downloads => Icon::Download,
                Menu => Icon::Menu,
                _ => unreachable!(),
            };
            if button == Downloads && self.motion.progress_alpha.value > 0. {
                self.download_ring(bounds, &colors);
            }
            let size = if button == Downloads {
                ICON * (1. + 0.12 * self.motion.pulse)
            } else {
                ICON
            };
            if button == Downloads {
                let (bounds, size) = download_geometry(bounds, size, layout.scale);
                self.icon(icon, bounds, size, color);
            } else {
                self.icon(icon, bounds, size, color);
            }
        }
        self.notices(state, &layout, &colors);
        unsafe { self.target.EndDraw(None, None) }
    }
}

// Align the center stroke of the original 24-unit Lucide path to pixel centers
// for odd physical stroke widths and pixel edges for even widths.
fn download_geometry(mut bounds: Rect, size: f32, scale: f32) -> (Rect, f32) {
    let phase = ((ICON_STROKE * scale).round() % 2.) * 0.5;
    let align = |center: f32| ((center * scale - phase).round() + phase) / scale - center;
    let x = align((bounds.left + bounds.right) * 0.5);
    let y = align((bounds.top + bounds.bottom) * 0.5);
    bounds.left += x;
    bounds.right += x;
    bounds.top += y;
    bounds.bottom += y;
    // Apply the same base scale throughout the pulse to avoid endpoint jumps.
    (bounds, (ICON * scale).round() / scale * (size / ICON))
}

#[test]
fn download_icon_direct2d_coverage() -> Result<()> {
    use windows::Win32::Graphics::Gdi::*;
    let _apartment = crate::app::Apartment::init()?;
    let renderer = Renderer::new(theme::Scheme::Dark)?;
    for dpi in [96, 120, 144, 168, 192] {
        let scale = dpi as f32 / BASE_DPI;
        let side = (32. * scale) as i32;
        // Top-down 32-bit test surface. D2D is finished before reading the pixels.
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: side,
                    biHeight: -side,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut ptr = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut ptr, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bmp.into());
            renderer.target.BindDC(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: side,
                    bottom: side,
                },
            )?;
            renderer.target.SetDpi(dpi as f32, dpi as f32);
            renderer.target.BeginDraw();
            renderer.target.Clear(Some(&rgb(0)));
            let (bounds, size) = download_geometry(rect(0., 0., 32., 32.), ICON, scale);
            renderer.icon(Icon::Download, bounds, size, 0xffffff);
            renderer.target.EndDraw(None, None)?;
            let data = std::slice::from_raw_parts(ptr.cast::<u32>(), (side * side) as usize);
            let partial = data.iter().filter(|v| matches!(**v & 255, 1..=254)).count();
            let bright = data.iter().filter(|v| **v & 255 > 150).count();
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            assert!(partial > 15 && bright > 10, "missing coverage at {dpi} dpi");
        }
    }
    Ok(())
}
