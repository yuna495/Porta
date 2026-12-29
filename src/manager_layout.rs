//! Compact logical layout, shared by positioning and parent painting.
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
    pub fn new(w: i32, h: i32, advanced: bool) -> Self {
        let inner = (w - 280).max(320);
        let half = (inner - 12) / 2;
        let action = if advanced { 354 } else { 256 };
        let editor_bottom = action + 42;
        let launcher_top = editor_bottom + 12;
        let preview_top = launcher_top + 36;
        let preview_h = (h - preview_top - 116).clamp(88, 164);
        let bottom = preview_top + preview_h;
        let settings = bottom + 26;
        let mut controls = vec![
            (107, Rect::new(w - 224, 14, 208, 32), true),
            (151, Rect::new(w - 368, 14, 132, 32), true),
            (350, Rect::new(264, 46, w - 280, 16), true),
            (110, Rect::new(24, 112, 200, (h - 286).max(90)), true),
            (101, Rect::new(28, h - 164, 94, 30), true),
            (108, Rect::new(130, h - 164, 90, 30), true),
            (105, Rect::new(28, h - 60, 42, 30), true),
            (106, Rect::new(78, h - 60, 42, 30), true),
            (300, Rect::new(318, 78, inner - 54, 18), false),
            (120, Rect::new(326, 105, inner - 70, 20), false),
            (301, Rect::new(264, 140, inner, 18), false),
            (121, Rect::new(272, 167, inner - 16, 20), false),
            (302, Rect::new(264, 198, half, 18), false),
            (122, Rect::new(272, 225, half - 16, 20), false),
            (303, Rect::new(276 + half, 198, half, 18), false),
            (123, Rect::new(284 + half, 225, half - 16, 20), false),
            (109, Rect::new(264, 256, 128, 30), false),
            (102, Rect::new(400, action, 128, 30), false),
            (103, Rect::new(w - 178, action, 72, 30), false),
            (104, Rect::new(w - 98, action, 72, 30), false),
            (304, Rect::new(264, 292, inner - 84, 18), false),
            (124, Rect::new(272, 319, inner - 100, 20), false),
            (305, Rect::new(w - 94, 292, 68, 18), false),
            (125, Rect::new(w - 86, 319, 52, 20), false),
            (154, Rect::new(w - 96, launcher_top + 6, 28, 26), false),
            (155, Rect::new(w - 60, launcher_top + 6, 28, 26), false),
            (351, Rect::new(w - 226, launcher_top + 10, 122, 18), false),
            (160, Rect::new(264, preview_top, inner, preview_h), false),
            (150, Rect::new(w - 108, settings, 82, 30), false),
        ];
        let mut frames = vec![
            Rect::new(318, 98, inner - 54, 30),
            Rect::new(264, 160, inner, 30),
            Rect::new(264, 218, half, 30),
            Rect::new(276 + half, 218, half, 30),
        ];
        if advanced {
            frames.push(Rect::new(264, 312, inner - 84, 30));
            frames.push(Rect::new(w - 94, 312, 68, 30));
        }
        let group = (inner - 94) / 4;
        for i in 0..4 {
            let x = 264 + i * group;
            controls.push((
                310 + i as usize,
                Rect::new(x, bottom + 8, group - 8, 18),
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
            editor: Rect::new(248, 68, w - 264, editor_bottom - 68),
            launcher: Rect::new(248, launcher_top, w - 264, bottom + 88 - launcher_top),
            canvas: Rect::new(264, preview_top, inner, preview_h),
            icon: Rect::new(264, 86, 40, 40),
            content_height: bottom + 100,
            controls,
            frames,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_800_600_client() {
        let m = ManagerLayout::new(784, 561, false);
        assert!(m.content_height <= 561);
        for (_, r, _) in &m.controls {
            assert!(r.w > 0 && r.x >= 0 && r.x + r.w <= 784);
        }
        let advanced = ManagerLayout::new(784, 561, true);
        assert!(advanced.content_height > 561);
        assert!(advanced.editor.y + advanced.editor.h < advanced.launcher.y);
    }
    #[test]
    fn settings_and_actions_do_not_overlap() {
        for w in [760, 784, 900, 1200] {
            for advanced in [false, true] {
                let m = ManagerLayout::new(w, 561, advanced);
                let get = |id| m.controls.iter().find(|c| c.0 == id).unwrap().1;
                assert!(get(102).x + get(102).w <= get(103).x);
                assert!(get(151).x + get(151).w < get(107).x);
                assert!(get(177).x + get(177).w < get(150).x);
                assert!(m.canvas.h <= 164);
            }
        }
    }
}
