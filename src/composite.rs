//! Premultiplied BGRA composition for UpdateLayeredWindow: only the background fades.
pub struct Sprite<'a> {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
    pub pixels: &'a [u8],
}
#[derive(Clone, Copy)]
pub struct Style {
    pub radius: i32,
    pub alpha: u8,
    pub background: u32,
    pub hover_color: u32,
    pub hover_radius: i32,
    pub border: Option<(u32, i32)>,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            radius: 10,
            alpha: 244,
            background: 0x202227,
            hover_color: 0x30343e,
            hover_radius: 6,
            border: None,
        }
    }
}
fn coverage(x: f32, y: f32, r: [i32; 4], radius: f32) -> f32 {
    if x < r[0] as f32 || y < r[1] as f32 || x >= r[2] as f32 || y >= r[3] as f32 {
        return 0.0;
    }
    let radius = radius
        .max(0.0)
        .min((r[2] - r[0]).max(0) as f32 / 2.0)
        .min((r[3] - r[1]).max(0) as f32 / 2.0);
    let cx = x.clamp(r[0] as f32 + radius, r[2] as f32 - radius);
    let cy = y.clamp(r[1] as f32 + radius, r[3] as f32 - radius);
    if cx == x || cy == y {
        return 1.0;
    }
    (radius + 0.5 - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()).clamp(0.0, 1.0)
}
pub fn compose(
    width: usize,
    height: usize,
    style: &Style,
    hover: Option<[i32; 4]>,
    sprites: &[Sprite<'_>],
) -> Vec<u8> {
    let radius = style.radius;
    let alpha = style.alpha;
    let mut out = vec![0; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let opacity = (alpha as f32
                * coverage(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    [0, 0, width as i32, height as i32],
                    radius as f32,
                ))
            .round() as u32;
            let hover = hover.map_or(0.0, |r| {
                coverage(x as f32 + 0.5, y as f32 + 0.5, r, style.hover_radius as f32)
            });
            let dst = (y * width + x) * 4;
            let border = style.border.map_or(0.0, |(_, thickness)| {
                let outer = coverage(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    [0, 0, width as i32, height as i32],
                    radius as f32,
                );
                let inner = coverage(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    [
                        thickness,
                        thickness,
                        width as i32 - thickness,
                        height as i32 - thickness,
                    ],
                    (radius - thickness).max(0) as f32,
                );
                if outer > 0.0 {
                    ((outer - inner) / outer).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            });
            for (c, shift) in [0, 8, 16].iter().enumerate() {
                let base = ((style.background >> shift) & 255) as f32;
                let selected = ((style.hover_color >> shift) & 255) as f32;
                let mut color = (base + (selected - base) * hover).round();
                if let Some((rgb, _)) = style.border {
                    let edge = ((rgb >> shift) & 255) as f32;
                    color = (color + (edge - color) * border).round();
                }
                out[dst + c] = ((color as u32 * opacity + 127) / 255) as u8;
            }
            out[dst + 3] = opacity as u8;
        }
    }
    for sprite in sprites {
        for sy in 0..sprite.height {
            let y = sprite.y + sy as i32;
            if y < 0 || y >= height as i32 {
                continue;
            }
            for sx in 0..sprite.width {
                let x = sprite.x + sx as i32;
                if x < 0 || x >= width as i32 {
                    continue;
                }
                let src = (sy * sprite.width + sx) * 4;
                let dst = (y as usize * width + x as usize) * 4;
                let inv = 255 - sprite.pixels[src + 3] as u32;
                for c in 0..4 {
                    out[dst + c] = (sprite.pixels[src + c] as u32
                        + (out[dst + c] as u32 * inv + 127) / 255)
                        .min(255) as u8;
                }
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v014_default_pixel_fingerprints() {
        // Recorded from the original v0.1.4 compositor before changing its implementation.
        let expected = [
            13983440425011600242u64,
            14582324852591245540,
            9491112091226426819,
            5485884607969173629,
            16995230469629396674,
            7246473167324740300,
            1432064808201627291,
            5434800333824402381,
            5085898627588845530,
            12985135936420118956,
            18183523999787007475,
            16966249530610799457,
        ];
        let mut case = 0;
        for dpi in [96, 120, 144] {
            let px = |n: i32| (n * dpi + 48) / 96;
            let c = px(48);
            let p = px(8);
            #[cfg(not(windows))]
            let radius = px(10);
            for alpha in [102, 244] {
                for hovered in [false, true] {
                    let inset = (c / 16).max(2);
                    let hover =
                        hovered.then_some([p + inset, p + inset, p + c - inset, p + c - inset]);
                    let pixel = [20, 80, 160, 255, 0, 0, 64, 128, 0, 0, 0, 0, 8, 16, 24, 255];
                    #[cfg(windows)]
                    let style = crate::scene::style(
                        &crate::config::LauncherSettings {
                            opacity: if alpha == 102 { 40 } else { 96 },
                            ..Default::default()
                        },
                        dpi as u32,
                    );
                    #[cfg(not(windows))]
                    let style = Style {
                        radius,
                        alpha,
                        hover_radius: (radius * 3 / 5).max(1),
                        ..Default::default()
                    };
                    let bytes = super::compose(
                        (3 * c + 2 * p) as usize,
                        (2 * c + 2 * p) as usize,
                        &style,
                        hover,
                        &[Sprite {
                            x: p + c / 2,
                            y: p + c / 2,
                            width: 2,
                            height: 2,
                            pixels: &pixel,
                        }],
                    );
                    let hash = bytes.iter().fold(14695981039346656037u64, |h, b| {
                        (h ^ *b as u64).wrapping_mul(1099511628211)
                    });
                    assert_eq!(hash, expected[case]);
                    case += 1;
                }
            }
        }
    }
    #[test]
    fn arbitrary_colors_rectangles_hover_and_border() {
        let style = Style {
            radius: 0,
            alpha: 255,
            background: 0x123456,
            hover_color: 0xABCD01,
            hover_radius: 0,
            border: Some((0xFF0000, 1)),
        };
        let bytes = super::compose(8, 8, &style, Some([2, 2, 6, 6]), &[]);
        let at = |x: usize, y: usize| &bytes[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4];
        assert_eq!(at(0, 0), [0, 0, 255, 255]);
        assert_eq!(at(1, 1), [0x56, 0x34, 0x12, 255]);
        assert_eq!(at(2, 2), [1, 0xCD, 0xAB, 255]);
        assert_eq!(at(6, 6), [0x56, 0x34, 0x12, 255]);
        let faded = Style {
            radius: 32,
            alpha: 102,
            hover_radius: 24,
            ..style
        };
        let bytes = super::compose(
            5,
            3,
            &faded,
            Some([0, 0, 5, 3]),
            &[Sprite {
                x: 2,
                y: 1,
                width: 1,
                height: 1,
                pixels: &[7, 8, 9, 255],
            }],
        );
        assert_eq!(&bytes[(5 + 2) * 4..(5 + 2) * 4 + 4], [7, 8, 9, 255]);
        assert!(bytes
            .chunks_exact(4)
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
    }
    fn compose(
        w: usize,
        h: usize,
        r: i32,
        a: u8,
        hover: Option<[i32; 4]>,
        sprites: &[Sprite<'_>],
    ) -> Vec<u8> {
        super::compose(
            w,
            h,
            &Style {
                radius: r,
                alpha: a,
                hover_radius: (r * 3 / 5).max(1),
                ..Default::default()
            },
            hover,
            sprites,
        )
    }
    #[test]
    fn background_opacity_preserves_opaque_icon() {
        let pixel = [20, 80, 160, 255];
        let s = Sprite {
            x: 8,
            y: 8,
            width: 1,
            height: 1,
            pixels: &pixel,
        };
        let out = compose(24, 24, 6, 102, None, &[s]);
        assert_eq!(&out[(8 * 24 + 8) * 4..(8 * 24 + 8) * 4 + 4], &pixel);
        assert_eq!(out[(12 * 24 + 12) * 4 + 3], 102);
        assert_eq!(out[3], 0);
    }
    #[test]
    fn translucent_icon_over_translucent_background() {
        let pixel = [0, 0, 64, 128];
        let out = compose(
            24,
            24,
            4,
            128,
            None,
            &[Sprite {
                x: 12,
                y: 12,
                width: 1,
                height: 1,
                pixels: &pixel,
            }],
        );
        assert_eq!(out[(12 * 24 + 12) * 4 + 3], 192);
        assert!(out[(12 * 24 + 12) * 4 + 2] > 64);
    }
}
