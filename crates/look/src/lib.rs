//! What the user did to the picture: color, grading and a filter. All of it becomes one color table, so
//! the graphics card does the same small amount of work however much is changed. The window and the
//! picture for other apps use the same table, so they always match.

mod cube;
mod nv12;
mod view;
pub use cube::parse as parse_cube;
pub use nv12::grade as grade_nv12;
pub use view::{glide, move_nv12, Place, View, WHOLE};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Table size used for the live picture.
pub const SIZE: usize = 33;
/// Built-in filters: the name used in files, and the name people see.
pub const FILTERS: [(&str, &str); 12] = [
    ("none", "None"), ("natural", "Natural"), ("portrait", "Soft portrait"), ("daylight", "Clean daylight"), ("golden", "Golden hour"), ("muted", "Soft film"),
    ("warm-film", "Warm film"), ("teal-orange", "Teal and orange"), ("crisp", "Crisp"), ("cool-night", "Cool night"), ("grayscale", "Grayscale"), ("mono", "Black and white"),
];

/// Every value runs from -1 to 1 with 0 as unchanged, except where noted.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Look {
    pub exp: f32, pub con: f32, pub hi: f32, pub sh: f32,
    pub warm: f32, pub tint: f32, pub sat: f32,
    /// 0 to 1.
    pub sharp: f32,
    /// Shadows, midtones and highlights: position on the color wheel, then brightness.
    pub w: [[f32; 3]; 3],
    /// Height of the curve at a quarter, a half and three quarters.
    pub c: [f32; 3],
    /// One of [`FILTERS`], or the name of the user's own filter after "file:".
    pub filter: String,
    /// Strength of the filter, 0 to 1.
    pub mix: f32,
}
impl Default for Look {
    fn default() -> Self { Self { exp: 0., con: 0., hi: 0., sh: 0., warm: 0., tint: 0., sat: 0., sharp: 0., w: [[0.; 3]; 3], c: [0.25, 0.5, 0.75], filter: "none".into(), mix: 1. } }
}

type Rgb = [f32; 3];
fn luma(c: Rgb) -> f32 { c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722 }
fn step(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) }
fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }

impl Look {
    /// Brings values from outside into range. Nonsense becomes "unchanged".
    pub fn clean(mut self) -> Self {
        let one = |v: &mut f32, lo: f32, or: f32| *v = if v.is_finite() { v.clamp(lo, 1.) } else { or };
        for v in [&mut self.exp, &mut self.con, &mut self.hi, &mut self.sh, &mut self.warm, &mut self.tint, &mut self.sat] { one(v, -1., 0.); }
        one(&mut self.sharp, 0., 0.);
        one(&mut self.mix, 0., 1.);
        for v in self.w.iter_mut().flatten() { one(v, -1., 0.); }
        for (v, or) in self.c.iter_mut().zip([0.25, 0.5, 0.75]) { one(v, 0., or); }
        self
    }
    /// True when the colors stay as the camera sent them. Sharpening is separate.
    pub fn plain(&self) -> bool {
        let same = Self { sharp: self.sharp, mix: self.mix, filter: self.filter.clone(), ..Default::default() };
        *self == same && (self.filter == "none" || self.mix == 0.)
    }

    /// The table for this look. `own` is the user's filter, when one is chosen.
    pub fn table(&self, n: usize, own: Option<&Table>) -> Table {
        let gain = (self.exp * 1.6).exp2();
        let white = [gain * (1. + self.warm * 0.32), gain * (1. - self.tint * 0.14), gain * (1. - self.warm * 0.36)];
        let wheels = self.w.map(wheel);
        Table::make(n, |c| {
            let mut c: Rgb = std::array::from_fn(|i| c[i] * white[i]);
            let y = luma(c);
            let (lift, top) = (self.sh * 0.512 * (1. - step(0., 0.55, y)), self.hi * 0.35 * step(0.4, 1., y));
            c = c.map(|v| { let v = v + v * lift; v + top * if self.hi > 0. { 1. } else { v } });
            c = c.map(|v| (v - 0.42) * (1. + self.con * 0.7) + 0.42);
            let y = luma(c).clamp(0., 1.);
            let part = [1. - step(0., 0.5, y), 1. - (y - 0.5).abs() * 2., step(0.45, 1., y)];
            for (w, p) in wheels.iter().zip(part) { for i in 0..3 { c[i] += w[i] * p; } }
            let y = luma(c);
            c = blend([y; 3], c, 1. + self.sat).map(|v| self.curve(v.clamp(0., 1.)));
            blend(c, own.map_or_else(|| film(&self.filter, c), |t| t.at(c)), self.mix).map(|v| v.clamp(0., 1.))
        })
    }
    /// A smooth line through the three points.
    fn curve(&self, x: f32) -> f32 {
        let y = [0., self.c[0], self.c[1], self.c[2], 1.];
        let m = |i: usize| match i { 0 => (y[1] - y[0]) * 4., 4 => (y[4] - y[3]) * 4., _ => (y[i + 1] - y[i - 1]) * 2. };
        let i = ((x * 4.) as usize).min(3);
        let (t, h) = (x * 4. - i as f32, 0.25);
        let (t2, t3) = (t * t, t * t * t);
        ((2. * t3 - 3. * t2 + 1.) * y[i] + (t3 - 2. * t2 + t) * h * m(i) + (3. * t2 - 2. * t3) * y[i + 1] + (t3 - t2) * h * m(i + 1)).clamp(0., 1.)
    }
}
fn wheel([x, y, l]: [f32; 3]) -> Rgb {
    let (r, a) = (x.hypot(y), (-y).atan2(x));
    [0., 2.094, -2.094].map(|o| (a - o).cos() * r * 0.22 + l * 0.22)
}
/// The natural filters are small changes only: a gentle curve, softer highlights and a little warmth.
struct Gentle { bright: f32, contrast: f32, lift: f32, roll: f32, warm: f32, sat: f32 }
impl Gentle {
    fn on(&self, c: Rgb) -> Rgb {
        let white = [1. + self.warm, 1., 1. - self.warm * 1.2];
        let c: Rgb = std::array::from_fn(|i| {
            let v = (c[i] * white[i]).clamp(0., 1.).powf(1. / (1. + self.bright));
            let v = v + (step(0., 1., v) - v) * self.contrast;
            self.lift + v * (1. - self.lift) - self.roll * v.powi(4)
        });
        blend([luma(c); 3], c, self.sat)
    }
}
fn film(name: &str, c: Rgb) -> Rgb {
    let y = luma(c);
    match name {
        "natural" => Gentle { bright: 0.05, contrast: 0.3, lift: 0., roll: 0.03, warm: 0.015, sat: 1.06 }.on(c),
        "portrait" => Gentle { bright: 0.1, contrast: 0.12, lift: 0.025, roll: 0.05, warm: 0.035, sat: 0.95 }.on(c),
        "daylight" => Gentle { bright: 0.12, contrast: 0.25, lift: 0., roll: 0.02, warm: -0.03, sat: 1.05 }.on(c),
        "golden" => Gentle { bright: 0.04, contrast: 0.2, lift: 0.01, roll: 0.04, warm: 0.08, sat: 1.05 }.on(c),
        "muted" => Gentle { bright: 0., contrast: 0.25, lift: 0.055, roll: 0.05, warm: 0.02, sat: 0.8 }.on(c),
        "grayscale" => [y; 3],
        "warm-film" => [c[0].powf(0.9) * 1.05 + 0.03, c[1].powf(0.98) + 0.015, c[2].powf(1.14) * 0.9],
        "teal-orange" => { let k = blend([0.72, 1.02, 1.18], [1.16, 1., 0.80], step(0.12, 0.62, y)); blend([c[0] * k[0], c[1] * k[1], c[2] * k[2]], [y; 3], -0.12) }
        "crisp" => blend([y; 3], c.map(|v| step(-0.04, 0.96, v)), 1.18),
        "cool-night" => blend(c, [y * 0.72, y * 0.9, y * 1.25], 0.55),
        "mono" => [step(-0.03, 0.95, y); 3],
        _ => c,
    }
}

/// Output colors for an even grid of input colors, red changing fastest, as in .cube files.
#[derive(Clone, PartialEq, Debug)]
pub struct Table { pub n: usize, pub data: Vec<Rgb> }
impl Table {
    pub fn make(n: usize, f: impl Fn(Rgb) -> Rgb) -> Self {
        let s = (n - 1) as f32;
        Self { n, data: (0..n * n * n).map(|i| f([(i % n) as f32 / s, (i / n % n) as f32 / s, (i / n / n) as f32 / s])).collect() }
    }
    /// Reads between the grid points, like the graphics card does.
    pub fn at(&self, c: Rgb) -> Rgb {
        let (n, top) = (self.n, (self.n - 1) as f32);
        let p = c.map(|v| { let x = v.clamp(0., 1.) * top; let i = (x as usize).min(n - 2); (i, x - i as f32) });
        let line = |g: usize, b: usize| { let i = p[0].0 + (p[1].0 + g) * n + (p[2].0 + b) * n * n; blend(self.data[i], self.data[i + 1], p[0].1) };
        blend(blend(line(0, 0), line(1, 0), p[1].1), blend(line(0, 1), line(1, 1), p[1].1), p[2].1)
    }
    /// Four 16 bit floats for each color, which Windows and the browser both take as a texture.
    pub fn half_floats(&self) -> Vec<u8> {
        self.data.iter().flat_map(|c| [half(c[0]), half(c[1]), half(c[2]), 0x3C00]).flat_map(u16::to_le_bytes).collect()
    }
}
/// For values from 0 to 1 only.
fn half(v: f32) -> u16 {
    let b = (v.clamp(0., 1.) + 0.).to_bits() as i32 + 0x1000; // round, then drop 13 bits
    let e = (b >> 23) - 112;
    if e > 0 { ((e << 10) | (b >> 13 & 0x3FF)) as u16 } else { (v.max(0.) * 16_777_216.).round() as u16 }
}

/// Everything needed to change a picture, worked out once per change.
#[derive(Debug)]
pub struct Grade { pub table: Table, pub sharp: f32, direct: [OnceLock<nv12::Direct>; 2] }
impl Grade {
    pub fn new(table: Table, sharp: f32) -> Self { Self { table, sharp, direct: Default::default() } }
    /// Made only when the processor does the work.
    fn direct(&self, full: bool) -> &nv12::Direct { self.direct[full as usize].get_or_init(|| nv12::direct(&self.table, full)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: Rgb, b: Rgb, by: f32) -> bool { a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by) }
    const SKIN: Rgb = [0.75, 0.55, 0.45];

    #[test]
    fn nothing_changed_leaves_every_color_alone() {
        let l = Look::default();
        assert!(l.plain());
        let t = l.table(SIZE, None);
        for c in [SKIN, [0.; 3], [1.; 3], [0.1, 0.9, 0.33]] { assert!(close(t.at(c), c, 0.003), "{c:?} became {:?}", t.at(c)); }
    }
    #[test]
    fn each_control_does_what_its_name_says() {
        let t = |f: &dyn Fn(&mut Look)| { let mut l = Look::default(); f(&mut l); assert!(!l.plain()); l.table(SIZE, None) };
        let grey = [0.5; 3];
        assert!(luma(t(&|l| l.exp = 0.3).at(grey)) > 0.6);
        let c = t(&|l| l.con = 0.5);
        assert!(luma(c.at([0.2; 3])) < 0.17 && luma(c.at([0.8; 3])) > 0.85);
        let s = t(&|l| l.sh = 0.8);
        assert!(luma(s.at([0.15; 3])) > 0.18 && (luma(s.at([0.9; 3])) - 0.9).abs() < 0.01, "shadows leave bright parts alone");
        let h = t(&|l| l.hi = -0.8);
        assert!(luma(h.at([0.95; 3])) < 0.8 && (luma(h.at([0.2; 3])) - 0.2).abs() < 0.01, "highlights leave dark parts alone");
        let w = t(&|l| l.warm = 0.5).at(grey);
        assert!(w[0] > w[1] && w[1] > w[2]);
        let m = t(&|l| l.tint = 0.8).at(grey);
        assert!(m[1] < m[0] && m[1] < m[2], "positive tint is magenta");
        assert!(close(t(&|l| l.sat = -1.).at(SKIN), [luma(SKIN); 3], 0.01));
        let k = t(&|l| l.c = [0.15, 0.5, 0.85]);
        assert!(luma(k.at([0.25; 3])) < 0.17 && luma(k.at([0.75; 3])) > 0.83);
        let g = t(&|l| l.w[0] = [-1., 0., 0.]);
        let (dark, bright) = (g.at([0.1; 3]), g.at([0.9; 3]));
        assert!(dark[1] > dark[0] && dark[2] > dark[0] && close(bright, [0.9; 3], 0.01), "the shadow wheel only colors shadows");
    }
    #[test]
    fn filters_differ_and_follow_their_strength() {
        let of = |f: &str, mix| Look { filter: f.into(), mix, ..Default::default() }.table(SIZE, None).at(SKIN);
        for (i, (f, _)) in FILTERS.iter().enumerate().skip(1) {
            assert!(!close(of(f, 1.), SKIN, 0.02), "{f} does nothing");
            assert!(close(of(f, 0.), SKIN, 0.003) && close(of(f, 0.5), blend(SKIN, of(f, 1.), 0.5), 0.003), "{f}");
            for (g, _) in &FILTERS[i + 1..] { assert!(!close(of(f, 1.), of(g, 1.), 0.01), "{f} looks like {g}"); }
        }
        assert!(Look { filter: "mono".into(), mix: 0., ..Default::default() }.plain());
        let own = Table::make(2, |c| [1. - c[0], 1. - c[1], 1. - c[2]]);
        let t = Look { filter: "file:negative".into(), ..Default::default() }.table(SIZE, Some(&own));
        assert!(close(t.at([0.2, 0.5, 0.9]), [0.8, 0.5, 0.1], 0.003));
    }
    #[test]
    fn natural_filters_stay_natural_and_grayscale_is_exact() {
        let of = |f: &str, c| Look { filter: f.into(), ..Default::default() }.table(SIZE, None).at(c);
        for f in ["natural", "portrait", "daylight", "golden", "muted"] {
            for c in [SKIN, [0.45, 0.3, 0.22], [0.9, 0.75, 0.68]] {
                let n = of(f, c);
                assert!(close(n, c, 0.13), "{f} moves skin too far: {c:?} to {n:?}");
                assert!(n[0] > n[1] && n[1] > n[2], "{f} keeps skin the color of skin");
            }
            let g: Vec<f32> = (0..=20).map(|i| luma(of(f, [i as f32 / 20.; 3]))).collect();
            assert!(g.windows(2).all(|w| w[1] > w[0]), "{f}: brighter stays brighter {g:?}");
        }
        for c in [SKIN, [0.1, 0.6, 0.9]] { assert!(close(of("grayscale", c), [luma(c); 3], 0.003)); }
    }
    #[test]
    fn extreme_values_stay_real_colors() {
        for v in [-1., 1., f32::NAN, f32::INFINITY, -99.] {
            let l = Look { exp: v, con: v, hi: v, sh: v, warm: v, tint: v, sat: v, sharp: v, w: [[v; 3]; 3], c: [v; 3], filter: "crisp".into(), mix: v }.clean();
            assert!(l.table(9, None).data.iter().flatten().all(|x| (0. ..=1.).contains(x)), "{v}");
        }
    }
    #[test]
    fn half_floats_are_exact_enough() {
        for (v, h) in [(0., 0), (1., 0x3C00), (0.5, 0x3800), (0.25, 0x3400), (0.333_251_95, 0x3555)] { assert_eq!(half(v), h, "{v}"); }
        for i in 0..=1000 {
            let (v, h) = (i as f32 / 1000., half(i as f32 / 1000.));
            let back = if h >> 10 == 0 { h as f32 / 16_777_216. } else { (1. + (h & 1023) as f32 / 1024.) * ((h >> 10) as f32 - 15.).exp2() };
            assert!((back - v).abs() < 0.0003, "{v} {back}");
        }
        assert_eq!(Look::default().table(3, None).half_floats().len(), 27 * 8);
    }
    #[test]
    fn is_quick_enough_to_follow_a_slider() {
        let l = Look { exp: 0.2, sat: 0.3, filter: "warm-film".into(), ..Default::default() };
        let t = std::time::Instant::now();
        for _ in 0..10 { std::hint::black_box(l.table(SIZE, None).half_floats()); }
        let ms = t.elapsed().as_secs_f64() * 100.;
        println!("one table: {ms:.2} ms");
        assert!(ms < 30., "{ms} ms");
    }
}
