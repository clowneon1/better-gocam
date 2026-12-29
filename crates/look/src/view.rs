//! Zoom, position, rotation and mirror. All of it is one small set of numbers that says where each point of the
//! shown picture comes from, so it costs the graphics card nothing extra on top of the colors.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct View {
    /// 1 to 4.
    pub zoom: f32,
    /// What to show when there is room to move, as seen on the screen: -1 is left or top, 1 is right or bottom.
    pub x: f32, pub y: f32,
    /// Straightens a crooked picture: -15 to 15 degrees, clockwise.
    pub tilt: f32,
    /// Quarter turns clockwise, 0 to 3.
    pub turn: i32,
    pub mirror: bool,
}
impl Default for View { fn default() -> Self { Self { zoom: 1., x: 0., y: 0., tilt: 0., turn: 0, mirror: false } } }

/// Where a point comes from: `x = p[0] * u + p[1] * v + p[2]`, `y = p[3] * u + p[4] * v + p[5]`. All run from 0 to 1.
pub type Place = [f32; 6];
pub const WHOLE: Place = [1., 0., 0., 0., 1., 0.];
/// The webcam picture is always 16:9.
const SHAPE: f32 = 16. / 9.;

impl View {
    pub fn clean(self) -> Self {
        let fit = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        Self { zoom: fit(self.zoom, 1., 4., 1.), x: fit(self.x, -1., 1., 0.), y: fit(self.y, -1., 1., 0.), tilt: fit(self.tilt, -15., 15., 0.), turn: self.turn.rem_euclid(4), mirror: self.mirror }
    }
    /// Always fills the whole frame: a turned picture is enlarged just enough to leave no empty corners.
    pub fn place(&self) -> Place {
        let (qs, qc) = [(0., 1.), (1., 0.), (0., -1.), (-1., 0.)][self.turn.rem_euclid(4) as usize];
        let (ts, tc) = self.tilt.to_radians().sin_cos();
        let (s, c) = (qs * tc + qc * ts, qc * tc - qs * ts);
        let k = self.zoom * (c.abs() + s.abs() * SHAPE);
        let m = if self.mirror { -1. } else { 1. };
        let (a, b, d, e) = (c * m / k, s / SHAPE / k, -s * m * SHAPE / k, c / k);
        let room = |p: f32, q: f32| (0.5 - (p.abs() + q.abs()) / 2.).max(0.);
        let x = 0.5 + (qc * m * self.x + qs * self.y) * room(a, b);
        let y = 0.5 + (-qs * m * self.x + qc * self.y) * room(d, e);
        [a, b, x - (a + b) / 2., d, e, y - (d + e) / 2.]
    }
}

/// One step from the current place towards the wanted one, for a smooth zoom. A quarter turn or a mirror happens at once.
pub fn glide(now: Place, to: Place) -> Place {
    let turned = |p: Place| [p[0], p[3] / SHAPE];
    let (n, t) = (turned(now), turned(to));
    let same_way = n[0] * t[0] + n[1] * t[1] > 0.8 * n[0].hypot(n[1]) * t[0].hypot(t[1]);
    let same_side = (now[0] * now[4] - now[1] * now[3]) * (to[0] * to[4] - to[1] * to[3]) > 0.;
    if !same_way || !same_side || now.iter().zip(to).all(|(a, b)| (a - b).abs() < 0.0005) { return to; }
    std::array::from_fn(|i| now[i] + (to[i] - now[i]) * 0.35)
}

/// Moves an NV12 picture on the processor. The results have no gaps between rows.
#[allow(clippy::too_many_arguments)]
pub fn move_nv12(p: Place, y: &[u8], uv: &[u8], pitch: usize, uv_pitch: usize, (w, h): (usize, usize), out_y: &mut [u8], out_uv: &mut [u8]) {
    let rows = (h / 2).div_ceil(4).max(1);
    std::thread::scope(|s| {
        for (part, (oy, ouv)) in out_y.chunks_mut(w * 2 * rows).zip(out_uv.chunks_mut(w * rows)).enumerate() {
            s.spawn(move || {
                plane::<1>(p, y, pitch, (w, h), part * rows * 2, oy);
                plane::<2>(p, uv, uv_pitch, (w / 2, h / 2), part * rows, ouv);
            });
        }
    });
}
/// `N` numbers for each point, blended from the four nearest ones.
fn plane<const N: usize>(p: Place, from: &[u8], pitch: usize, (w, h): (usize, usize), first: usize, out: &mut [u8]) {
    let one = 65536.;
    let (dx, dy) = ((p[0] * one) as i32, (p[3] * h as f32 / w as f32 * one) as i32);
    for (r, row) in out.chunks_mut(w * N).enumerate() {
        let v = ((first + r) as f32 + 0.5) / h as f32;
        let u = 0.5 / w as f32;
        let mut x = (((p[0] * u + p[1] * v + p[2]) * w as f32 - 0.5) * one) as i32;
        let mut y = (((p[3] * u + p[4] * v + p[5]) * h as f32 - 0.5) * one) as i32;
        for o in row.chunks_exact_mut(N) {
            let (cx, cy) = (x.clamp(0, (w as i32 - 1) << 16), y.clamp(0, (h as i32 - 1) << 16));
            let (ix, iy, fx, fy) = ((cx >> 16) as usize, (cy >> 16) as usize, (cx >> 8) & 255, (cy >> 8) & 255);
            let (right, below) = ((ix + 1).min(w - 1), (iy + 1).min(h - 1));
            for (k, o) in o.iter_mut().enumerate() {
                let at = |x: usize, y: usize| from[y * pitch + x * N + k] as i32;
                let (t, b) = (at(ix, iy) * (256 - fx) + at(right, iy) * fx, at(ix, below) * (256 - fx) + at(right, below) * fx);
                *o = ((t * (256 - fy) + b * fy + 32768) >> 16) as u8;
            }
            x += dx;
            y += dy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(p: Place, u: f32, v: f32) -> (f32, f32) { (p[0] * u + p[1] * v + p[2], p[3] * u + p[4] * v + p[5]) }
    fn close(a: (f32, f32), b: (f32, f32)) -> bool { (a.0 - b.0).abs() < 0.002 && (a.1 - b.1).abs() < 0.002 }

    #[test]
    fn every_control_moves_the_picture_the_way_it_says() {
        let v = View::default();
        assert_eq!(v.place(), WHOLE);
        assert!(close(at(View { mirror: true, ..v }.place(), 0., 0.), (1., 0.)));
        assert!(close(at(View { turn: 2, ..v }.place(), 0., 0.), (1., 1.)));
        let z = View { zoom: 2., ..v };
        assert!(close(at(z.place(), 0., 0.), (0.25, 0.25)) && close(at(View { x: 1., y: -1., ..z }.place(), 1., 0.), (1., 0.)));
        // On the screen, right stays right, also when mirrored or upside down.
        assert!(close(at(View { x: 1., mirror: true, ..z }.place(), 1., 0.5), (0., 0.5)));
        assert!(close(at(View { x: 1., turn: 2, ..z }.place(), 1., 0.5), (0., 0.5)));
        // A quarter turn clockwise: the left edge of the camera's picture is now on top.
        let q = View { turn: 1, y: -1., ..v }.place();
        assert!(close(at(q, 0.5, 0.), (0., 0.5)), "{:?}", at(q, 0.5, 0.));
    }
    #[test]
    fn never_shows_anything_outside_the_picture() {
        for turn in 0..4 { for tilt in [-15., -3., 0., 8.] { for zoom in [1., 1.7, 4.] { for (x, y) in [(-1., -1.), (1., 0.), (0.4, 1.)] { for mirror in [false, true] {
            let v = View { zoom, x, y, tilt, turn, mirror };
            for (a, b) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                let (sx, sy) = at(v.place(), a, b);
                assert!((-0.001..=1.001).contains(&sx) && (-0.001..=1.001).contains(&sy), "{v:?} shows {sx} {sy}");
            }
        } } } } }
    }
    #[test]
    fn cleans_nonsense() {
        assert_eq!(View { zoom: f32::NAN, x: 9., y: -9., tilt: 90., turn: -1, mirror: true }.clean(), View { zoom: 1., x: 1., y: -1., tilt: 15., turn: 3, mirror: true });
    }
    #[test]
    fn zooms_smoothly_but_mirrors_at_once() {
        let (a, b) = (WHOLE, View { zoom: 3., ..Default::default() }.place());
        let one = glide(a, b);
        assert!(one[0] < a[0] && one[0] > b[0]);
        let (mut p, mut n) = (a, 0);
        while p != b { p = glide(p, b); n += 1; }
        assert!((8..30).contains(&n), "{n} pictures");
        for v in [View { mirror: true, ..Default::default() }, View { turn: 1, ..Default::default() }, View { turn: 2, ..Default::default() }] { assert_eq!(glide(a, v.place()), v.place()); }
    }
    #[test]
    fn moves_the_picture_itself() {
        let (w, h) = (64, 36);
        let y: Vec<u8> = (0..w * h).map(|i| if i % w < 32 { 40 } else { 200 }).collect();
        let uv: Vec<u8> = (0..w * h / 2).map(|i| if i % 2 == 0 { 90 } else { 170 }).collect();
        let run = |v: View| { let (mut a, mut b) = (vec![0; w * h], vec![0; w * h / 2]); move_nv12(v.place(), &y, &uv, w, w, (w, h), &mut a, &mut b); (a, b) };
        assert_eq!(run(View::default()), (y.clone(), uv.clone()));
        let (m, c) = run(View { mirror: true, ..Default::default() });
        assert!(m[5] == 200 && m[60] == 40 && c == uv);
        let (t, _) = run(View { turn: 1, ..Default::default() });
        assert!(t[w * 2 + 30] == 40 && t[w * 33 + 30] == 200, "left is now on top");
    }
}
