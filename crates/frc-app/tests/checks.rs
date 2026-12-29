//! Fits, checks, motion, targets and frames as the window uses them, with the real geometry process.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::sync::Arc;

fn app() -> Arc<App> {
    let data = std::env::temp_dir().join(format!("frc-checks-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&data).unwrap();
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    Arc::new(App::new(Places { geometry: geometry.into(), data }).unwrap())
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(b)) => panic!("{name} gave {} bytes", b.len()),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn leaves(app: &Arc<App>) -> Vec<Value> {
    call(app, "scene", json!({}))["leaves"].as_array().unwrap().clone()
}

fn leaf(app: &Arc<App>, name: &str) -> Value {
    leaves(app).into_iter().find(|l| l["name"] == name).unwrap_or_else(|| panic!("no {name}"))
}

fn at(leaf: &Value) -> [f64; 3] {
    [12, 13, 14].map(|i| leaf["matrix"][i].as_f64().unwrap())
}

fn near(a: [f64; 3], b: [f64; 3]) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} {b:?}");
}

fn gearbox(app: &Arc<App>) {
    call(app, "template", json!({ "template": { "template": "gearbox", "width_mm": 180, "height_mm": 100, "spacing_mm": 50, "thickness_mm": 6 } }));
}

/// The answer of `fits` with this component
fn fit(found: &Value, key: &str) -> Value {
    found["fits"].as_array().unwrap().iter().find(|f| f["source"]["key"] == key).unwrap_or_else(|| panic!("{key} is not in {found}")).clone()
}

fn put(app: &Arc<App>, f: &Value) -> Value {
    call(app, "place_fit", json!({ "source": f["source"], "length": f["length"], "to_path": f["to_path"], "place": f["place"], "joint": f["joint"] }))
}

#[test]
fn bearings_a_shaft_and_a_wheel_go_in_a_gearbox() {
    let app = app();
    gearbox(&app);
    // The bearing hole of the lower plate at x 60, seen from below
    let pick = |plate: &str, z: f64, eye: f64| {
        let found = call(&app, "fits", json!({ "path": leaf(&app, plate)["path"], "point": [60.0 + 14.2875, 50.0, z], "eye": [60, 50, eye] }));
        assert_eq!((&found["picked"]["kind"], found["picked"]["size"].as_f64().unwrap()), (&json!("hole"), 28.575));
        found
    };
    let found = pick("Plate A", 1.0, -500.0);
    let first = &found["fits"][0];
    assert_eq!((&first["category"], &first["hits"], &first["how"]), (&json!("bearing"), &json!([]), &json!("in_bore")), "{first}");
    let bearing = fit(&found, "ttb-bearing-1-2-hex");
    assert_eq!((&bearing["joint"]["kind"], (bearing["clearance"].as_f64().unwrap() * 1e3).round()), (&json!("fixed"), 5.0));
    let path = put(&app, &bearing)["path"].clone();
    assert_eq!(leaves(&app).last().unwrap()["path"], path);
    // Flush with the lower face: from 0 up to 7.87
    let z = |l: &Value| (at(l)[2], at(l)[2] + 7.87 * l["matrix"][10].as_f64().unwrap());
    let (a, b) = z(leaves(&app).last().unwrap());
    near([a.min(b), a.max(b), 0.0], [0.0, 7.87, 0.0]);
    put(&app, &fit(&pick("Plate B", 61.0, 500.0), "ttb-bearing-1-2-hex"));

    // A shaft through both bearings gets the length for them and turns
    let found = call(&app, "fits", json!({ "path": path }));
    let shaft = fit(&found, "wcp-hex-shaft-1-2");
    assert_eq!((&shaft["length"], &shaft["joint"]["kind"], &shaft["hits"]), (&json!(75.0), &json!("revolute"), &json!([])), "{shaft}");
    let shaft = put(&app, &shaft)["path"].clone();
    let axis = at(leaves(&app).last().unwrap());
    assert!((axis[0] - 60.0).abs() < 1e-6 && (axis[1] - 50.0).abs() < 1e-6 && (axis[2] + 6.5).abs() < 1e-6 || (axis[2] - 68.5).abs() < 1e-6, "{axis:?}");

    // A wheel with this bore goes between the plates
    let wheel = fit(&call(&app, "fits", json!({ "path": shaft })), "rev-compliant-2in-hex");
    assert_eq!((&wheel["how"], &wheel["joint"]["kind"], &wheel["hits"]), (&json!("on_shaft"), &json!("fixed"), &json!([])), "{wheel}");
    let z = wheel["matrix"][14].as_f64().unwrap();
    assert!(z.min(z + 12.7 * wheel["matrix"][10].as_f64().unwrap()) > 5.9, "{wheel}");
    put(&app, &wheel);
    assert_eq!(call(&app, "undo", json!({}))["undo"].as_array().unwrap().len(), 4);
}

#[test]
fn a_motor_goes_on_the_holes_of_a_plate() {
    use frc_model::*;
    let app = app();
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    let mut part = Part::plate("Motor plate", 100.0, 80.0, 6.0);
    let frame = math::Frame { origin: [0.0, 0.0, 6.0], ..Default::default() };
    let circle = (0..4).map(|n| (45.0 + 90.0 * f64::from(n)).to_radians()).map(|a| [50.0 + 25.4 * a.cos(), 40.0 + 25.4 * a.sin()]).collect();
    part.features.push(Feature::new("Screws", FeatureKind::Hole { frame, points: circle, diameter: 5.1, depth: None, counterbore: None }));
    part.features.push(Feature::new("Boss", FeatureKind::Hole { frame, points: vec![[50.0, 40.0]], diameter: 19.1, depth: None, counterbore: None }));
    let place = Transform { at: [0.0, 0.0, 300.0], ..Transform::turn([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2) };
    call(&app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root, "transform": place } } }));
    let found = call(&app, "fits", json!({ "path": leaf(&app, "Motor plate")["path"] }));
    let kraken = fit(&found, "wcp-kraken-x60");
    assert_eq!((&kraken["holes"], &kraken["how"], &kraken["hits"]), (&json!([4, 11]), &json!("holes"), &json!([])));
    assert!(found["fits"].as_array().unwrap()[..2].iter().any(|f| f["source"]["key"] == "wcp-kraken-x60"), "{found}");
    // On the axis of the boss hole; the plate goes from y -6 to 0 now
    let p = [12, 13, 14].map(|i| kraken["matrix"][i].as_f64().unwrap());
    assert!((p[0] - 50.0).abs() < 1e-6 && (p[2] - 340.0).abs() < 1e-6 && (p[1].abs() < 1e-6 || (p[1] + 6.0).abs() < 1e-6), "{p:?}");
    put(&app, &kraken);
    assert_eq!(call(&app, "overlaps", json!({}))["pairs"], json!([]));
    // The second motor finds the free side only
    let again = fit(&call(&app, "fits", json!({ "path": leaf(&app, "Motor plate")["path"] })), "wcp-kraken-x60");
    let q = again["matrix"][13].as_f64().unwrap();
    assert!((q - p[1]).abs() > 5.0 && again["hits"] == json!([]), "{again}");
}

#[test]
fn a_part_that_is_dragged_has_points_to_snap_to() {
    let app = app();
    gearbox(&app);
    let all = leaves(&app);
    let moving = all.iter().position(|l| l["name"] == "Standoff 1").unwrap();
    let Ok(Reply::Bytes(b)) = app.invoke("snap_points", &json!({ "moving": [moving] })) else { panic!() };
    let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
    let head: Value = serde_json::from_slice(&b[4..4 + n]).unwrap();
    let data: Vec<f32> = b[4 + n..].chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    // The standoff has a bore of 4.1 and an outside of 9.525, each with two ends; the plates have 6 holes with two ends
    assert_eq!((&head["mounts"], &head["faces"][0]), (&json!([4, 2 * 12 + 3 * 4]), &json!(2)), "{head}");
    let want = all.len() * 6 + 13 * 40 + 5 * head["faces"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).sum::<usize>();
    assert_eq!(data.len(), want);
    let first = &data[all.len() * 6..][..13];
    assert!((first[1] - 9.525).abs() < 1e-5 && first[0] == 2.0 && first[12] == moving as f32, "{first:?}");
}
