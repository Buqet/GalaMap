mod camera;
mod data;
mod geo;

use camera::{MAX_ZOOM, MIN_ZOOM, ZOOM_STEP};
use data::{load_world, AreaKind, RoadKind};
use geo::{clip_rect, fit, mercator, path_of, project, simplify, Poly};
use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};
use std::time::Instant;
use tiny_skia::*;

/// Город, спроецированный в мировые координаты.
struct CityGeo {
    outline: Poly,
    center: (f64, f64),
    water: Vec<Poly>,
    areas: Vec<(AreaKind, Poly)>,
    roads: Vec<(RoadKind, Vec<(f64, f64)>)>,
    buildings: Vec<Poly>,
    /// Общий габарит города: дороги/зоны/вода шире контура застройки (например, Балтийская коса).
    min: (f64, f64),
    max: (f64, f64),
}

fn region_style(name: &str) -> usize {
    match name {
        "Калининградская область" => 1,
        "Крым" => 2,
        "Республика Карелия" => 3,
        "Мурманская область" => 4,
        "Псковская область" => 5,
        "Смоленская область" => 6,
        "Тверская область" => 7,
        "Ленинградская область" => 8,
        "Новгородская область" => 9,
        _ => 0,
    }
}

fn main() {
    let (countries, cities_raw) = load_world();

    let polys: Vec<Poly> = countries
        .iter()
        .flat_map(|c| {
            let style = region_style(&c.name);
            c.parts
                .iter()
                .filter(move |p| p.points.len() >= 3)
                .map(move |part| {
                    let pts: Vec<(f64, f64)> = part
                        .points
                        .iter()
                        .map(|&(lon, lat)| mercator(lon, lat))
                        .collect();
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
                        style,
                        lod_motion,
                        lod_fine,
                        lod_coarse,
                        min: mn,
                        max: mx,
                    }
                })
        })
        .collect();

    let cities: Vec<CityGeo> = cities_raw
        .iter()
        .filter(|c| c.outline.len() >= 3)
        .map(|c| {
            let outline = project(&c.outline);
            let water: Vec<Poly> = c
                .water
                .iter()
                .filter(|p| p.len() >= 3)
                .map(|p| project(p))
                .collect();
            let areas: Vec<(AreaKind, Poly)> = c
                .areas
                .iter()
                .filter(|a| a.points.len() >= 3)
                .map(|a| (a.kind, project(&a.points)))
                .collect();
            let roads: Vec<(RoadKind, Vec<(f64, f64)>)> = c
                .roads
                .iter()
                .filter(|r| r.points.len() >= 2)
                .map(|r| {
                    (
                        r.kind,
                        r.points.iter().map(|&(lo, la)| mercator(lo, la)).collect(),
                    )
                })
                .collect();
            let buildings: Vec<Poly> = c
                .buildings
                .iter()
                .filter(|p| p.len() >= 3)
                .map(|p| project(p))
                .collect();
            // общий габарит для отсечения: вода/зоны/дороги могут выходить за контур застройки
            let mut min = outline.min;
            let mut max = outline.max;
            for p in water
                .iter()
                .chain(&buildings)
                .chain(areas.iter().map(|(_, p)| p))
            {
                min = (min.0.min(p.min.0), min.1.min(p.min.1));
                max = (max.0.max(p.max.0), max.1.max(p.max.1));
            }
            for (_, pts) in &roads {
                for &(x, y) in pts {
                    min = (min.0.min(x), min.1.min(y));
                    max = (max.0.max(x), max.1.max(y));
                }
            }
            CityGeo {
                outline,
                center: mercator(c.center.0, c.center.1),
                water,
                areas,
                roads,
                buildings,
                min,
                max,
            }
        })
        .collect();

    let (mut w, mut h) = (1280usize, 720usize);
    let mut window = Window::new(
        "worldmap — тяни мышью, колесо = зум, R = сброс, Esc = выход",
        w,
        h,
        WindowOptions {
            resize: true,
            ..WindowOptions::default()
        },
    )
    .unwrap();
    window.set_target_fps(60);

    let mut cam = fit(&polys, w as f64, h as f64);
    let mut pixmap = Pixmap::new(w as u32, h as u32).unwrap();
    let mut buffer = vec![0u32; w * h];

    let colors = [
        (200, 220, 200, 60, 80, 60),
        (217, 194, 240, 104, 69, 142),
        (244, 196, 163, 154, 85, 53),
        (246, 213, 154, 140, 93, 38),
        (184, 231, 216, 45, 102, 112),
        (242, 176, 186, 129, 56, 68),
        (193, 211, 242, 62, 77, 139),
        (232, 198, 151, 126, 77, 31),
        (192, 224, 236, 48, 92, 117),
        (181, 224, 224, 38, 105, 105),
    ];
    let mut region_fills = Vec::new();
    let mut region_lines = Vec::new();
    for &(r, g, b, lr, lg, lb) in &colors {
        let mut fill = Paint::default();
        fill.set_color_rgba8(r, g, b, 255);
        fill.anti_alias = true;
        region_fills.push(fill);
        let mut line = Paint::default();
        line.set_color_rgba8(lr, lg, lb, 255);
        line.anti_alias = true;
        region_lines.push(line);
    }
    let mut city_fill = Paint::default();
    city_fill.set_color_rgba8(235, 160, 90, 255);
    city_fill.anti_alias = true;
    let mut city_line = Paint::default();
    city_line.set_color_rgba8(150, 80, 30, 255);
    city_line.anti_alias = true;
    let mut water_paint = Paint::default();
    water_paint.set_color_rgba8(235, 242, 250, 255); // = цвет фона
    water_paint.anti_alias = true;
    let mut green_paint = Paint::default();
    green_paint.set_color_rgba8(190, 215, 150, 255);
    green_paint.anti_alias = true;
    let mut ind_paint = Paint::default();
    ind_paint.set_color_rgba8(205, 170, 150, 255);
    ind_paint.anti_alias = true;
    let mut bld_paint = Paint::default();
    bld_paint.set_color_rgba8(170, 130, 100, 255);
    bld_paint.anti_alias = true;
    let mut road_minor = Paint::default();
    road_minor.set_color_rgba8(255, 255, 255, 255);
    road_minor.anti_alias = true;
    let mut road_sec = Paint::default();
    road_sec.set_color_rgba8(255, 250, 235, 255);
    road_sec.anti_alias = true;
    let mut road_pri = Paint::default();
    road_pri.set_color_rgba8(250, 200, 90, 255);
    road_pri.anti_alias = true;
    let mut road_edge = Paint::default();
    road_edge.set_color_rgba8(150, 110, 60, 255);
    road_edge.anti_alias = true;
    let stroke = Stroke {
        width: 1.2,
        line_join: LineJoin::Round,
        ..Default::default()
    };

    // --- состояние плавности ---
    let mut last_mouse: Option<(f64, f64)> = None;
    let mut dragging = false;
    let mut vel = (0.0f64, 0.0f64); // скорость инерции, экранные px/с
    let mut target_log_zoom = cam.zoom.ln(); // к нему плавно стремимся
    let mut dirty = true;
    let mut prev_t = Instant::now();

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let now = Instant::now();
        let dt = now.duration_since(prev_t).as_secs_f64().clamp(0.001, 0.05);
        prev_t = now;

        // Размер окна
        let (nw, nh) = window.get_size();
        if (nw, nh) != (w, h) && nw > 0 && nh > 0 {
            w = nw;
            h = nh;
            pixmap = Pixmap::new(w as u32, h as u32).unwrap();
            buffer = vec![0u32; w * h];
            dirty = true;
        }
        let (wf, hf) = (w as f64, h as f64);

        let mouse = window
            .get_mouse_pos(MouseMode::Pass)
            .map(|(x, y)| (x as f64, y as f64));

        // --- перетаскивание + набор скорости для инерции ---
        if window.get_mouse_down(MouseButton::Left) {
            if let (Some((mx, my)), Some((lx, ly))) = (mouse, last_mouse) {
                let (dx, dy) = (mx - lx, my - ly);
                cam.cx -= dx / cam.zoom;
                cam.cy += dy / cam.zoom;
                // сглаженная мгновенная скорость
                let inst = (dx / dt, dy / dt);
                vel = (vel.0 * 0.6 + inst.0 * 0.4, vel.1 * 0.6 + inst.1 * 0.4);
                dirty = true;
            }
            if !dragging {
                vel = (0.0, 0.0); // новое нажатие гасит инерцию
            }
            dragging = true;
            last_mouse = mouse;
        } else {
            dragging = false;
            last_mouse = None;
            // инерция после отпускания
            let speed = (vel.0 * vel.0 + vel.1 * vel.1).sqrt();
            if speed > 4.0 {
                cam.cx -= vel.0 * dt / cam.zoom;
                cam.cy += vel.1 * dt / cam.zoom;
                let decay = (-dt * 4.0).exp();
                vel = (vel.0 * decay, vel.1 * decay);
                dirty = true;
            } else {
                vel = (0.0, 0.0);
            }
        }

        // --- зум: колесо двигает только цель, камера догоняет экспоненциально ---
        if let Some((_, scroll)) = window.get_scroll_wheel() {
            if scroll != 0.0 {
                let notch = (scroll as f64).clamp(-2.0, 2.0); // защита от «больших» значений колеса/тачпада
                target_log_zoom =
                    (target_log_zoom + notch * ZOOM_STEP).clamp(MIN_ZOOM.ln(), MAX_ZOOM.ln());
            }
        }
        let cur_log = cam.zoom.ln();
        if (target_log_zoom - cur_log).abs() > 1e-5 {
            // точка под курсором (или центр окна) остаётся на месте на каждом кадре
            let (ax, ay) = mouse.unwrap_or((wf / 2.0, hf / 2.0));
            let before = cam.to_world(ax, ay, wf, hf);
            let k = 1.0 - (-dt * 16.0).exp();
            let mut next = cur_log + (target_log_zoom - cur_log) * k;
            if (target_log_zoom - next).abs() < 1e-4 {
                next = target_log_zoom;
            }
            cam.zoom = next.exp();
            let after = cam.to_world(ax, ay, wf, hf);
            cam.cx += before.0 - after.0;
            cam.cy += before.1 - after.1;
            dirty = true;
        }

        if window.is_key_pressed(Key::R, minifb::KeyRepeat::No) {
            cam = fit(&polys, wf, hf);
            target_log_zoom = cam.zoom.ln();
            vel = (0.0, 0.0);
            dirty = true;
        }

        if !dirty {
            window.update(); // ничего не менялось — просто опрашиваем события
            continue;
        }

        // --- отрисовка: проекция в f64, отсечение, только видимые контуры ---
        pixmap.fill(Color::from_rgba8(235, 242, 250, 255));
        let m = 64.0; // запас за краем экрана, чтобы обводка обрезки не была видна
        for poly in &polys {
            let (sx0, sy1) = cam.to_screen(poly.min.0, poly.min.1, wf, hf);
            let (sx1, sy0) = cam.to_screen(poly.max.0, poly.max.1, wf, hf);
            if sx1 < -m || sx0 > wf + m || sy1 < -m || sy0 > hf + m {
                continue; // целиком за экраном
            }
            if (sx1 - sx0) < 0.4 && (sy1 - sy0) < 0.4 {
                continue; // меньше точки
            }
            // На малом масштабе берём предвычисленный контур, сохраняя все
            // исходные вершины для крупного зума. Это убирает основную
            // стоимость пересчёта сотен тысяч невидимых/субпиксельных точек.
            let interactive = dragging
                || vel.0.abs() + vel.1.abs() > 4.0
                || (target_log_zoom - cam.zoom.ln()).abs() > 1e-4;
            let source = if interactive {
                &poly.lod_motion
            } else if cam.zoom < 800.0 {
                &poly.lod_coarse
            } else if cam.zoom < 2_500.0 {
                &poly.lod_fine
            } else {
                &poly.pts
            };
            let mut sp: Vec<(f64, f64)> = Vec::with_capacity(source.len());
            for &(x, y) in source {
                let p = cam.to_screen(x, y, wf, hf);
                match sp.last() {
                    Some(&l) if (p.0 - l.0).powi(2) + (p.1 - l.1).powi(2) < 0.25 => {}
                    _ => sp.push(p),
                }
            }
            if sp.len() < 3 {
                continue;
            }
            let needs_clip = sx0 < -m || sx1 > wf + m || sy0 < -m || sy1 > hf + m;
            let sp = if needs_clip {
                clip_rect(&sp, -m, -m, wf + m, hf + m)
            } else {
                sp
            };
            if sp.len() < 3 {
                continue;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(sp[0].0 as f32, sp[0].1 as f32);
            for p in &sp[1..] {
                pb.line_to(p.0 as f32, p.1 as f32);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let style = poly.style.min(region_fills.len() - 1);
                pixmap.fill_path(
                    &path,
                    &region_fills[style],
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                pixmap.stroke_path(
                    &path,
                    &region_lines[style],
                    &stroke,
                    Transform::identity(),
                    None,
                );
            }
        }

        // --- города ---
        let round = |wd: f32| Stroke {
            width: wd,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        for city in &cities {
            let poly = &city.outline;
            // отсечение по общему габариту города (коса/трассы шире контура застройки)
            let (bx0, by1) = cam.to_screen(city.min.0, city.min.1, wf, hf);
            let (bx1, by0) = cam.to_screen(city.max.0, city.max.1, wf, hf);
            let mm = m + (bx1 - bx0).max(by1 - by0) * 0.1;
            if bx1 < -mm || bx0 > wf + mm || by1 < -mm || by0 > hf + mm {
                continue;
            }
            let (sx0, sy1) = cam.to_screen(poly.min.0, poly.min.1, wf, hf);
            let (sx1, sy0) = cam.to_screen(poly.max.0, poly.max.1, wf, hf);
            let size = (sx1 - sx0).max(sy1 - sy0);
            if size < 10.0 {
                let (cx, cy) = cam.to_screen(city.center.0, city.center.1, wf, hf);
                if let Some(path) = PathBuilder::from_circle(cx as f32, cy as f32, 3.5) {
                    pixmap.fill_path(
                        &path,
                        &city_fill,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                    pixmap.stroke_path(&path, &city_line, &stroke, Transform::identity(), None);
                }
                continue;
            }
            let proj = |p: &Poly| -> Vec<(f64, f64)> {
                p.pts
                    .iter()
                    .map(|&(x, y)| cam.to_screen(x, y, wf, hf))
                    .collect()
            };
            let mut fill_poly = |p: &Poly, paint: &Paint, edge: Option<&Paint>| {
                let sp = proj(p);
                let sp = clip_rect(&sp, -m, -m, wf + m, hf + m);
                if sp.len() < 3 {
                    return;
                }
                if let Some(path) = path_of(&sp, true) {
                    pixmap.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
                    if let Some(e) = edge {
                        pixmap.stroke_path(&path, e, &stroke, Transform::identity(), None);
                    }
                }
            };
            // 1) контур города, 2) зелень и промзоны, 3) вода «вырезает» бухты
            fill_poly(poly, &city_fill, Some(&city_line));
            for (k, p) in &city.areas {
                match k {
                    AreaKind::Green => fill_poly(p, &green_paint, None),
                    AreaKind::Industrial => fill_poly(p, &ind_paint, None),
                }
            }
            for p in &city.water {
                fill_poly(p, &water_paint, None);
            }
            // 4) здания (рисуются, когда город крупнее ~600 px)
            if size > 600.0 {
                for p in &city.buildings {
                    fill_poly(p, &bld_paint, None);
                }
            }
            // 5) дороги: мелкие — при size > 400, средние — > 150, главные — всегда
            let draw_road = |pixmap: &mut Pixmap, pts: &[(f64, f64)], paint: &Paint, wd: f32| {
                let sp: Vec<(f64, f64)> = pts
                    .iter()
                    .map(|&(x, y)| cam.to_screen(x, y, wf, hf))
                    .collect();
                let (mut ax, mut ay, mut bx, mut by) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for &(x, y) in &sp {
                    ax = ax.min(x);
                    ay = ay.min(y);
                    bx = bx.max(x);
                    by = by.max(y);
                }
                if bx < -m || ax > wf + m || by < -m || ay > hf + m {
                    return;
                }
                if let Some(path) = path_of(&sp, false) {
                    pixmap.stroke_path(&path, paint, &round(wd), Transform::identity(), None);
                }
            };
            for pass in 0..3 {
                for (k, pts) in &city.roads {
                    match (pass, k) {
                        (0, RoadKind::Minor) if size > 400.0 => {
                            draw_road(&mut pixmap, pts, &road_minor, 1.0)
                        }
                        (1, RoadKind::Secondary) if size > 150.0 => {
                            draw_road(&mut pixmap, pts, &road_sec, 2.0)
                        }
                        (2, RoadKind::Primary) => {
                            draw_road(&mut pixmap, pts, &road_edge, 4.0);
                            draw_road(&mut pixmap, pts, &road_pri, 2.6);
                        }
                        _ => {}
                    }
                }
            }
        }

        for (dst, px) in buffer.iter_mut().zip(pixmap.data().chunks_exact(4)) {
            *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | px[2] as u32;
        }
        dirty = false;
        window.update_with_buffer(&buffer, w, h).unwrap();
    }
}
