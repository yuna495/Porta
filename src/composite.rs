//! Premultiplied BGRA composition for UpdateLayeredWindow: only the background fades.
pub struct Sprite<'a> {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
    pub pixels: &'a [u8],
}
fn coverage(x: f32, y: f32, r: [i32; 4], radius: f32) -> f32 {
    if x < r[0] as f32 || y < r[1] as f32 || x >= r[2] as f32 || y >= r[3] as f32 {
        return 0.0;
    }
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
    radius: i32,
    alpha: u8,
    hover: Option<[i32; 4]>,
    sprites: &[Sprite<'_>],
) -> Vec<u8> {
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
                coverage(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    r,
                    (radius * 3 / 5).max(1) as f32,
                )
            });
            let dst = (y * width + x) * 4;
            for (c, (base, selected)) in [(0x27u8, 0x3e), (0x22, 0x34), (0x20, 0x30)]
                .iter()
                .enumerate()
            {
                let color =
                    (*base as f32 + (*selected as f32 - *base as f32) * hover).round() as u32;
                out[dst + c] = ((color * opacity + 127) / 255) as u8;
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
