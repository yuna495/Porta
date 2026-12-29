//! A single scene compositor is used by the popup and the management preview.
use crate::{
    graphics::Bitmap,
    icons::Pixels,
    layout::{px, Grid},
};
use std::rc::Rc;
pub fn style(settings: &crate::config::LauncherSettings, dpi: u32) -> crate::composite::Style {
    crate::composite::Style {
        radius: px(settings.corner_radius as i32, dpi),
        alpha: ((settings.opacity * 255) / 100) as u8,
        background: settings.background_color.0,
        hover_color: settings.hover_color.0,
        // Preserve v0.1.4's default rounding, including 7px at 125%.
        hover_radius: if settings.hover_radius == 6 {
            (px(10, dpi) * 3 / 5).max(1)
        } else {
            px(settings.hover_radius as i32, dpi)
        },
        border: settings
            .border_enabled
            .then_some((settings.border_color.0, px(1, dpi).max(1))),
    }
}
pub unsafe fn render(
    grid: Grid,
    icons: &[Option<Rc<Bitmap>>],
    page: usize,
    hover: Option<usize>,
    settings: &crate::config::LauncherSettings,
    dpi: u32,
) -> Pixels {
    if grid.width <= 0 || grid.height <= 0 {
        return Pixels {
            width: 1,
            height: 1,
            bytes: vec![0; 4],
        };
    }
    let start = page * grid.capacity();
    let mut sprites = vec![];
    let mut hover_rect = None;
    for (n, index) in (start..icons.len().min(start + grid.capacity())).enumerate() {
        let x = grid.pad + (n % grid.columns) as i32 * grid.cell;
        let y = grid.pad + (n / grid.columns) as i32 * grid.cell;
        if hover == Some(index) {
            let inset = (grid.cell / 16).max(2);
            hover_rect = Some([
                x + inset,
                y + inset,
                x + grid.cell - inset,
                y + grid.cell - inset,
            ]);
        }
        if let Some(icon) = &icons[index] {
            sprites.push(crate::composite::Sprite {
                x: x + (grid.cell - icon.width) / 2,
                y: y + (grid.cell - icon.height) / 2,
                width: icon.width as usize,
                height: icon.height as usize,
                pixels: icon.pixels(),
            });
        }
    }
    Pixels {
        width: grid.width as usize,
        height: grid.height as usize,
        bytes: crate::composite::compose(
            grid.width as usize,
            grid.height as usize,
            &style(settings, dpi),
            hover_rect,
            &sprites,
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_style_scales_and_keeps_opacity_separate() {
        for dpi in [96, 120, 144] {
            for radius in [0, 32] {
                let s = crate::config::LauncherSettings {
                    corner_radius: radius,
                    padding: radius,
                    hover_radius: if radius == 0 { 0 } else { 24 },
                    opacity: 40,
                    border_enabled: true,
                    ..Default::default()
                };
                let r = style(&s, dpi);
                assert_eq!(r.radius, px(radius as i32, dpi));
                assert_eq!(r.alpha, 102);
                assert_eq!(r.background, 0x202227);
                assert_eq!(r.border, Some((0x373941, px(1, dpi))));
                assert_eq!(r.hover_radius, px(s.hover_radius as i32, dpi));
            }
        }
    }
}
