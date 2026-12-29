//! A single scene compositor is used by the popup and the management preview.
use crate::{
    graphics::Bitmap,
    icons::Pixels,
    layout::{px, Grid},
};
use std::rc::Rc;
pub unsafe fn render(
    grid: Grid,
    icons: &[Option<Rc<Bitmap>>],
    page: usize,
    hover: Option<usize>,
    opacity: u32,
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
            px(10, dpi),
            ((opacity * 255) / 100) as u8,
            hover_rect,
            &sprites,
        ),
    }
}
