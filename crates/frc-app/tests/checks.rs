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
fn bumpers_and_game_pieces_are_not_the_robot() {
    let app = app();
    call(&app, "new", json!({ "name": "Robot", "season": 2026 }));
    call(&app, "make", json!({ "id": "swerve_chassis", "fields": {} }));
    let look = || {
        let a = call(&app, "analysis", json!({}));
        let of = |code: &str| a["findings"].as_array().unwrap().iter().find(|f| f["code"] == code).map(|f| f["value"].clone());
        (of("perimeter"), of("extension"), of("start_height"), a["mass"]["mass_without_battery_kg"].clone(), a["mass"]["mass_kg"].as_f64().unwrap())
    };
    let before = look();
    assert!(before.0.is_some());
    call(&app, "make", json!({ "id": "bumper", "fields": {} }));
    let bumpers = look();
    assert_eq!((&bumpers.0, &bumpers.1, &bumpers.3), (&before.0, &before.1, &before.3));
    assert!(bumpers.4 > before.4 + 0.5, "the whole robot is heavier");
    call(&app, "make", json!({ "id": "field", "fields": {}, "at": { "at": [2000, 0, 0], "rotation": [0, 0, 0, 1] } }));
    assert_eq!(look(), bumpers);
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

fn run(app: &Arc<App>, command: Value) -> Value {
    call(app, "run", json!({ "command": command }))
}

fn root(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))["document"]["root"].clone()
}

/// A part with one item of it in the robot; gives the item
fn add(app: &Arc<App>, name: &str, material: &str, features: Value, at: [f64; 3]) -> Value {
    let features: Vec<Value> = features.as_array().unwrap().iter().map(|f| { let mut f = f.clone(); f["name"] = json!("Step"); f }).collect();
    let part = json!({ "name": name, "material": material, "features": features });
    run(app, json!({ "do": "put_part", "part": part, "place": { "assembly": root(app), "transform": { "at": at, "rotation": [0, 0, 0, 1] } } }))["touched"][1].clone()
}

fn component(app: &Arc<App>, key: &str, name: &str, at: [f64; 3], rotation: [f64; 4]) -> Value {
    let instance = json!({ "name": name, "source": { "type": "component", "key": key }, "transform": { "at": at, "rotation": rotation } });
    run(app, json!({ "do": "put_instance", "assembly": root(app), "instance": instance }))["touched"][0].clone()
}

fn join(app: &Arc<App>, joint: Value) -> Value {
    run(app, json!({ "do": "put_joint", "assembly": root(app), "joint": joint }))["touched"][0].clone()
}

const FLAT: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

fn base() -> Value {
    json!({ "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0] })
}

/// A block with its middle on the Z axis and its lower face at `z`
fn block_at(z: f64, size: [f64; 3]) -> Value {
    json!({ "type": "box", "frame": { "origin": [-size[0] / 2.0, -size[1] / 2.0, z], "z": [0, 0, 1], "x": [1, 0, 0] }, "size": size, "mode": "add" })
}

fn block(size: [f64; 3]) -> Value {
    block_at(0.0, size)
}

fn gear(teeth: u32) -> Value {
    json!([{ "type": "gear", "frame": base(), "teeth": teeth, "module_mm": 1.27, "width": 12.7, "pressure_angle": 20, "bore": { "shape": "hex", "across_flats": 12.7 } }])
}

/// The issues with this code
fn issues(app: &Arc<App>, code: &str) -> Vec<Value> {
    call(app, "works", json!({}))["issues"].as_array().unwrap().iter().filter(|i| i["code"] == code).cloned().collect()
}

/// The only issue with this code
fn one(app: &Arc<App>, code: &str) -> Value {
    let found = issues(app, code);
    assert_eq!(found.len(), 1, "{code}: {}", call(app, "works", json!({}))["issues"]);
    found[0].clone()
}

/// Runs the repair of the only issue, and the issue is gone
fn repair(app: &Arc<App>, code: &str) {
    run(app, one(app, code)["fix"]["command"].clone());
    assert_eq!(issues(app, code), Vec::<Value>::new());
}

#[test]
fn gears_and_chains_need_the_right_distance_plane_and_ratio() {
    let app = app();
    let frame = add(&app, "Frame", "aluminium_6061", json!([block([300.0, 200.0, 6.0])]), [0.0, 0.0, -20.0]);
    // 20 and 40 teeth of module 1.27 mesh at 38.1 mm
    let a = add(&app, "Gear 20", "steel", gear(20), [0.0; 3]);
    let b = add(&app, "Gear 40", "steel", gear(40), [38.6, 0.0, 0.0]);
    assert_eq!(one(&app, "gear_far")["args"], json!(["Gear 20", "Gear 40", 38.6, 38.1]));
    let step = |by: [f64; 3]| run(&app, json!({ "do": "move", "assembly": root(&app), "instances": [b], "by": { "at": by, "rotation": FLAT } }));
    step([-0.6, 0.0, 0.0]);
    assert_eq!((one(&app, "gear_near")["args"][2].as_f64(), issues(&app, "gear_far").len()), (Some(38.0), 0));
    // With a wider limit it is right
    run(&app, json!({ "do": "set_data", "key": "check_limits", "value": { "gear_near_mm": 0.2 } }));
    assert_eq!(issues(&app, "gear_near").len(), 0);
    run(&app, json!({ "do": "set_data", "key": "check_limits", "value": null }));
    step([0.1, 0.0, 6.0]);
    // 6.7 of 12.7 mm meet; the repair brings it back
    assert_eq!(one(&app, "gear_plane")["args"], json!(["Gear 20", "Gear 40", 6.0]));
    repair(&app, "gear_plane");
    near(at(&leaf(&app, "Gear 40")), [38.1, 0.0, 0.0]);

    let turn = |child: &Value, x: f64| join(&app, json!({ "name": "Turn", "kind": "revolute", "parent": frame, "child": child, "origin": [x, 0, 0], "axis": [0, 0, 1] }));
    let (ja, jb) = (turn(&a, 0.0), turn(&b, 38.1));
    assert_eq!(one(&app, "gear_loose")["args"], json!(["Gear 20", "Gear 40", -0.5, null]));
    repair(&app, "gear_loose");
    let joints = call(&app, "state", json!({}))["document"]["assemblies"][0]["joints"].clone();
    let follower = joints.as_array().unwrap().iter().find(|j| j["id"] == jb).unwrap().clone();
    assert_eq!(follower["follows"], json!({ "joint": ja, "ratio": -0.5 }));
    let mut wrong = follower;
    wrong["follows"]["ratio"] = json!(0.5);
    join(&app, wrong);
    assert_eq!(one(&app, "gear_ratio")["args"][3], json!(0.5));
    repair(&app, "gear_ratio");

    // Number 25 chain with 16 teeth on both sides: 127 mm has 56 links, 133.35 mm has 58
    let sprocket = json!([{ "type": "sprocket", "frame": base(), "teeth": 16, "pitch": 6.35, "roller": 3.3, "width": 2.8, "bore": { "shape": "none" } }]);
    add(&app, "Sprocket A", "steel", sprocket.clone(), [0.0, 100.0, 0.0]);
    assert_eq!(one(&app, "sprocket_alone")["args"], json!(["Sprocket A"]));
    add(&app, "Sprocket B", "steel", sprocket, [130.0, 100.0, 0.0]);
    assert_eq!(one(&app, "chain_length")["args"], json!(["Sprocket A", "Sprocket B", 130.0, 127.0, 133.35, 56.94]));
}

#[test]
fn loose_parts_and_screws_are_found_and_repaired() {
    let app = app();
    let hole = json!({ "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[0, 0]], "diameter": 5.1, "depth": null });
    let plate = |name: &str, size: f64, z: f64| add(&app, name, "aluminium_6061", json!([block([size, 60.0, 6.0]), hole]), [0.0, 0.0, z]);
    let low = plate("Lower", 120.0, 0.0);
    plate("Upper", 60.0, 6.0);
    let far = add(&app, "Far", "aluminium_6061", json!([block([10.0; 3])]), [500.0, 0.0, 0.0]);
    let i = one(&app, "floating");
    assert_eq!((&i["args"], i["items"].as_array().unwrap().len()), (&json!([2, "Robot", "Lower", 1]), 2));
    run(&app, i["fix"]["command"].clone());
    // Now only the part that touches nothing is left, and nobody can repair that
    let i = one(&app, "floating");
    assert_eq!((&i["items"], &i["fix"]), (&json!([[far]]), &json!(null)));
    let joints = call(&app, "state", json!({}))["document"]["assemblies"][0]["joints"].clone();
    assert_eq!((joints.as_array().unwrap().len(), &joints[0]["parent"], &joints[0]["kind"]), (1, &low, &json!("fixed")));

    // 12 mm of plate, a nut of 6.325 mm and one turn need more than 19.1 mm
    component(&app, "wcp-shcs-10-32-0500", "Screw", [0.0, 0.0, 12.0], FLAT);
    assert_eq!(one(&app, "no_nut")["args"][0], "Screw");
    run(&app, one(&app, "no_nut")["fix"]["command"].clone());
    let all = leaves(&app);
    assert_eq!(issues(&app, "screw_short").len() + issues(&app, "no_nut").len() + issues(&app, "screw_long").len(), 0, "{all:?}");
    near(at(all.last().unwrap()), [0.0; 3]);
    // The same nut with a screw that is too short, and one that is too long
    let screw = all.iter().find(|l| l["name"].as_str().unwrap().contains("10-32") && at(l)[2] == 12.0).unwrap().clone();
    let swap = |key: &str| {
        let instance = json!({ "id": screw["path"][0], "name": "Screw", "source": { "type": "component", "key": key }, "transform": { "at": [0, 0, 12], "rotation": FLAT } });
        run(&app, json!({ "do": "put_instance", "assembly": root(&app), "instance": instance }));
    };
    swap("wcp-shcs-10-32-0500");
    assert_eq!(one(&app, "screw_short")["args"], json!(["Screw", 12.7, 19.1]));
    repair(&app, "screw_short");
    swap("wcp-shcs-10-32-2000");
    assert_eq!(one(&app, "screw_long")["args"][1], json!(32.5));
    repair(&app, "screw_long");
    // Something above the head and below the nut
    for (n, z) in [("Lid", 25.0), ("Floor", -30.0)] {
        assert_eq!(issues(&app, "no_wrench").len(), 0);
        add(&app, n, "aluminium_6061", json!([block([60.0, 60.0, 3.0])]), [0.0, 0.0, z]);
    }
    assert_eq!(one(&app, "no_wrench")["limit"], "wrench_mm");
}

#[test]
fn holes_near_an_edge_and_prints_that_hang() {
    let app = app();
    // 7 and 8 mm from the edge with a hole of 5: the limit is 1.5 × 5 = 7.5
    let hole = json!({ "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[43, 0], [-42, 0]], "diameter": 5.0, "depth": null });
    add(&app, "Plate", "aluminium_6061", json!([block([100.0, 60.0, 6.0]), hole]), [0.0; 3]);
    let i = one(&app, "hole_edge");
    assert_eq!((&i["args"], &i["limit"]), (&json!(["Plate", 1, 5.0, 7.0, 7.5]), &json!("edge_diameters")));
    // A table with one leg in the middle prints on its top, but a double table does not print on any side
    let (top, leg) = ([60.0, 60.0, 5.0], [10.0, 10.0, 30.0]);
    add(&app, "Table", "pla", json!([block_at(0.0, top), block_at(5.0, leg)]), [200.0, 0.0, 0.0]);
    assert_eq!(issues(&app, "print_overhang").len(), 0);
    add(&app, "Bobbin", "pla", json!([block_at(0.0, top), block_at(5.0, leg), block_at(35.0, top)]), [400.0, 0.0, 0.0]);
    // On an end the other top hangs: 60² - 10² mm². On a side: the lower sides of the leg, 10 × 30 mm².
    assert_eq!(one(&app, "print_overhang")["args"], json!(["Bobbin", 3.0, 45.0]));
    add(&app, "Long", "petg", json!([block([300.0, 20.0, 5.0])]), [0.0, 300.0, 0.0]);
    assert_eq!(one(&app, "print_large")["args"], json!(["Long", 300.0, 256.0]));
}

#[test]
fn mechanisms_wheels_swerve_and_devices_are_checked() {
    let app = app();
    call(&app, "new", json!({ "name": "Checks", "season": 2026 }));
    call(&app, "template", json!({ "template": { "template": "swerve_chassis", "length_mm": 700, "width_mm": 650, "module": "sds-mk4i", "motor": "wcp-kraken-x60" } }));
    let all = call(&app, "works", json!({}));
    let has = |code: &str| all["issues"].as_array().unwrap().iter().any(|i| i["code"] == code);
    for code in ["no_battery", "no_breaker", "no_distribution", "no_controller", "no_radio", "no_light"] {
        assert!(has(code), "{code}: {all}");
    }
    assert!(!has("few_controllers") && !has("wheel_high") && !has("swerve_tilted") && !has("below_wheels"), "{all}");
    assert_eq!(one(&app, "no_battery")["rule"], "R601");
    repair(&app, "no_battery");
    // One module on its side, and one module 5 mm too high
    let modules: Vec<Value> = leaves(&app).into_iter().filter(|l| l["path"].as_array().unwrap().len() == 2 && l["name"].as_str().unwrap().to_lowercase().contains("module")).collect();
    assert_eq!(modules.len(), 4, "{modules:?}");
    let assembly = call(&app, "state", json!({}))["document"]["assemblies"].as_array().unwrap().iter()
        .find(|a| a["instances"].as_array().unwrap().iter().any(|i| i["id"] == modules[0]["path"][1])).unwrap()["id"].clone();
    let step = |n: usize, by: Value| run(&app, json!({ "do": "move", "assembly": assembly, "instances": [modules[n]["path"][1]], "by": by }));
    step(0, json!({ "at": [0, 0, 5], "rotation": FLAT }));
    assert_eq!(one(&app, "wheel_high")["args"][1], json!(5.0));
    step(0, json!({ "at": [0, 0, -5], "rotation": FLAT }));
    let before = at(&modules[1]);
    let turn = serde_json::to_value(frc_model::Transform::turn_about(before, [1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2)).unwrap();
    step(1, turn);
    assert_eq!(one(&app, "swerve_tilted")["args"][1], json!(90.0));
    repair(&app, "swerve_tilted");
    let now = leaves(&app).into_iter().find(|l| l["path"] == modules[1]["path"]).unwrap();
    near(at(&now), before);
    assert!((now["matrix"][10].as_f64().unwrap() - 1.0).abs() < 1e-9);

    // An elevator that its motor cannot lift, with a slider without limits
    let a = add(&app, "Mast", "aluminium_6061", json!([block([40.0, 40.0, 600.0])]), [0.0, 0.0, 100.0]);
    let b = add(&app, "Carriage", "aluminium_6061", json!([block([60.0, 60.0, 40.0])]), [80.0, 0.0, 100.0]);
    let joint = join(&app, json!({ "name": "Lift", "kind": "slider", "parent": a, "child": b, "origin": [0, 0, 0], "axis": [0, 0, 1] }));
    let m = json!({ "name": "Lift", "motor": "rev-neo-550", "motors": 1, "ratio": 1.0, "efficiency": 0.9, "current_limit_a": 40, "joint": joint,
        "type": "elevator", "spool_diameter_mm": 40, "load_kg": 12, "travel_mm": 500, "stages": 1 });
    run(&app, json!({ "do": "put_mechanism", "mechanism": m }));
    let i = one(&app, "motor_stalls");
    assert_eq!((&i["level"], &i["args"][0]), (&json!("error"), &json!("Lift")));
    repair(&app, "motor_stalls");
    assert_eq!(issues(&app, "ratio_low").len() + issues(&app, "ratio_high").len() + issues(&app, "motor_weak").len(), 0);
    assert_eq!(one(&app, "slider_limits")["args"], json!(["Lift"]));
    repair(&app, "slider_limits");
    // A motor of this kind needs a motor controller, and nothing is on its shaft
    component(&app, "rev-neo-550", "Lonely", [300.0, 0.0, 800.0], FLAT);
    assert_eq!(one(&app, "few_controllers")["args"], json!([1, 0]));
    assert_eq!(one(&app, "motor_free")["args"], json!(["Lonely"]));
}

#[test]
fn a_shaft_needs_two_bearings() {
    let app = app();
    let put = |key: &str, z: f64| component(&app, key, key, [0.0, 0.0, z], FLAT);
    let instance = json!({ "name": "Shaft", "source": { "type": "component", "key": "wcp-hex-shaft-1-2", "length": 100 }, "transform": { "at": [0, 0, 0], "rotation": FLAT } });
    run(&app, json!({ "do": "put_instance", "assembly": root(&app), "instance": instance }));
    assert_eq!(one(&app, "shaft_bearings")["args"], json!(["Shaft", 0]));
    put("ttb-bearing-1-2-hex", 10.0);
    assert_eq!(one(&app, "shaft_bearings")["args"], json!(["Shaft", 1]));
    put("ttb-bearing-1-2-hex", 80.0);
    assert_eq!(issues(&app, "shaft_bearings").len(), 0);
}

fn slider(parent: &Value, child: &Value, name: &str, limits: Value) -> Value {
    json!({ "name": name, "kind": "slider", "parent": parent, "child": child, "origin": [0, 0, 0], "axis": [1, 0, 0], "limits": limits })
}

fn close(a: &Value, b: f64, by: f64) {
    assert!((a.as_f64().unwrap() - b).abs() < by, "{a} is not {b}");
}

#[test]
fn moving_parts_that_hit_each_other_are_found() {
    let app = app();
    let cube = || json!([block([40.0; 3])]);
    let base = add(&app, "Base", "aluminium_6061", json!([block([900.0, 40.0, 5.0])]), [0.0, 0.0, -10.0]);
    let a = add(&app, "Carriage", "aluminium_6061", cube(), [0.0; 3]);
    add(&app, "Wall", "aluminium_6061", json!([block([20.0, 100.0, 60.0])]), [190.0, 0.0, 0.0]);
    let drive = join(&app, slider(&base, &a, "Slide", json!([0, 300])));
    let found = call(&app, "collisions", json!({}));
    let hit = &found["hits"][0];
    assert_eq!((&found["count"], &hit["now"]), (&json!(1), &json!(false)), "{found}");
    assert!(hit["names"].to_string().contains("Carriage") && hit["names"].to_string().contains("Wall"));
    // The front of the carriage is at 20 mm and the wall is from 180 to 200 mm
    close(&hit["ranges"][0][0], 160.0, 0.03);
    close(&hit["ranges"][0][1], 220.0, 0.03);
    close(&hit["values"][drive.as_str().unwrap()], 160.0, 0.03);
    close(&hit["point"][0], 180.0, 0.03);
    // The second time everything is known
    let again = call(&app, "collisions", json!({}));
    assert_eq!((&again["known"], &again["hits"]), (&again["pairs"], &found["hits"]));

    // A carriage that follows the other way: 260 mm between them, so they meet in the middle at 130
    let b = add(&app, "Follower", "aluminium_6061", cube(), [300.0, 100.0, 0.0]);
    let c = add(&app, "Long arm", "aluminium_6061", json!([block([40.0, 140.0, 5.0])]), [300.0, 50.0, 10.0]);
    join(&app, json!({ "name": "F", "kind": "fixed", "parent": b, "child": c }));
    let mut j = slider(&base, &b, "Mirror", json!(null));
    j["follows"] = json!({ "joint": drive, "ratio": -1.0 });
    join(&app, j);
    let found = call(&app, "collisions", json!({}));
    let hit = found["hits"].as_array().unwrap().iter().find(|h| h["names"].to_string().contains("Carriage") && h["names"].to_string().contains("Long arm")).unwrap_or_else(|| panic!("{found}")).clone();
    close(&hit["ranges"][0][0], 130.0, 0.03);
    // The arm also goes through the wall: its side at 280 meets 200 at 80
    let wall = found["hits"].as_array().unwrap().iter().find(|h| h["names"].to_string().contains("Wall") && h["names"].to_string().contains("Long arm")).unwrap().clone();
    close(&wall["ranges"][0][0], 80.0, 0.03);
    assert!(found["known"].as_u64().unwrap() >= 1 && found["known"].as_u64() < found["pairs"].as_u64(), "{found}");
}

#[test]
fn a_turning_arm_and_two_joints_together() {
    let app = app();
    // The arm is 200 mm long and 20 mm wide; it starts on the axis
    let base = add(&app, "Base", "aluminium_6061", json!([block([30.0, 30.0, 5.0])]), [0.0, 0.0, -20.0]);
    let bar = json!({ "type": "box", "frame": { "origin": [0, -10, 0], "z": [0, 0, 1], "x": [1, 0, 0] }, "size": [200, 20, 10], "mode": "add" });
    let arm = add(&app, "Arm", "aluminium_6061", json!([bar]), [0.0; 3]);
    let post = add(&app, "Post", "aluminium_6061", json!([block([40.0, 40.0, 60.0])]), [0.0, 120.0, -20.0]);
    let turn = join(&app, json!({ "name": "Turn", "kind": "revolute", "parent": base, "child": arm, "origin": [0, 0, 0], "axis": [0, 0, 1], "limits": [0, 180] }));
    let hit = call(&app, "collisions", json!({}))["hits"][0].clone();
    // The corner of the post at (20, 100) is 10 mm beside the middle of the arm
    let (r, phi) = (20f64.hypot(100.0), 100f64.atan2(20.0));
    let angle = (phi - (10.0 / r).asin()).to_degrees();
    close(&hit["ranges"][0][0], angle, 0.03);
    close(&hit["ranges"][0][1], 180.0 - angle, 0.03);
    // The post goes away on a slider, so only some positions of both joints are bad
    let slide = join(&app, slider(&base, &post, "Side", json!([0, 400])));
    let hit = call(&app, "collisions", json!({}))["hits"][0].clone();
    assert_eq!(hit["values"].as_object().unwrap().len(), 2);
    let share = hit["share"].as_f64().unwrap();
    assert!((0.05..0.35).contains(&share), "{hit}");
    // In the position of the answer they touch, and a little before they do not
    let (t, x) = (hit["values"][turn.as_str().unwrap()].as_f64().unwrap(), hit["values"][slide.as_str().unwrap()].as_f64().unwrap());
    // The corner of the post is exactly on the side of the arm
    let gap = 100.0 * t.to_radians().cos() - (20.0 + x) * t.to_radians().sin() - 10.0;
    assert!(gap.abs() < 0.1, "{t} {x} {gap}");
}

#[test]
fn it_says_what_holds_a_part() {
    let app = app();
    let codes = |path: &Value| call(&app, "why", json!({ "path": path }))["reasons"].as_array().unwrap().iter().map(|r| r["code"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let hole = json!({ "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[0, 0], [40, 0]], "diameter": 5.1, "depth": null });
    let low = add(&app, "Lower", "aluminium_6061", json!([block([120.0, 60.0, 6.0]), hole]), [0.0; 3]);
    let up = add(&app, "Upper", "aluminium_6061", json!([block([120.0, 60.0, 6.0]), hole]), [0.0, 0.0, 6.0]);
    assert_eq!(codes(&json!([up])), ["no_joint"]);
    let fixed = join(&app, json!({ "name": "F", "kind": "fixed", "parent": low, "child": up }));
    assert_eq!(codes(&json!([up])), ["only_fixed"]);
    run(&app, json!({ "do": "delete_joint", "assembly": root(&app), "joint": fixed }));
    // It turns about the first hole
    let mut turn = json!({ "name": "Turn", "kind": "revolute", "parent": low, "child": up, "origin": [0, 0, 0], "axis": [0, 0, 1], "limits": [0, 0] });
    turn["id"] = join(&app, turn.clone());
    assert_eq!(codes(&json!([up])), ["no_range"]);
    turn["limits"] = json!([-90, 90]);
    join(&app, turn);
    component(&app, "wcp-shcs-10-32-1000", "Pivot", [0.0, 0.0, 12.0], FLAT);
    assert_eq!(codes(&json!([up])), ["can_move"]);
    component(&app, "wcp-shcs-10-32-1000", "Lock", [40.0, 0.0, 12.0], FLAT);
    let r = call(&app, "why", json!({ "path": [up] }))["reasons"].clone();
    assert_eq!(r[0]["args"], json!(["Lock", "Upper", "Lower"]), "{r}");
    assert_eq!(r[0]["code"], "pin");

    // A block that stands on one side stops one direction
    let app = app_with_stop();
    let path = json!(leaf(&app, "Carriage")["path"]);
    let r = call(&app, "why", json!({ "path": path }))["reasons"].clone();
    assert_eq!((&r[0]["code"], &r[0]["args"], &r[1]["code"]), (&json!("stops_up"), &json!(["Carriage", "Stop", "Slide"]), &json!("can_move")), "{r}");
}

fn app_with_stop() -> Arc<App> {
    let app = app();
    let base = add(&app, "Base", "aluminium_6061", json!([block([300.0, 40.0, 5.0])]), [0.0, 0.0, -10.0]);
    let a = add(&app, "Carriage", "aluminium_6061", json!([block([40.0; 3])]), [0.0; 3]);
    add(&app, "Stop", "aluminium_6061", json!([block([40.0; 3])]), [40.0, 0.0, 0.0]);
    join(&app, slider(&base, &a, "Slide", json!([-50, 50])));
    app
}

#[test]
fn a_shaft_in_two_bearings_gets_its_joint() {
    let app = app();
    let instance = json!({ "name": "Shaft", "source": { "type": "component", "key": "wcp-hex-shaft-1-2", "length": 100 }, "transform": { "at": [5, 0, 0], "rotation": FLAT } });
    let shaft = run(&app, json!({ "do": "put_instance", "assembly": root(&app), "instance": instance }))["touched"][0].clone();
    let bearing = component(&app, "ttb-bearing-1-2-hex", "Bearing A", [5.0, 0.0, 10.0], FLAT);
    let other = component(&app, "ttb-bearing-1-2-hex", "Bearing B", [5.0, 0.0, 80.0], FLAT);
    let wheel = add(&app, "Gear", "steel", gear(20), [5.0, 0.0, 40.0]);
    let why = call(&app, "why", json!({ "path": [shaft] }))["reasons"].clone();
    assert_eq!((&why[0]["code"], &why[0]["fix"]["label"]), (&json!("no_joint"), &json!("Let it turn")));
    let list = call(&app, "suggest_joints", json!({}))["joints"].clone();
    assert_eq!((list.as_array().unwrap().len(), &list[0]["args"]), (1, &json!(["Shaft", 2, 1])));
    run(&app, list[0]["fix"]["command"].clone());
    assert_eq!(call(&app, "suggest_joints", json!({}))["joints"], json!([]));
    let joints = call(&app, "state", json!({}))["document"]["assemblies"][0]["joints"].clone();
    let turning = joints.as_array().unwrap().iter().find(|j| j["child"] == shaft).unwrap();
    assert!(turning["kind"] == "revolute" && (turning["parent"] == bearing || turning["parent"] == other), "{turning}");
    // The gear turns with the shaft about its own middle
    let moved = call(&app, "scene", json!({ "values": { turning["id"].as_str().unwrap(): 90 } }));
    let m = moved["leaves"].as_array().unwrap().iter().find(|l| l["path"] == json!([wheel])).unwrap()["matrix"].clone();
    assert!((m[1].as_f64().unwrap().abs() - 1.0).abs() < 1e-9 && (m[12].as_f64().unwrap() - 5.0).abs() < 1e-6 && m[13].as_f64().unwrap().abs() < 1e-6, "{m}");
}

#[test]
fn targets_say_which_position_reaches_them() {
    let app = app();
    call(&app, "new", json!({ "name": "Reach", "season": 2026 }));
    // A carriage of 40 mm on a mast, from the floor up to 1000 mm more, and an arm of 300 mm on it
    let mast = add(&app, "Mast", "aluminium_6061", json!([block([40.0, 40.0, 500.0])]), [0.0; 3]);
    let lift = add(&app, "Carriage", "aluminium_6061", json!([block([40.0; 3])]), [40.0, 0.0, 100.0]);
    let up = join(&app, json!({ "name": "Lift", "kind": "slider", "parent": mast, "child": lift, "origin": [0, 0, 0], "axis": [0, 0, 1], "limits": [0, 1000] }));
    let up = up.as_str().unwrap();
    let get = |args: Value, id: &str| call(&app, "targets", args)["targets"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
    let rung = get(json!({}), "mid_rung");
    // The upper side is at 140 mm; the lower side of the pipe is at 44.17 in
    assert_eq!((&rung["reached"], &rung["item"]), (&json!(true), &json!("Carriage")));
    close(&rung["values"][up], 44.17 * 25.4 - 140.0, 0.05);
    // The high rung is 439.1 mm above the end of the way
    let rung = get(json!({}), "high_rung");
    assert_eq!(rung["reached"], false);
    close(&rung["miss"], 62.17 * 25.4 - 1140.0, 0.01);
    close(&rung["values"][up], 1000.0, 1e-6);
    // The robot is 500 mm high and goes under the trench, but not with the carriage up
    assert_eq!(get(json!({}), "trench")["reached"], true);
    let trench = get(json!({ "values": { up: 900 } }), "trench");
    assert!(trench["reached"] == true && trench["values"][up].as_f64().unwrap() <= 22.25 * 25.4 - 140.0 + 0.1, "{trench}");

    // Own targets: 200 mm outside the frame needs the arm
    let bar = json!({ "type": "box", "frame": { "origin": [0, -10, -10], "z": [0, 0, 1], "x": [1, 0, 0] }, "size": [300, 20, 20], "mode": "add" });
    let arm = add(&app, "Arm", "aluminium_6061", json!([bar]), [60.0, 0.0, 120.0]);
    join(&app, json!({ "name": "Turn", "kind": "revolute", "parent": lift, "child": arm, "origin": [20, 0, 20], "axis": [0, -1, 0], "limits": [-90, 90] }));
    let own = json!([{ "id": "own", "name": "Shelf", "kind": "reach", "low": 800, "high": 820, "out": 200 }]);
    run(&app, json!({ "do": "set_data", "key": "targets", "value": own }));
    let shelf = get(json!({ "path": [arm] }), "own");
    assert_eq!((&shelf["reached"], shelf["values"].as_object().unwrap().len()), (&json!(true), 2), "{shelf}");
    let far = get(json!({ "path": [lift] }), "own");
    assert_eq!(far["reached"], false, "{far}");
    run(&app, json!({ "do": "set_data", "key": "targets", "value": [{ "id": "own", "name": "Too far", "kind": "reach", "low": 800, "high": 820, "out": 2000 }] }));
    let far = get(json!({ "path": [arm] }), "own");
    assert!(far["reached"] == false && far["miss"].as_f64().unwrap() > 1000.0, "{far}");
}

fn failure(app: &Arc<App>, name: &str, args: Value) -> String {
    match app.invoke(name, &args) {
        Err(e) => e,
        Ok(_) => panic!("{name} has no fault"),
    }
}

#[test]
fn a_plate_with_holes_has_the_stress_of_a_beam() {
    let app = app();
    // 300 x 40 x 6 mm with two held holes and one with the force
    let hole = json!({ "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[-140, 10], [-140, -10], [140, 0]], "diameter": 5.0, "depth": null });
    let path = add(&app, "Lever", "aluminium_6061", json!([block([300.0, 40.0, 6.0]), hole.clone()]), [0.0; 3]);
    let id = call(&app, "state", json!({}))["document"]["assemblies"][0]["instances"].as_array().unwrap().iter().find(|i| i["id"] == path).unwrap()["source"]["id"].clone();
    let side = call(&app, "plate_strength", json!({ "part": id }));
    assert_eq!((side["holes"].as_array().unwrap().len(), side["loops"].as_array().unwrap().len()), (3, 4));
    close(&side["thickness"], 6.0, 1e-4);
    assert!(side["holes"].as_array().unwrap().iter().all(|h| (h["diameter"].as_f64().unwrap() - 5.0).abs() < 0.03), "{side}");
    // Along the long side of the plate: which hole is alone there
    let at = |n: usize| -> [f64; 2] { serde_json::from_value(side["holes"][n]["at"].clone()).unwrap() };
    let long = usize::from((at(0)[1] - at(1)[1]).abs().max((at(1)[1] - at(2)[1]).abs()) > 200.0);
    let alone = (0..3).find(|n| (0..3).all(|m| m == *n || (at(m)[long] - at(*n)[long]).abs() > 200.0)).unwrap();
    let held: Vec<usize> = (0..3).filter(|n| *n != alone).collect();
    let run = |force: [f64; 3]| call(&app, "plate_strength", json!({ "part": id, "held": held, "loaded": [alone], "force": force }))["result"].clone();
    // 100 N across, 280 mm from the held holes: M / W = 28000 / (6 * 40² / 6) = 17.5 MPa, more at the holes
    let mut across = [0.0; 3];
    across[1 - long] = 100.0;
    let r = run(across);
    let stress = r["stress_mpa"].as_f64().unwrap();
    assert!((17.0..70.0).contains(&stress), "{stress}");
    // Bending of a beam: F L³ / (3 E I) = 100 * 280³ / (3 * 68900 * 32000) = 0.332 mm, and a little more because the holes are soft
    let bend = r["deflection_mm"].as_f64().unwrap();
    assert!((0.32..0.45).contains(&bend), "{bend}");
    close(&r["bearing_mpa"], 100.0 / 30.0, 0.05);
    // Out of the plane it is (40 / 6)² = 44 times softer
    let out = run([0.0, 0.0, 100.0]);
    assert!((12.0..20.0).contains(&out["deflection_mm"].as_f64().unwrap()) && out["bearing_mpa"] == 0.0, "{}", out["deflection_mm"]);
    // Two times the force, two times the stress
    close(&run(across.map(|v| v * 2.0))["stress_mpa"], stress * 2.0, 1e-6);
    // A pocket of 200 x 28 mm leaves two bars of 6 mm: it is an outline and not a hole, and the lever gets much softer
    let pocket = json!({ "type": "box", "frame": { "origin": [-100, -14, -1], "z": [0, 0, 1], "x": [1, 0, 0] }, "size": [200, 28, 8], "mode": "cut" });
    let light = add(&app, "Light", "aluminium_6061", json!([block([300.0, 40.0, 6.0]), hole, pocket]), [0.0, 100.0, 0.0]);
    let light = call(&app, "state", json!({}))["document"]["assemblies"][0]["instances"].as_array().unwrap().iter().find(|i| i["id"] == light).unwrap()["source"]["id"].clone();
    let all = call(&app, "plate_strength", json!({ "part": light, "held": held, "loaded": [alone], "force": across }));
    assert_eq!((all["holes"].as_array().unwrap().len(), all["loops"].as_array().unwrap().len()), (3, 5));
    // The bars bend like the legs of a frame: F L³ / (2 * 12 E I) = 100 * 200³ / (24 * 68900 * 108) = 4.48 mm
    let soft = all["result"]["deflection_mm"].as_f64().unwrap();
    assert!((4.4..5.6).contains(&soft), "{soft}");
    assert!(failure(&app, "plate_strength", json!({ "part": id, "held": held, "loaded": [], "force": across })).contains("choose the holes"));
    let cube = add(&app, "Cube", "aluminium_6061", json!([block([40.0; 3])]), [0.0, 200.0, 0.0]);
    let id = call(&app, "state", json!({}))["document"]["assemblies"][0]["instances"].as_array().unwrap().iter().find(|i| i["id"] == cube).unwrap()["source"]["id"].clone();
    assert!(failure(&app, "plate_strength", json!({ "part": id })).contains("too thick"));
}

#[test]
fn a_frame_of_tubes_carries_a_force() {
    let app = app();
    let tube = |length: f64| json!([{ "type": "tube", "frame": base(), "width": 25.4, "height": 50.8, "wall": 3.175, "length": length }]);
    // A column of 400 mm that is held by a stiff foot, and a beam on its top that goes out along X
    let foot = add(&app, "Foot", "steel", json!([block([80.0, 80.0, 40.0])]), [0.0, 0.0, -40.0]);
    add(&app, "Column", "aluminium_6061", tube(400.0), [0.0; 3]);
    let part = json!({ "name": "Beam", "material": "aluminium_6061", "features": [{ "name": "T", "type": "tube", "frame": { "origin": [0, 0, 0], "z": [1, 0, 0], "x": [0, 1, 0] }, "width": 25.4, "height": 50.8, "wall": 3.175, "length": 300 }] });
    run(&app, json!({ "do": "put_part", "part": part, "place": { "assembly": root(&app), "transform": { "at": [-12.7, 0, 425.4], "rotation": FLAT } } }));
    let end = add(&app, "Weight", "steel", json!([block([10.0, 40.0, 60.0])]), [292.3, 0.0, 395.4]);
    assert!(failure(&app, "frame_strength", json!({})).contains("choose the parts"));
    run(&app, json!({ "do": "set_data", "key": "loads", "value": { "held": [[foot]], "forces": [{ "path": [end], "force": [0, 0, -200] }] } }));
    let r = call(&app, "frame_strength", json!({}));
    let member = |name: &str| r["members"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap_or_else(|| panic!("{r}")).clone();
    // The column gets 200 N * 292.3 mm over its whole length, and 200 N along it
    let (beam, column) = (member("Beam"), member("Column"));
    close(&column["bending_nm"], 200.0 * 0.2923, 0.1);
    close(&column["along_n"], 200.0, 0.01);
    close(&beam["bending_nm"], 200.0 * 0.2923, 0.2);
    // Along X the column has its flat side of 25.4 mm: I = 43144 mm⁴, M c / I + F / A
    let i = (50.8 * 25.4f64.powi(3) - 44.45 * 19.05f64.powi(3)) / 12.0;
    let stress = 58_460.0 * 12.7 / i + 200.0 / (25.4 * 50.8 - 19.05 * 44.45);
    close(&column["stress_mpa"], stress, 0.05);
    close(&column["safety"], 276.0 / stress, 0.1);
    assert_eq!(r["members"][0]["name"], "Column");
    // Top of the column: M L² / (2 E I)
    let top = 58_460.0 * 400f64.powi(2) / (2.0 * 68_900.0 * i);
    close(&column["moved_mm"], top, 0.05 * top);
    // Something that hangs in the air cannot carry a force
    let air = add(&app, "Air", "steel", json!([block([10.0; 3])]), [900.0, 0.0, 0.0]);
    run(&app, json!({ "do": "set_data", "key": "loads", "value": { "held": [[foot]], "forces": [{ "path": [air], "force": [0, 0, -200] }] } }));
    assert!(failure(&app, "frame_strength", json!({})).contains("is not joined"));
    // A joint of the project holds it too
    join(&app, json!({ "name": "Hold", "kind": "fixed", "parent": end, "child": air }));
    assert_eq!(call(&app, "frame_strength", json!({}))["members"][0]["name"], "Column");
}

#[test]
fn screws_share_the_force_of_a_joint() {
    let app = app();
    // A bar hangs on two screws at a held plate, and the force is 100 mm beside them
    let wall_hole = json!({ "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[-20, 0], [20, 0]], "diameter": 5.0, "depth": null });
    let wall = add(&app, "Wall", "steel", json!([block([80.0, 80.0, 6.0]), wall_hole]), [0.0; 3]);
    let bar = json!({ "type": "box", "frame": { "origin": [-40, -10, 0], "z": [0, 0, 1], "x": [1, 0, 0] }, "size": [240, 20, 6], "mode": "add" });
    add(&app, "Bar", "aluminium_6061", json!([bar, wall_hole]), [0.0, 0.0, 6.0]);
    let end = add(&app, "Hook", "steel", json!([block([10.0, 10.0, 10.0])]), [100.0, 0.0, 12.0]);
    for x in [-20.0, 20.0] {
        component(&app, "wcp-shcs-10-32-1000", &format!("Screw {x}"), [x, 0.0, 12.0], FLAT);
    }
    run(&app, json!({ "do": "set_data", "key": "loads", "value": { "held": [[wall]], "forces": [{ "path": [end], "force": [0, 300, 0] }] } }));
    let r = call(&app, "frame_strength", json!({}));
    let list = r["screws"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{r}");
    // Around the middle of the screws: 300 / 2 and 300 * 100 / 40, so 900 N and 600 N
    close(&list[0]["shear_n"], 900.0, 1.0);
    close(&list[1]["shear_n"], 600.0, 1.0);
    assert_eq!(list[0]["name"], "Screw 20");
    // On the aluminium wall: 900 / (4.826 * 6) = 31.1 MPa
    close(&list[0]["bearing_mpa"], 900.0 / (4.826 * 6.0), 0.1);
    close(&list[0]["safety"], 250.0 / (900.0 / (4.826 * 6.0)), 0.1);
}

#[test]
fn a_shaft_bends_and_twists_between_its_bearings() {
    let app = app();
    let instance = json!({ "name": "Shaft", "source": { "type": "component", "key": "wcp-hex-shaft-1-2", "length": 100 }, "transform": { "at": [0, 0, 0], "rotation": FLAT } });
    let shaft = run(&app, json!({ "do": "put_instance", "assembly": root(&app), "instance": instance }))["touched"][0].clone();
    component(&app, "ttb-bearing-1-2-hex", "A", [0.0, 0.0, 0.0], FLAT);
    component(&app, "ttb-bearing-1-2-hex", "B", [0.0, 0.0, 90.0], FLAT);
    let ask = json!({ "path": [shaft], "torque_nm": 10, "material": "aluminium_7075" });
    assert!(failure(&app, "shaft_strength", ask.clone()).contains("two gears"));
    add(&app, "Small", "steel", gear(20), [0.0, 0.0, 20.0]);
    add(&app, "Large", "steel", gear(40), [0.0, 0.0, 60.0]);
    let r = call(&app, "shaft_strength", ask);
    // 20 teeth of 1.27 have a radius of 12.7 mm: 787.4 N along the circle, and tan 20° of it toward the axis
    let small = &r["wheels"].as_array().unwrap().iter().find(|w| w["name"] == "Small").unwrap().clone();
    close(&small["force_n"][0], 10_000.0 / 12.7, 0.1);
    close(&small["force_n"][1], 10_000.0 / 12.7 * 20f64.to_radians().tan(), 0.1);
    // By hand: two forces on a beam between the bearings; the largest moment is at the first gear
    let at = |w: &str| r["wheels"].as_array().unwrap().iter().find(|x| x["name"] == w).unwrap()["at"].as_f64().unwrap();
    let mut b: Vec<f64> = r["bearings"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    b.sort_by(f64::total_cmp);
    let (f, g) = (10_000.0 / 12.7 / 20f64.to_radians().cos(), 10_000.0 / 25.4 / 20f64.to_radians().cos());
    let l = b[1] - b[0];
    let moment = |x: f64| {
        let one = |p: f64, q: f64| if x <= q { p * (b[1] - q) / l * (x - b[0]) } else { p * (q - b[0]) / l * (b[1] - x) };
        one(f, at("Small")) + one(g, at("Large"))
    };
    let area = 3f64.sqrt() / 2.0 * 12.7 * 12.7;
    let inertia = 5.0 * 3f64.sqrt() / 144.0 * 12.7f64.powi(4);
    let stress = |x: f64| ((moment(x) * 12.7 / 3f64.sqrt() / inertia).powi(2) + 3.0 * (10_000.0 / (0.217 * area * 12.7)).powi(2)).sqrt();
    let want = stress(at("Small")).max(stress(at("Large")));
    close(&r["stress_mpa"], want, 0.01 * want);
    close(&r["safety"], 503.0 / want, 0.05);
    let long = (at("Large") - at("Small")).abs();
    close(&r["twist_deg"], (10_000.0 * long / (71_700.0 / 2.66 * 0.133 * area * 12.7 * 12.7)).to_degrees(), 1e-3);
}
