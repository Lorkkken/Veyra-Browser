use super::*;
impl Renderer {
    pub fn popup(
        &mut self,
        dc: HDC,
        area: RECT,
        dpi: u32,
        rows: &[crate::ui::menu::Row],
        corner: f32,
        scheme: theme::Scheme,
    ) -> Result<()> {
        let c = scheme.palette();
        let height = rows.len() as f32 * MENU_ROW + 2. * MENU_PAD;
        unsafe {
            self.target.BindDC(dc, &area)?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(c.outline)));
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
                let top = y + (MENU_ROW - FAVICON) / 2.;
                let bounds = rect(MENU_PAD, y, MENU_WIDTH - 2. * MENU_PAD, MENU_ROW);
                let hot = crate::animation::mix(c.hover, c.pressed, row.press.value);
                self.fill(
                    bounds,
                    radius::CONTROL,
                    crate::animation::mix(c.surface, hot, row.hover.value),
                );
                let bitmap = match row.action {
                    crate::ui::menu::Action::Visit(i) => crate::settings::read(|p| {
                        p.bookmarks.get(i).is_some_and(|b| {
                            self.image(&b.icon, rect(x, top, FAVICON, FAVICON), 1.)
                        })
                    }),
                    _ => false,
                };
                if !bitmap {
                    self.icon(
                        row.icon,
                        rect(x, top, FAVICON, FAVICON),
                        FAVICON,
                        if row.enabled { c.icon } else { c.disabled },
                    );
                }
                self.write(
                    &row.text,
                    Rect {
                        left: x + FAVICON + M,
                        right: bounds.right - S - if row.enabled { 0. } else { FAVICON },
                        ..bounds
                    },
                    &self.text,
                    if row.enabled { c.text } else { c.secondary },
                );
                if !row.enabled && !matches!(row.icon, Icon::Folder) {
                    self.icon(
                        Icon::Ban,
                        rect(bounds.right - S - FAVICON, top, FAVICON, FAVICON),
                        FAVICON,
                        c.disabled,
                    );
                }
            }
            self.target.EndDraw(None, None)
        }
    }
}
