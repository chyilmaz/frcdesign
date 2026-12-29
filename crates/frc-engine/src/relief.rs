//! A picture as a height field for a 3D printer. It is a mesh and not an exact solid: a picture has a different height at
//! every point, so an exact solid would have one face for each point and would help nobody.

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Picture {
    /// Points in one row
    pub columns: usize,
    /// Brightness from 0 to 255, row after row from the top left corner
    pub grey: Vec<u8>,
    pub width_mm: f64,
    pub base_mm: f64,
    /// Between black and white
    pub height_mm: f64,
    /// Dark points are high, for a picture that is seen against the light
    #[serde(default)]
    pub dark_is_high: bool,
}

/// Closed mesh as a binary STL file in millimetres
pub fn stl(p: &Picture) -> Result<Vec<u8>, String> {
    let (nx, ny) = (p.columns, p.grey.len() / p.columns.max(1));
    if nx < 2 || ny < 2 || nx * ny != p.grey.len() || nx * ny > 1_000_000 {
        return Err("the picture needs 2 to 1000 points on each side".into());
    }
    let range = |v: f64, low: f64, high: f64| v.is_finite() && (low..=high).contains(&v);
    if !range(p.width_mm, 5.0, 1000.0) || !range(p.base_mm, 0.2, 50.0) || !range(p.height_mm, 0.1, 100.0) {
        return Err("the width must be from 5 to 1000 mm, the base from 0.2 to 50 mm and the height from 0.1 to 100 mm".into());
    }
    let step = p.width_mm / (nx - 1) as f64;
    let top = |i: usize, j: usize| {
        let g = p.grey[j * nx + i] as f64 / 255.0;
        [i as f64 * step, (ny - 1 - j) as f64 * step, p.base_mm + p.height_mm * if p.dark_is_high { 1.0 - g } else { g }]
    };
    let low = |i: usize, j: usize| { let t = top(i, j); [t[0], t[1], 0.0] };
    let mut out = vec![0u8; 84];
    let mut count = 0u32;
    let mut put = |t: [[f64; 3]; 3]| {
        let (u, v): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| t[1][k] - t[0][k]), std::array::from_fn(|k| t[2][k] - t[0][k]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-30);
        for x in n.map(|x| x / l).into_iter().chain(t.into_iter().flatten()) {
            out.extend((x as f32).to_le_bytes());
        }
        out.extend([0, 0]);
        count += 1;
    };
    let mut four = |a, b, c, d| { put([a, b, c]); put([a, c, d]); };
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            four(top(i, j + 1), top(i + 1, j + 1), top(i + 1, j), top(i, j));
            four(low(i, j), low(i + 1, j), low(i + 1, j + 1), low(i, j + 1));
        }
    }
    for i in 0..nx - 1 {
        four(low(i + 1, 0), low(i, 0), top(i, 0), top(i + 1, 0));
        four(low(i, ny - 1), low(i + 1, ny - 1), top(i + 1, ny - 1), top(i, ny - 1));
    }
    for j in 0..ny - 1 {
        four(low(0, j), low(0, j + 1), top(0, j + 1), top(0, j));
        four(low(nx - 1, j + 1), low(nx - 1, j), top(nx - 1, j), top(nx - 1, j + 1));
    }
    out[80..84].copy_from_slice(&count.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn the_mesh_is_closed_and_has_the_right_volume() {
        let grey: Vec<u8> = (0..12 * 9).map(|i| (i * 37 % 256) as u8).collect();
        let mut p = Picture { columns: 12, grey, width_mm: 55.0, base_mm: 1.0, height_mm: 2.0, dark_is_high: false };
        let data = stl(&p).unwrap();
        let n = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
        assert_eq!(data.len(), 84 + 50 * n);
        let mut edges: HashMap<[[i32; 3]; 2], i32> = HashMap::new();
        let mut volume = 0.0;
        for t in data[84..].chunks(50) {
            let f: Vec<f64> = t[12..48].chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()) as f64).collect();
            let c = [[f[0], f[1], f[2]], [f[3], f[4], f[5]], [f[6], f[7], f[8]]];
            volume += (c[0][0] * (c[1][1] * c[2][2] - c[1][2] * c[2][1]) - c[0][1] * (c[1][0] * c[2][2] - c[1][2] * c[2][0]) + c[0][2] * (c[1][0] * c[2][1] - c[1][1] * c[2][0])) / 6.0;
            let k = c.map(|p| p.map(|v| (v * 1e4).round() as i32));
            for i in 0..3 {
                let (a, b) = (k[i], k[(i + 1) % 3]);
                if a < b { *edges.entry([a, b]).or_default() += 1 } else { *edges.entry([b, a]).or_default() -= 1 }
            }
        }
        assert!(edges.values().all(|v| *v == 0), "every edge has one triangle on each side");
        assert!(volume > 55.0 * 40.0 * 1.0 && volume < 55.0 * 40.0 * 3.0, "{volume}");
        p.columns = 11;
        assert!(stl(&p).is_err());
    }
}
