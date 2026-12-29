//! The red dot on the tray icon that says a camera is connected.

/// Draws the dot with a white ring in the top right corner of an RGBA picture.
pub fn red_dot(rgba: &[u8], wide: u32, high: u32) -> Vec<u8> {
    let (mut out, size) = (rgba.to_vec(), wide.min(high) as f32);
    let (x0, y0, dot, ring) = (wide as f32 - size * 0.17, size * 0.17, size * 0.125, size * 0.17);
    for (i, p) in out.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % wide) as f32 + 0.5 - x0, (i as u32 / wide) as f32 + 0.5 - y0);
        let far = x.hypot(y);
        // Soft edges: how much of this point the ring and the dot cover.
        let (white, red) = ((ring - far + 0.5).clamp(0., 1.), (dot - far + 0.5).clamp(0., 1.));
        if white == 0. { continue; }
        for (k, c) in [230., 30., 40.].into_iter().enumerate() { p[k] = ((p[k] as f32 * (1. - white) + 255. * white) * (1. - red) + c * red) as u8; }
        p[3] = p[3].max((white * 255.) as u8);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_the_corner_and_leaves_the_rest() {
        for n in [16u32, 32, 256] {
            let old = [0u8, 90, 200, 255].repeat((n * n) as usize);
            let new = red_dot(&old, n, n);
            let at = |x: f32, y: f32| { let i = ((y * n as f32) as u32 * n + (x * n as f32) as u32) as usize * 4; [new[i], new[i + 1], new[i + 2], new[i + 3]] };
            assert_eq!((new.len(), at(0.83, 0.17), at(0.6, 0.4), at(0.83, 0.83)), (old.len(), [230, 30, 40, 255], [0, 90, 200, 255], [0, 90, 200, 255]), "{n}");
        }
        assert!(red_dot(&[], 0, 0).is_empty());
    }
}
