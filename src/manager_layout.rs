//! Vertical management layout in logical pixels, shared by placement and painting.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
}
pub struct ManagerLayout {
    pub editor: Rect,
    pub launcher: Rect,
    pub canvas: Rect,
    pub icon: Rect,
    pub content_height: i32,
    pub controls: Vec<(usize, Rect, bool)>,
    pub frames: Vec<Rect>,
}
impl ManagerLayout {
    pub fn new(w: i32, h: i32, advanced: bool, selected: bool) -> Self {
        let inner = w - 64;
        let half = (inner - 12) / 2;
        let canvas = Rect::new(
            32,
            132,
            inner,
            (h - if selected { 520 } else { 372 }).clamp(184, 360),
        );
        let bottom = canvas.y + canvas.h;
        let settings = bottom + 68;
        let launcher_bottom = settings + 60;
        let e = launcher_bottom + 12;
        let action = e + if advanced { 292 } else { 190 };
        let editor_bottom = if selected { action + 42 } else { e + 84 };
        let mut controls = vec![
            (107, Rect::new(w - 224, 14, 208, 32), true),
            (151, Rect::new(w - 368, 14, 132, 32), true),
            (350, Rect::new(24, 48, w - 48, 18), true),
            (101, Rect::new(w - 404, 84, 116, 32), false),
            (108, Rect::new(w - 280, 84, 116, 32), false),
            (102, Rect::new(w - 156, 84, 124, 32), false),
            (160, canvas, false),
            (156, Rect::new(32, bottom + 8, 180, 28), false),
            (351, Rect::new(w - 260, bottom + 13, 136, 18), false),
            (154, Rect::new(w - 116, bottom + 8, 32, 28), false),
            (155, Rect::new(w - 76, bottom + 8, 44, 28), false),
            (150, Rect::new(w - 114, settings, 82, 30), false),
            (300, Rect::new(90, e + 12, inner - 58, 18), false),
            (120, Rect::new(98, e + 39, inner - 74, 20), false),
            (301, Rect::new(32, e + 72, inner, 18), false),
            (121, Rect::new(40, e + 99, inner - 16, 20), false),
            (302, Rect::new(32, e + 130, half, 18), false),
            (122, Rect::new(40, e + 157, half - 16, 20), false),
            (303, Rect::new(44 + half, e + 130, half, 18), false),
            (123, Rect::new(52 + half, e + 157, half - 16, 20), false),
            (109, Rect::new(32, e + 190, 128, 30), false),
            (103, Rect::new(w - 184, action, 72, 30), false),
            (104, Rect::new(w - 104, action, 72, 30), false),
            (304, Rect::new(32, e + 230, inner - 84, 18), false),
            (124, Rect::new(40, e + 257, inner - 100, 20), false),
            (305, Rect::new(w - 100, e + 230, 68, 18), false),
            (125, Rect::new(w - 92, e + 257, 52, 20), false),
        ];
        let mut frames = vec![
            Rect::new(90, e + 32, inner - 58, 30),
            Rect::new(32, e + 92, inner, 30),
            Rect::new(32, e + 150, half, 30),
            Rect::new(44 + half, e + 150, half, 30),
        ];
        if advanced {
            frames.push(Rect::new(32, e + 250, inner - 84, 30));
            frames.push(Rect::new(w - 100, e + 250, 68, 30));
        }
        let group = (inner - 94) / 4;
        for i in 0..4 {
            let x = 32 + i * group;
            controls.push((
                310 + i as usize,
                Rect::new(x, bottom + 46, group - 8, 18),
                false,
            ));
            controls.push((
                140 + i as usize,
                Rect::new(x + 32, settings + 7, group - 64, 20),
                false,
            ));
            controls.push((170 + 2 * i as usize, Rect::new(x, settings, 22, 30), false));
            controls.push((
                171 + 2 * i as usize,
                Rect::new(x + group - 26, settings, 22, 30),
                false,
            ));
            frames.push(Rect::new(x + 26, settings, group - 56, 30));
        }
        Self {
            editor: Rect::new(16, e, w - 32, editor_bottom - e),
            launcher: Rect::new(16, 72, w - 32, launcher_bottom - 72),
            canvas,
            icon: Rect::new(32, e + 18, 40, 40),
            content_height: editor_bottom + 12,
            controls,
            frames,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_vertical_layout() {
        for w in [567, 584, 624, 684, 1000] {
            for h in [481, 761, 961] {
                for advanced in [false, true] {
                    let m = ManagerLayout::new(w, h, advanced, true);
                    assert!(m.launcher.y + m.launcher.h < m.editor.y);
                    assert!((184..=360).contains(&m.canvas.h));
                    for (_, r, _) in &m.controls {
                        assert!(r.w > 0 && r.x >= 0 && r.x + r.w <= w);
                    }
                    let get = |id| m.controls.iter().find(|c| c.0 == id).unwrap().1;
                    assert!(get(151).x + get(151).w < get(107).x);
                    assert!(get(177).x + get(177).w < get(150).x);
                }
            }
        }
    }
    #[test]
    fn empty_details_are_compact() {
        let m = ManagerLayout::new(624, 761, false, false);
        assert_eq!(m.editor.h, 84);
        assert!(!m.controls.iter().any(|c| [105, 106, 110].contains(&c.0)));
    }
}
