use crate::camera::Camera;
use tiny_skia::{Path, PathBuilder};

/// Контур в мировых координатах (f64) + габариты для отсечения.
pub struct Poly {
    pub pts: Vec<(f64, f64)>,
    pub style: usize,
    /// Предвычисленные уровни детализации. Исходный контур всегда сохраняется в `pts`.
    pub lod_motion: Vec<(f64, f64)>,
    pub lod_fine: Vec<(f64, f64)>,
    pub lod_coarse: Vec<(f64, f64)>,
    pub min: (f64, f64),
    pub max: (f64, f64),
}

/// Web Mercator: градусы -> «мировые» единицы (радианы). Всё в f64.
pub fn mercator(lon: f64, lat: f64) -> (f64, f64) {
    let x = lon.to_radians();
    let y = (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0)
        .tan()
        .ln();
    (x, y)
}

pub fn project(pts: &[(f64, f64)]) -> Poly {
    let pts: Vec<(f64, f64)> = pts.iter().map(|&(lo, la)| mercator(lo, la)).collect();
    let (mut mn, mut mx) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for &(x, y) in &pts {
        mn = (mn.0.min(x), mn.1.min(y));
        mx = (mx.0.max(x), mx.1.max(y));
    }
    let lod_motion = simplify(&pts, 0.0005);
    let lod_fine = simplify(&pts, 0.00025);
    let lod_coarse = simplify(&pts, 0.001);
    Poly {
        pts,
        style: 0,
        lod_motion,
        lod_fine,
        lod_coarse,
        min: mn,
        max: mx,
    }
}

/// Douglas–Peucker simplification in projected world coordinates.
/// Tolerances are chosen in world units so the visible result stays sub-pixel
/// at the scales where the reduced contours are used.
pub fn simplify(pts: &[(f64, f64)], tolerance: f64) -> Vec<(f64, f64)> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let tol2 = tolerance * tolerance;
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];

    while let Some((first, last)) = stack.pop() {
        let (ax, ay) = pts[first];
        let (bx, by) = pts[last];
        let dx = bx - ax;
        let dy = by - ay;
        let len2 = dx * dx + dy * dy;
        let mut best = tol2;
        let mut best_i = None;

        for i in (first + 1)..last {
            let (px, py) = pts[i];
            let distance2 = if len2 <= f64::EPSILON {
                (px - ax) * (px - ax) + (py - ay) * (py - ay)
            } else {
                let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
                let qx = ax + t * dx;
                let qy = ay + t * dy;
                (px - qx) * (px - qx) + (py - qy) * (py - qy)
            };
            if distance2 > best {
                best = distance2;
                best_i = Some(i);
            }
        }

        if let Some(i) = best_i {
            keep[i] = true;
            stack.push((first, i));
            stack.push((i, last));
        }
    }

    pts.iter()
        .enumerate()
        .filter_map(|(i, &p)| keep[i].then_some(p))
        .collect()
}

pub fn path_of(sp: &[(f64, f64)], close: bool) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(sp[0].0 as f32, sp[0].1 as f32);
    for p in &sp[1..] {
        pb.line_to(p.0 as f32, p.1 as f32);
    }
    if close {
        pb.close();
    }
    pb.finish()
}

pub fn fit(polys: &[Poly], w: f64, h: f64) -> Camera {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in polys {
        x0 = x0.min(p.min.0);
        y0 = y0.min(p.min.1);
        x1 = x1.max(p.max.0);
        y1 = y1.max(p.max.1);
    }
    let zoom = ((w / (x1 - x0)).min(h / (y1 - y0))) * 0.92;
    Camera {
        cx: (x0 + x1) / 2.0,
        cy: (y0 + y1) / 2.0,
        zoom,
    }
}

/// Sutherland–Hodgman: обрезаем контур по прямоугольнику чуть больше экрана,
/// чтобы в растеризатор (f32) не попадали вершины за миллионы пикселей.
pub fn clip_rect(poly: &[(f64, f64)], x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(f64, f64)> {
    let mut out = poly.to_vec();
    for edge in 0..4 {
        if out.is_empty() {
            break;
        }
        let inp = std::mem::take(&mut out);
        let inside = |p: (f64, f64)| match edge {
            0 => p.0 >= x0,
            1 => p.0 <= x1,
            2 => p.1 >= y0,
            _ => p.1 <= y1,
        };
        let inter = |a: (f64, f64), b: (f64, f64)| match edge {
            0 => (x0, a.1 + (x0 - a.0) / (b.0 - a.0) * (b.1 - a.1)),
            1 => (x1, a.1 + (x1 - a.0) / (b.0 - a.0) * (b.1 - a.1)),
            2 => (a.0 + (y0 - a.1) / (b.1 - a.1) * (b.0 - a.0), y0),
            _ => (a.0 + (y1 - a.1) / (b.1 - a.1) * (b.0 - a.0), y1),
        };
        let mut prev = *inp.last().unwrap();
        for &cur in &inp {
            if inside(cur) {
                if !inside(prev) {
                    out.push(inter(prev, cur));
                }
                out.push(cur);
            } else if inside(prev) {
                out.push(inter(prev, cur));
            }
            prev = cur;
        }
    }
    out
}
