use serde::{de::DeserializeOwned, Deserialize};
use std::path::Path;

#[derive(Deserialize)]
pub struct Country {
    pub name: String,
    pub parts: Vec<Part>,
}

#[derive(Deserialize)]
pub struct Part {
    #[allow(dead_code)]
    pub name: String,
    pub points: Vec<(f64, f64)>, // (lon, lat)
}

#[derive(Deserialize, Clone, Copy)]
pub enum RoadKind {
    Primary,
    Secondary,
    Minor,
}

#[derive(Deserialize, Clone, Copy)]
pub enum AreaKind {
    Industrial,
    Green,
}

#[derive(Deserialize)]
pub struct Road {
    pub kind: RoadKind,
    pub points: Vec<(f64, f64)>,
}

#[derive(Deserialize)]
pub struct Area {
    pub kind: AreaKind,
    pub points: Vec<(f64, f64)>,
}

#[derive(Deserialize)]
pub struct City {
    pub name: String,
    pub center: (f64, f64),       // (lon, lat)
    pub outline: Vec<(f64, f64)>, // (lon, lat)
    #[serde(default)]
    pub water: Vec<Vec<(f64, f64)>>,
    #[serde(default)]
    pub areas: Vec<Area>,
    #[serde(default)]
    pub roads: Vec<Road>,
    #[serde(default)]
    pub buildings: Vec<Vec<(f64, f64)>>,
}

/// Читает все *.ron из папки (если папки нет — просто пустой список).
pub fn load_dir<T: DeserializeOwned>(dir: &Path, on_ok: impl Fn(&T)) -> Vec<T> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    let mut paths: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.extension().and_then(|e| e.to_str()) == Some("ron") {
            let txt = std::fs::read_to_string(&path).unwrap();
            let v: T = ron::from_str(&txt).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            on_ok(&v);
            out.push(v);
        }
    }
    out
}

/// Структура: data/<страна>/layout/*.ron — границы, data/<страна>/cities/*.ron — города.
pub fn load_world() -> (Vec<Country>, Vec<City>) {
    let (mut countries, mut cities) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir("data").expect("нет папки data") {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        countries.extend(load_dir::<Country>(&dir.join("layout"), |c| {
            println!("загружено: {} ({} частей)", c.name, c.parts.len())
        }));
        cities.extend(load_dir::<City>(&dir.join("cities"), |c| {
            println!("город: {} ({} точек)", c.name, c.outline.len())
        }));
    }
    (countries, cities)
}
