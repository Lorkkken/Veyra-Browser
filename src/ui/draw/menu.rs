use super::*;
impl Renderer {
    pub fn popup(
        &mut self,
        dc: HDC,
        area: RECT,
        dpi: u32,
        rows: &[crate::ui::menu::Row],
        corner: f32,
        dark: bool,
    ) -> Result<()> {
        let c = theme::palette(dark);
        let height = rows.len() as f32 * MENU_ROW + 2. * MENU_PAD;
        unsafe {
            self.target.BindDC(dc, &area)?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(c.subtle)));
            self.fill(
                rect(
                    DIVIDER,
                    DIVIDER,
                    MENU_WIDTH - 2. * DIVIDER,
                    height - 2. * DIVIDER,
                ),
                corner - DIVIDER,
                c.surface,
            );
            for (i, row) in rows.iter().enumerate() {
                let y = MENU_PAD + i as f32 * MENU_ROW;
                let x = MENU_PAD + S;
                let top = y + (MENU_ROW - ICON) / 2.;
                let bounds = rect(MENU_PAD, y, MENU_WIDTH - 2. * MENU_PAD, MENU_ROW);
                let hot = crate::animation::mix(c.hover, c.pressed, row.press.value);
                self.fill(
                    bounds,
                    radius::CONTROL,
                    crate::animation::mix(c.surface, hot, row.hover.value),
                );
                if let Some(symbol) = row.symbol {
                    self.target.SetTransform(&Matrix3x2::translation(x, top));
                    self.target
                        .FillGeometry(&self.symbols[symbol], self.ink(c.primary), None);
                    self.target.SetTransform(&Matrix3x2::identity());
                } else if matches!(row.action, crate::ui::menu::Action::Group(_)) {
                    let inset = (ICON - FAVICON) / 2.;
                    self.folder(x + inset, top + inset, c.primary);
                } else {
                    let bitmap = match row.action {
                        crate::ui::menu::Action::Visit(i) => crate::settings::read(|p| {
                            p.bookmarks.get(i).is_some_and(|b| {
                                let inset = (ICON - FAVICON) / 2.;
                                self.image(
                                    &b.icon,
                                    rect(x + inset, top + inset, FAVICON, FAVICON),
                                    1.,
                                )
                            })
                        }),
                        _ => false,
                    };
                    if !bitmap {
                        self.write(
                            &[row.glyph],
                            rect(x, top, ICON, ICON),
                            &self.icon,
                            c.primary,
                        );
                    }
                }
                self.write(
                    &row.text,
                    Rect {
                        left: x + ICON + M,
                        right: bounds.right - S - if row.enabled { 0. } else { ICON },
                        ..bounds
                    },
                    &self.text,
                    if row.enabled { c.text } else { c.secondary },
                );
                if !row.enabled {
                    let p = windows_numerics::Vector2::new;
                    let cx = bounds.right - S - ICON / 2.;
                    let cy = y + MENU_ROW / 2.;
                    self.target.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: p(cx, cy),
                            radiusX: 6.,
                            radiusY: 6.,
                        },
                        self.ink(c.disabled),
                        DIVIDER,
                        None,
                    );
                    self.target.DrawLine(
                        p(cx - GAP, cy + GAP),
                        p(cx + GAP, cy - GAP),
                        self.ink(c.disabled),
                        DIVIDER,
                        None,
                    );
                }
            }
            self.target.EndDraw(None, None)
        }
    }
}
