use super::*;
impl Renderer {
    pub(super) fn folder(&self, x: f32, y: f32, color: Color) {
        unsafe {
            self.target.SetTransform(&Matrix3x2::translation(x, y));
            self.target
                .DrawGeometry(&self.vectors.folder, self.ink(color), 1.25, None);
            self.target.SetTransform(&Matrix3x2::identity());
        }
    }
    pub fn measure_bar(&self) -> Vec<(Button, f32)> {
        let measure = |name: &str| {
            let text: Vec<_> = name.encode_utf16().take(256).collect();
            let mut size = DWRITE_TEXT_METRICS::default();
            unsafe {
                if let Ok(layout) =
                    self.write_factory
                        .CreateTextLayout(&text, &self.label, 1024., XL)
                {
                    let _ = layout.GetMetrics(&mut size);
                }
            }
            (size.width.ceil() + FAVICON + GAP + 2. * XS).clamp(XXL, TAB_WIDTH)
        };
        crate::settings::read(|p| {
            p.bookmarks
                .iter()
                .enumerate()
                .filter(|(_, b)| b.group.is_empty())
                .map(|(i, b)| (Button::Mark(i), measure(&b.title)))
                .chain(
                    p.groups
                        .iter()
                        .enumerate()
                        .map(|(i, g)| (Button::Folder(i), measure(g))),
                )
                .collect()
        })
    }

    pub(super) fn bookmarks(&mut self, layout: &crate::ui::layout::Layout, c: &theme::Palette) {
        use Button::*;
        crate::settings::read(|p| {
            for &(button, bounds) in &layout.bar {
                if button == Bar {
                    continue;
                }
                let (hover, press) = self.motion.bar(button);
                if hover > 0. {
                    use crate::animation::mix;
                    self.fill(
                        bounds,
                        radius::SMALL,
                        mix(c.background, mix(c.hover, c.pressed, press), hover),
                    );
                }
                let icon = rect(bounds.left + GAP, bounds.top + GAP, FAVICON, FAVICON);
                let label = match button {
                    Mark(i) => {
                        let Some(b) = p.bookmarks.get(i) else {
                            continue;
                        };
                        if !self.image(&b.icon, icon, 1.) {
                            self.write(&[0xE774], icon, &self.small, c.icon);
                        }
                        &b.title
                    }
                    Folder(i) => {
                        self.folder(icon.left, icon.top, c.icon);
                        let Some(g) = p.groups.get(i) else { continue };
                        g
                    }
                    Overflow => {
                        let p = windows_numerics::Vector2::new;
                        let y = bounds.top + XL / 2.;
                        for x in [icon.left + 3., icon.left + 9.] {
                            unsafe {
                                self.target.DrawLine(
                                    p(x, y - GAP),
                                    p(x + GAP, y),
                                    self.ink(c.icon),
                                    1.5,
                                    None,
                                );
                                self.target.DrawLine(
                                    p(x + GAP, y),
                                    p(x, y + GAP),
                                    self.ink(c.icon),
                                    1.5,
                                    None,
                                );
                            }
                        }
                        continue;
                    }
                    _ => continue,
                };
                self.write(
                    &label.encode_utf16().take(256).collect::<Vec<_>>(),
                    Rect {
                        left: icon.right + GAP,
                        right: bounds.right - GAP,
                        ..bounds
                    },
                    &self.label,
                    c.text,
                );
            }
        });
    }
}
