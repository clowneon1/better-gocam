//! The same change on the processor. Used when the graphics card is switched off or cannot do it, and by
//! tests as the answer the graphics card has to match.
use crate::{Grade, Table};

/// The table again, but from the video's own numbers straight to the finished ones. This saves two
/// conversions for every point. Steps of 4 in brightness and 8 in color, so grey sits exactly on a point.
pub(crate) type Direct = Vec<[f32; 3]>;
const Y: usize = 65;
const C: usize = 33;
pub(crate) fn direct(t: &Table, full: bool) -> Direct {
    let level = |v: f32| if full { v / 255. } else { (v - 16.) / 219. };
    let color = |v: f32| (v - 128.) / if full { 255. } else { 224. };
    (0..C * C * Y).map(|i| {
        let (v, u, y) = (color((i / Y / C * 8) as f32), color((i / Y % C * 8) as f32), level((i % Y * 4) as f32));
        let c = t.at([y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u]);
        let y = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
        [16.5 + 219. * y, 128.5 + 224. * (c[2] - y) / 1.8556, 128.5 + 224. * (c[0] - y) / 1.5748]
    }).collect()
}

/// Changes an NV12 picture. `out_y` and `out_uv` have no gaps between rows and get the 16 to 235 range.
#[allow(clippy::too_many_arguments)]
pub fn grade(g: &Grade, y: &[u8], uv: &[u8], pitch: usize, uv_pitch: usize, (w, h): (usize, usize), full: bool, out_y: &mut [u8], out_uv: &mut [u8]) {
    let t = g.direct(full);
    let rows = (h / 2).div_ceil(4).max(1); // four parts at once
    std::thread::scope(|s| {
        for (part, (oy, ouv)) in out_y.chunks_mut(w * 2 * rows).zip(out_uv.chunks_mut(w * rows)).enumerate() {
            s.spawn(move || {
                for (r, (oy, ouv)) in oy.chunks_mut(w * 2).zip(ouv.chunks_mut(w)).enumerate() {
                    let row = part * rows + r;
                    let line = |l: i64| { let i = l.clamp(0, h as i64 - 1) as usize * pitch; &y[i..i + w] };
                    let l = row as i64 * 2;
                    pair(t, g.sharp * 1.6, [line(l - 1), line(l), line(l + 1), line(l + 2)], &uv[row * uv_pitch..][..w], oy, ouv);
                }
            });
        }
    });
}
/// Two rows of brightness and the row of color they share.
fn pair(t: &Direct, sharp: f32, y: [&[u8]; 4], uv: &[u8], oy: &mut [u8], ouv: &mut [u8]) {
    let w = uv.len();
    let (o0, o1) = oy.split_at_mut(w);
    for x in (0..w - 1).step_by(2) {
        let (u, v) = (uv[x] as usize, uv[x + 1] as usize);
        let (fu, fv) = ((u & 7) as f32 / 8., (v & 7) as f32 / 8.);
        let at = |u: usize, v: usize| { let i = (v * C + u) * Y; &t[i..i + Y] };
        let (u, v) = (u >> 3, v >> 3);
        let near = [(at(u, v), (1. - fu) * (1. - fv)), (at(u + 1, v), fu * (1. - fv)), (at(u, v + 1), (1. - fu) * fv), (at(u + 1, v + 1), fu * fv)];
        let read = |b: f32, k: usize| {
            let p = b.clamp(0., 255.) / 4.;
            let i = p as usize;
            let f = p - i as f32;
            near.iter().map(|(c, part)| (c[i][k] + (c[i + 1][k] - c[i][k]) * f) * part).sum::<f32>()
        };
        let mut sum = 0.;
        for (r, o) in [(1, &mut *o0), (2, &mut *o1)] {
            for x in [x, x + 1] {
                let mut b = y[r][x] as f32;
                sum += b;
                if sharp > 0. { b += (b - (y[r][x.saturating_sub(1)] as f32 + y[r][(x + 1).min(w - 1)] as f32 + y[r - 1][x] as f32 + y[r + 1][x] as f32) / 4.) * sharp; }
                o[x] = read(b, 0) as u8;
            }
        }
        ouv[x] = read(sum / 4., 1) as u8;
        ouv[x + 1] = read(sum / 4., 2) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Look, SIZE};
    fn run(l: Look, y: &[u8], uv: &[u8], w: usize, h: usize, full: bool) -> (Vec<u8>, Vec<u8>) {
        let (mut a, mut b) = (vec![0; w * h], vec![0; w * h / 2]);
        grade(&Grade::new(l.table(SIZE, None), l.sharp), y, uv, w, w, (w, h), full, &mut a, &mut b);
        (a, b)
    }
    #[test]
    fn unchanged_colors_only_change_their_range() {
        let (y, uv) = run(Look::default(), &[128; 64 * 64], &[128; 64 * 32], 64, 64, true);
        assert!(y.iter().all(|v| (125..=127).contains(v)) && uv.iter().all(|v| (127..=129).contains(v)));
        let (y, _) = run(Look::default(), &[60; 64 * 64], &[128; 64 * 32], 64, 64, false);
        assert!(y.iter().all(|v| (59..=61).contains(v)));
    }
    #[test]
    fn black_and_white_removes_color_and_sharpening_makes_edges_stronger() {
        let (_, uv) = run(Look { filter: "mono".into(), ..Default::default() }, &[100; 32 * 34], &[90; 32 * 17], 32, 34, true);
        assert!(uv.iter().all(|v| (127..=129).contains(v)));
        let y: Vec<u8> = (0..64 * 64).map(|i| if i % 64 < 32 { 80 } else { 160 }).collect();
        let (s, _) = run(Look { sharp: 1., ..Default::default() }, &y, &[128; 64 * 32], 64, 64, true);
        assert!(s[31] < s[5] && s[32] > s[60], "{:?}", &s[28..36]);
    }
}
