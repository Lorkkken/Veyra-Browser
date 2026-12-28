use super::*;
use crate::ui::layout::Layout;
impl Renderer {
    pub(super) fn notices(&self, state: &State, layout: &Layout, c: &theme::Palette) {
        use Button::*;
        let text = |s: &str, bounds: Rect, format: &IDWriteTextFormat, color| {
            self.write(&s.encode_utf16().collect::<Vec<_>>(), bounds, format, color)
        };
        if state.default_prompt {
            let y = HEADER + if layout.bar.is_empty() { 0. } else { BAR };
            let h = Layout::prompt_height(layout.width);
            self.fill(
                rect(EDGE, y, layout.width - 2. * EDGE, h - GAP),
                radius::PANEL,
                c.surface,
            );
            let width = if layout.width >= PROMPT_WIDE {
                layout.width - 520.
            } else {
                layout.width - 2. * XL
            };
            text(
                "Сделайте Veyra браузером по умолчанию",
                rect(XL, y + S, width, 20.),
                &self.text,
                c.text,
            );
            text(
                "Открывайте ссылки и веб-страницы в Veyra Browser автоматически",
                rect(XL, y + 28., width, 20.),
                &self.label,
                c.secondary,
            );
        }
        for &(button, bounds) in &layout.notices {
            let (label, accent) = match button {
                Update => ("Доступно обновление", true),
                SetDefault => ("Установить по умолчанию", true),
                NotNow => ("Не сейчас", false),
                Never => ("Больше не показывать", false),
                _ => continue,
            };
            let hot = state.hovered == Some(button);
            let pressed = hot && state.pressed == Some(button);
            let (bg, fg) = if accent {
                (
                    if pressed {
                        c.primary_pressed
                    } else if hot {
                        c.primary_hover
                    } else {
                        c.primary
                    },
                    c.on_primary,
                )
            } else {
                (
                    if pressed {
                        c.pressed
                    } else if hot {
                        c.hover
                    } else {
                        c.container
                    },
                    c.text,
                )
            };
            self.fill(bounds, radius::CONTROL, bg);
            let mut label_bounds = bounds;
            label_bounds.left += UPDATE_PADDING;
            label_bounds.right -= UPDATE_PADDING;
            if button == Update {
                self.icon(
                    Icon::Reload,
                    rect(label_bounds.left, bounds.top + S, L, L),
                    L,
                    fg,
                );
                if bounds.right - bounds.left < UPDATE_WIDTH - 1. {
                    if hot {
                        let tip = rect(
                            bounds.right - UPDATE_WIDTH,
                            STRIP - XXL - GAP,
                            UPDATE_WIDTH,
                            XXL,
                        );
                        self.fill(tip, radius::CONTROL, c.container);
                        text(
                            label,
                            Rect {
                                left: tip.left + M,
                                ..tip
                            },
                            &self.text,
                            c.text,
                        );
                    }
                    continue;
                }
                label_bounds.left += L + S;
            }
            text(label, label_bounds, &self.text, fg);
        }
    }
}
