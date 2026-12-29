//! Reads .cube filter files, the usual format for color filters.
use crate::Table;

/// Errors are in words the user can read.
pub fn parse(text: &str) -> Result<Table, String> {
    let bad = |n: usize| format!("Line {} of this file is not a valid filter line.", n + 1);
    let (mut size, mut flat, mut lo, mut hi, mut data) = (0usize, false, [0f32; 3], [1f32; 3], vec![]);
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        let three = |w: &mut dyn Iterator<Item = &str>| -> Option<[f32; 3]> {
            let v: Vec<f32> = w.map(|x| x.parse().ok().filter(|v: &f32| v.is_finite())).collect::<Option<_>>()?;
            v.try_into().ok()
        };
        match first {
            "LUT_3D_SIZE" | "LUT_1D_SIZE" => {
                flat = first == "LUT_1D_SIZE";
                size = words.next().and_then(|v| v.parse().ok()).ok_or_else(|| bad(i))?;
                if size < 2 || size > if flat { 65_536 } else { 129 } { return Err("This filter has a size the app cannot use.".into()); }
            }
            "DOMAIN_MIN" => lo = three(&mut words).ok_or_else(|| bad(i))?,
            "DOMAIN_MAX" => hi = three(&mut words).ok_or_else(|| bad(i))?,
            w if w.starts_with(|c: char| c.is_ascii_alphabetic()) => {} // a title or something unknown
            _ => {
                data.push(three(&mut std::iter::once(first).chain(words)).ok_or_else(|| bad(i))?);
                if data.len() > 129 * 129 * 129 { return Err("This filter file is too large.".into()); }
            }
        }
    }
    if size == 0 { return Err("This is not a .cube filter file.".into()); }
    let want = if flat { size } else { size * size * size };
    if data.len() != want { return Err(format!("This filter file is incomplete: it has {} of {want} colors.", data.len())); }
    if (0..3).any(|k| hi[k] <= lo[k]) { return Err("This filter has a color range the app cannot use.".into()); }
    let plain = lo == [0.; 3] && hi == [1.; 3];
    if !flat && plain { return Ok(Table { n: size, data }); }
    let own = Table { n: size, data };
    let place = |c: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| ((c[k] - lo[k]) / (hi[k] - lo[k])).clamp(0., 1.)) };
    Ok(Table::make(33, |c| {
        let c = place(c);
        if !flat { return own.at(c); }
        std::array::from_fn(|k| { let x = c[k] * (size - 1) as f32; let i = (x as usize).min(size - 2); own.data[i][k] + (own.data[i + 1][k] - own.data[i][k]) * (x - i as f32) })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(head: &str, n: usize, f: impl Fn([f32; 3]) -> [f32; 3]) -> String {
        head.to_string() + &Table::make(n, f).data.iter().map(|c| format!("{} {} {}\n", c[0], c[1], c[2])).collect::<String>()
    }
    #[test]
    fn reads_a_normal_file_with_red_changing_fastest() {
        let t = parse(&file("\u{feff}# made by hand\r\nTITLE \"Swap\"\r\n\r\nLUT_3D_SIZE 3\r\n", 3, |c| [c[2], c[1], c[0]])).unwrap();
        assert_eq!((t.n, t.at([1., 0., 0.]), t.at([0., 0., 0.5])), (3, [0., 0., 1.], [0.5, 0., 0.]));
    }
    #[test]
    fn reads_other_ranges_and_one_line_filters() {
        let t = parse(&file("LUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 2 2 2\n", 2, |c| c)).unwrap();
        assert!((t.at([1.; 3])[0] - 0.5).abs() < 0.001);
        let t = parse("LUT_1D_SIZE 3\n0 0 1\n0.2 0.5 0.5\n1 1 0\n").unwrap();
        let c = t.at([0.5, 0.5, 0.]);
        assert!((c[0] - 0.2).abs() < 0.001 && (c[2] - 1.).abs() < 0.001, "{c:?}");
    }
    #[test]
    fn explains_broken_files() {
        for (text, why) in [("", "not a .cube"), ("hello", "not a .cube"), ("LUT_3D_SIZE 2\n0 0 0\n", "1 of 8"), ("LUT_3D_SIZE 2\n0 0 x\n", "Line 2"), ("LUT_3D_SIZE 2\n0 0\n", "Line 2"), ("LUT_3D_SIZE 2\n0 NaN 0\n", "Line 2"), ("LUT_3D_SIZE 5000\n", "size"), ("LUT_3D_SIZE\n", "Line 1")] {
            let e = parse(text).unwrap_err();
            assert!(e.contains(why), "{text:?}: {e}");
        }
        assert!(parse(&file("LUT_3D_SIZE 2\nDOMAIN_MAX 0 0 0\n", 2, |c| c)).is_err());
    }
}
