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
    pub fn new(
        s: &LauncherSettings,
        count: usize,
        dpi: u32,
        work_width: i32,
        work_height: i32,
    ) -> Self {
        let cell = px(s.cell_size as i32, dpi).max(1);
        let pad = px(8, dpi);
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
#[cfg(test)]
mod tests {
    use super::*;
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
}
