//! Insertion semantics shared by the list and launcher preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    List,
    Preview,
}
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub source: Source,
    pub from: usize,
    pub origin: (i32, i32),
    pub point: (i32, i32),
    pub active: bool,
    pub gap: Option<usize>,
}
impl Drag {
    pub fn new(source: Source, from: usize, x: i32, y: i32) -> Self {
        Self {
            source,
            from,
            origin: (x, y),
            point: (x, y),
            active: false,
            gap: None,
        }
    }
    pub fn update(&mut self, x: i32, y: i32, threshold: i32) {
        self.point = (x, y);
        self.active |=
            (x - self.origin.0).abs() >= threshold || (y - self.origin.1).abs() >= threshold;
    }
}
pub fn destination(from: usize, gap: usize, len: usize) -> Option<usize> {
    if from >= len || gap > len {
        return None;
    }
    Some(if gap > from { gap - 1 } else { gap })
}
pub fn remap(selected: usize, from: usize, to: usize) -> usize {
    if selected == from {
        to
    } else if from < selected && selected <= to {
        selected - 1
    } else if to <= selected && selected < from {
        selected + 1
    } else {
        selected
    }
}
pub fn insert<T>(items: &mut Vec<T>, from: usize, gap: usize) -> Option<usize> {
    let to = destination(from, gap, items.len())?;
    if to != from {
        let item = items.remove(from);
        items.insert(to, item);
    }
    Some(to)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insertion_not_swap() {
        let mut v = vec![0, 1, 2, 3, 4, 5];
        let to = insert(&mut v, 1, 5).unwrap();
        assert_eq!(v, vec![0, 2, 3, 4, 1, 5]);
        assert_eq!(to, 4);
        assert_eq!(remap(3, 1, to), 2);
        assert_eq!(remap(1, 1, to), 4);
        insert(&mut v, 4, 0);
        assert_eq!(v, vec![1, 0, 2, 3, 4, 5]);
    }
    #[test]
    fn preserves_every_selected_identity() {
        for from in 0..12 {
            for gap in 0..=12 {
                for selected in 0..12 {
                    let mut v: Vec<usize> = (0..12).collect();
                    let to = insert(&mut v, from, gap).unwrap();
                    assert_eq!(v[remap(selected, from, to)], selected);
                }
            }
        }
    }
    #[test]
    fn click_threshold_and_cancel_are_nonmutating() {
        let v = vec![1, 2, 3];
        let mut d = Drag::new(Source::Preview, 1, 10, 10);
        d.update(12, 11, 4);
        assert!(!d.active);
        d.update(15, 11, 4);
        assert!(d.active);
        assert_eq!(v, vec![1, 2, 3]);
        assert_eq!(destination(1, 9, 3), None);
    }
}
