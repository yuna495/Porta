//! Logical geometry shared by popup layout and DPI regression tests.
use crate::config::LauncherSettings;
pub fn px(value: i32, dpi: u32) -> i32 {
    ((value as i64 * dpi as i64 + 48) / 96) as i32
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Grid {
    pub cell: i32,
    pub pad: i32,
    pub columns: usize,
    pub rows: usize,
    pub width: i32,
    pub height: i32,
    pub icon: i32,
}
impl Grid {
    pub fn insertion(self, x: i32, y: i32, page: usize, count: usize) -> Option<Insertion> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || count == 0 {
            return None;
        }
        let start = page * self.capacity();
        let visible = count.saturating_sub(start).min(self.capacity());
        if visible == 0 {
            return None;
        }
        let row = ((y - self.pad).max(0) / self.cell) as usize;
        let row = row.min(visible.div_ceil(self.columns) - 1);
        let column =
            (((x - self.pad + self.cell / 2).max(0) / self.cell) as usize).min(self.columns);
        let gap = (start + row * self.columns + column).min(count);
        let column = gap - start - row * self.columns;
        Some(Insertion {
            gap,
            x: self.pad + column as i32 * self.cell,
            y: self.pad + row as i32 * self.cell,
            height: self.cell,
        })
    }
    pub fn new(
        s: &LauncherSettings,
        count: usize,
        dpi: u32,
        work_width: i32,
        work_height: i32,
    ) -> Self {
        let cell = px(s.cell_size as i32, dpi).max(1);
        let pad = px(s.padding as i32, dpi);
        let maxcols = ((work_width - 2 * pad) / cell).max(1) as usize;
        let columns = count.max(1).min(s.max_columns as usize).min(maxcols);
        let rows = count
            .max(1)
            .div_ceil(columns)
            .min(6)
            .min(((work_height - 2 * pad) / cell).max(1) as usize);
        Self {
            cell,
            pad,
            columns,
            rows,
            width: columns as i32 * cell + 2 * pad,
            height: rows as i32 * cell + 2 * pad,
            icon: px(s.icon_size as i32, dpi),
        }
    }
    pub fn capacity(self) -> usize {
        self.columns * self.rows
    }
    pub fn hit(self, x: i32, y: i32, page: usize, count: usize) -> Option<usize> {
        let (x, y) = (x - self.pad, y - self.pad);
        if x < 0
            || y < 0
            || x >= self.columns as i32 * self.cell
            || y >= self.rows as i32 * self.cell
        {
            return None;
        }
        let index = page * self.capacity()
            + y as usize / self.cell as usize * self.columns
            + x as usize / self.cell as usize;
        (index < count).then_some(index)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Insertion {
    pub gap: usize,
    pub x: i32,
    pub y: i32,
    pub height: i32,
}
pub fn fit_dimensions(w: usize, h: usize, size: usize) -> (usize, usize) {
    let scale = (size as f64 / w as f64)
        .min(size as f64 / h as f64)
        .min(1.0);
    (
        (w as f64 * scale).round().max(1.0) as usize,
        (h as f64 * scale).round().max(1.0) as usize,
    )
}
#[derive(Clone, Copy, Debug)]
pub struct PreviewTransform {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scene_width: i32,
    pub scene_height: i32,
}
impl PreviewTransform {
    pub fn fit(grid: Grid, w: i32, h: i32, padding: i32) -> Self {
        let scale = ((w - 2 * padding).max(1) as f64 / grid.width.max(1) as f64)
            .min((h - 2 * padding).max(1) as f64 / grid.height.max(1) as f64)
            .min(1.0);
        let size = (grid.width.max(grid.height) as f64 * scale)
            .floor()
            .max(1.0) as usize;
        let (iw, ih) = fit_dimensions(
            grid.width.max(1) as usize,
            grid.height.max(1) as usize,
            size,
        );
        Self {
            x: (w - iw as i32) / 2,
            y: (h - ih as i32) / 2,
            width: iw as i32,
            height: ih as i32,
            scene_width: grid.width,
            scene_height: grid.height,
        }
    }
    pub fn point(self, x: i32, y: i32) -> Option<(i32, i32)> {
        if x < self.x || y < self.y || x >= self.x + self.width || y >= self.y + self.height {
            return None;
        }
        Some((
            (x - self.x) * self.scene_width / self.width,
            (y - self.y) * self.scene_height / self.height,
        ))
    }
    pub fn screen(self, x: i32, y: i32) -> (i32, i32) {
        (
            self.x + x * self.width / self.scene_width.max(1),
            self.y + y * self.height / self.scene_height.max(1),
        )
    }
    pub fn percent(self) -> i32 {
        self.width * 100 / self.scene_width.max(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_and_max_padding_hits_and_insertions_all_pages() {
        for dpi in [96, 120, 144] {
            for padding in [0, 32] {
                let settings = LauncherSettings {
                    padding,
                    ..Default::default()
                };
                let g = Grid::new(&settings, 45, dpi, 320, 240);
                assert_eq!(g.pad, px(padding as i32, dpi));
                assert!(g.width <= 320 && g.height <= 240);
                for index in 0..45 {
                    let local = index % g.capacity();
                    let x = g.pad + (local % g.columns) as i32 * g.cell + g.cell / 2;
                    let y = g.pad + (local / g.columns) as i32 * g.cell + g.cell / 2;
                    assert_eq!(g.hit(x, y, index / g.capacity(), 45), Some(index));
                    assert!(g.insertion(x, y, index / g.capacity(), 45).is_some());
                }
                if padding == 0 {
                    assert_eq!(g.hit(0, 0, 0, 45), Some(0));
                } else {
                    assert_eq!(g.hit(0, 0, 0, 45), None);
                }
            }
        }
    }
    #[test]
    fn dpi_100_125_150() {
        for (dpi, icon, cell, pad) in [(96, 32, 48, 8), (120, 40, 60, 10), (144, 48, 72, 12)] {
            let g = Grid::new(&LauncherSettings::default(), 7, dpi, 1920, 1080);
            assert_eq!(
                (g.icon, g.cell, g.pad, g.columns, g.rows),
                (icon, cell, pad, 6, 2)
            );
            assert_eq!(g.hit(pad + 1, pad + 1, 0, 7), Some(0));
            assert_eq!(g.hit(pad + 6 * cell, pad, 0, 7), None);
        }
    }
    #[test]
    fn narrow_monitor_and_pages() {
        let g = Grid::new(&LauncherSettings::default(), 100, 144, 320, 240);
        assert!(g.width <= 320 && g.height <= 240);
        assert_eq!(g.hit(g.pad, g.pad, 1, 100), Some(g.capacity()));
    }
    #[test]
    fn insertion_rows_pages_and_outside() {
        let g = Grid::new(&LauncherSettings::default(), 40, 96, 1920, 1080);
        assert_eq!(
            g.insertion(g.pad + g.cell / 2 + 1, g.pad, 0, 40)
                .unwrap()
                .gap,
            1
        );
        assert_eq!(g.insertion(g.pad, g.pad + g.cell, 0, 40).unwrap().gap, 6);
        assert_eq!(
            g.insertion(g.width - 1, g.height - 1, 1, 40).unwrap().gap,
            40
        );
        assert!(g.insertion(-1, 0, 0, 40).is_none());
    }
    #[test]
    fn preview_scaling_uses_the_same_grid() {
        for dpi in [96, 120, 144] {
            let g = Grid::new(&LauncherSettings::default(), 80, dpi, 1920, 1080);
            let t = PreviewTransform::fit(g, 400, 120, 8);
            assert!(t.width <= 384 && t.height <= 104);
            let (x, y) = t.screen(g.pad + g.cell / 2, g.pad + g.cell / 2);
            let (sx, sy) = t.point(x, y).unwrap();
            assert_eq!(g.hit(sx, sy, 0, 80), Some(0));
            assert!(t.point(-1, 0).is_none());
        }
    }
}
