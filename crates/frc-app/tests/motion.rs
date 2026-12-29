//! Pulling, stops, poses, closed chains, belts and ropes as the window uses them, with the real geometry process.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::sync::Arc;

fn app() -> Arc<App> {
    let data = std::env::temp_dir().join(format!("frc-motion-{}", frc_model::Id::new()));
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

fn run(app: &Arc<App>, command: Value) -> Value {
    call(app, "run", json!({ "command": command }))
}

fn root(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))["document"]["root"].clone()
}

fn base() -> Value {
    json!({ "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0] })
}

/// A block from `low` with this size
fn block(low: [f64; 3], size: [f64; 3]) -> Value {
    json!({ "name": "Block", "type": "box", "frame": { "origin": low, "z": [0, 0, 1], "x": [1, 0, 0] }, "size": size, "mode": "add" })
}

/// A part with one item of it in the robot; gives the item
fn add(app: &Arc<App>, name: &str, features: Value, extra: Value, at: [f64; 3]) -> String {
    let mut part = json!({ "name": name, "material": "aluminium_6061", "features": features });
    extra.as_object().unwrap().iter().for_each(|(k, v)| part[k] = v.clone());
    let r = run(app, json!({ "do": "put_part", "part": part, "place": { "assembly": root(app), "transform": { "at": at, "rotation": [0, 0, 0, 1] } } }));
    r["touched"][1].as_str().unwrap().into()
}

fn cube(app: &Arc<App>, name: &str, at: [f64; 3], size: [f64; 3]) -> String {
    add(app, name, json!([block(size.map(|v| -v / 2.0), size)]), json!({}), at)
}

fn joint(app: &Arc<App>, name: &str, kind: &str, parent: &str, child: &str, origin: [f64; 3], more: Value) -> String {
    let mut j = json!({ "name": name, "kind": kind, "parent": parent, "child": child, "origin": origin, "axis": [0, 0, 1] });
    more.as_object().unwrap().iter().for_each(|(k, v)| j[k] = v.clone());
    run(app, json!({ "do": "put_joint", "assembly": root(app), "joint": j }))["touched"][0].as_str().unwrap().into()
}

fn close(a: &Value, b: f64, by: f64) {
    assert!((a.as_f64().unwrap_or(f64::NAN) - b).abs() < by, "{a} is not {b}");
}

fn at(app: &Arc<App>, name: &str, values: &Value) -> [f64; 3] {
    let scene = call(app, "scene", json!({ "values": values }));
    let leaf = scene["leaves"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap();
    [12, 13, 14].map(|i| leaf["matrix"][i].as_f64().unwrap())
}

/// Two arms in the XY plane: 200 mm and 150 mm along +X, with a wall at x 0 and y 260
fn arms(app: &Arc<App>) -> [String; 4] {
    let base = cube(app, "Base", [0.0, 0.0, -40.0], [40.0, 40.0, 10.0]);
    let first = cube(app, "First", [100.0, 0.0, 0.0], [200.0, 20.0, 10.0]);
    let second = cube(app, "Second", [275.0, 0.0, 20.0], [150.0, 20.0, 10.0]);
    let turn = json!({ "limits": [-90, 90] });
    let a = joint(app, "Shoulder", "revolute", &base, &first, [0.0; 3], turn.clone());
    let b = joint(app, "Elbow", "revolute", &first, &second, [100.0, 0.0, 0.0], turn);
    [first, second, a, b]
}

#[test]
fn a_part_follows_the_mouse_within_its_limits() {
    let app = app();
    let [_, second, shoulder, elbow] = arms(&app);
    let ray = |x: f64, y: f64| json!({ "from": [x, y, 1000], "way": [0, 0, -1] });
    // The end of the second arm goes to a point that both arms reach
    let r = call(&app, "pull", json!({ "path": [second], "point": [350, 0, 20], "ray": ray(200.0, 200.0), "values": {} }));
    assert!(r["miss"].as_f64().unwrap() < 0.05, "{r}");
    let v = &r["values"];
    let (a, b) = (v[&shoulder].as_f64().unwrap().to_radians(), v[&elbow].as_f64().unwrap().to_radians());
    assert!((200.0 * a.cos() + 150.0 * (a + b).cos() - 200.0).abs() < 0.1 && (200.0 * a.sin() + 150.0 * (a + b).sin() - 200.0).abs() < 0.1, "{v}");
    // Out of reach: both arms are straight in this direction, or at a limit
    let r = call(&app, "pull", json!({ "path": [second], "point": [350, 0, 20], "ray": ray(500.0, 500.0), "values": {} }));
    close(&r["values"][&shoulder], 45.0, 0.2);
    close(&r["values"][&elbow], 0.0, 0.2);
    close(&r["miss"], 500.0 * 2f64.sqrt() - 350.0, 0.05);
    let r = call(&app, "pull", json!({ "path": [second], "point": [350, 0, 20], "ray": ray(-900.0, 100.0), "values": {} }));
    for id in [&shoulder, &elbow] {
        assert!(r["values"][id].as_f64().unwrap().abs() <= 90.0 + 1e-9, "{r}");
    }
    // Nothing moves the base
    let base = call(&app, "scene", json!({}))["leaves"][0]["path"].clone();
    assert!(call(&app, "pull", json!({ "path": base, "point": [0, 0, -40], "ray": ray(0.0, 50.0), "values": {} })).is_null());
}

#[test]
fn a_coupled_part_moves_with_the_joint_that_is_pulled() {
    let app = app();
    let base = cube(&app, "Base", [0.0, 0.0, -20.0], [40.0, 40.0, 10.0]);
    let (a, b) = (cube(&app, "A", [0.0, 0.0, 0.0], [20.0; 3]), cube(&app, "B", [0.0, 100.0, 0.0], [20.0; 3]));
    let first = joint(&app, "A", "slider", &base, &a, [0.0; 3], json!({ "axis": [1, 0, 0], "limits": [0, 100] }));
    joint(&app, "B", "slider", &base, &b, [0.0; 3], json!({ "axis": [1, 0, 0], "follows": { "joint": first, "ratio": 2 } }));
    let pull = |x: f64| call(&app, "pull", json!({ "path": [b], "point": [0, 100, 0], "ray": { "from": [x, 100, 500], "way": [0, 0, -1] }, "values": {} }));
    close(&pull(120.0)["values"][&first], 60.0, 0.05);
    let far = pull(900.0);
    close(&far["values"][&first], 100.0, 1e-6);
    close(&far["point"][0], 200.0, 1e-6);
}

#[test]
fn a_movement_stops_at_the_first_collision() {
    let app = app();
    let [_, second, shoulder, elbow] = arms(&app);
    cube(&app, "Wall", [0.0, 300.0, 0.0], [600.0, 20.0, 60.0]);
    // The shoulder alone brings the end of the second arm to the wall: the corner at (350, 10) goes to y 290
    let r = call(&app, "advance", json!({ "values": {}, "to": { &shoulder: 80 }, "base": {} }));
    let corner = 350f64.hypot(10.0);
    let angle = ((290.0 / corner).asin() - (10.0 / corner).asin()).to_degrees();
    close(&r["values"][&shoulder], angle, 0.1);
    let names = r["stop"]["names"].to_string();
    assert!(names.contains("Wall") && names.contains("Second"), "{r}");
    close(&r["stop"]["point"][1], 290.0, 1.0);
    // Back from there is free
    let back = call(&app, "advance", json!({ "values": r["values"], "to": { &shoulder: -20 }, "base": {} }));
    close(&back["values"][&shoulder], -20.0, 1e-9);
    assert!(back["stop"].is_null());
    // A pull through the wall stops too, and without a start position it does not
    let ray = json!({ "from": [0, 340, 1000], "way": [0, 0, -1] });
    let free = call(&app, "pull", json!({ "path": [second], "point": [350, 0, 20], "ray": ray, "values": {} }));
    let held = call(&app, "pull", json!({ "path": [second], "point": [350, 0, 20], "ray": ray, "values": {}, "base": {} }));
    assert!(free.get("stop").is_none() && !held["stop"].is_null() && held["values"] != free["values"], "{free} {held}");
    assert!(held["values"][&elbow].is_number());
}

#[test]
fn poses_are_kept_changed_and_checked() {
    let app = app();
    let [_, _, shoulder, elbow] = arms(&app);
    cube(&app, "Wall", [0.0, 300.0, 0.0], [600.0, 20.0, 60.0]);
    let game = add(&app, "Ball", json!([block([-50.0; 3], [100.0; 3])]), json!({ "aside": "outside" }), [500.0, 0.0, 20.0]);
    let id = || frc_model::Id::new().to_string();
    let poses = json!([
        { "id": id(), "name": "Start", "values": { &shoulder: -45, &elbow: 0 }, "start": true }, { "id": id(), "name": "Score", "values": { &shoulder: 80, &elbow: 0 } },
    ]);
    let set = |value: &Value| app.invoke("run", &json!({ "command": { "do": "set_data", "key": "poses", "value": value } }));
    set(&poses).unwrap();
    assert_eq!(call(&app, "state", json!({}))["document"]["extra"]["poses"], poses);
    let found = call(&app, "check_poses", json!({}))["poses"].clone();
    assert_eq!((found[0]["hits"].as_array().unwrap().len(), found[1]["hits"].as_array().unwrap().len()), (0, 1), "{found}");
    assert!(found[1]["hits"][0]["names"].to_string().contains("Wall"));
    // Straight ahead the arm is 100 mm before the ball; at the poses it is farther away
    let now = call(&app, "field_distance", json!({}));
    close(&now["mm"], 100.0, 0.01);
    assert_eq!(now["names"], json!(["Second", "Ball"]));
    assert!(found.as_array().unwrap().iter().all(|p| p["field"]["mm"].as_f64().unwrap() > 100.0), "{found}");
    // Wrong poses are not taken: two starts, a value outside of the limits, an unknown joint
    let mut wrong = poses.clone();
    wrong[1]["start"] = json!(true);
    assert!(set(&wrong).is_err());
    let mut wrong = poses.clone();
    wrong[0]["values"][&shoulder] = json!(120);
    assert!(set(&wrong).is_err());
    assert!(set(&json!([{ "id": id(), "name": "X", "values": { game: 1 } }])).is_err());
    // A joint that goes away is not in a pose any more, and undo brings both back
    run(&app, json!({ "do": "delete_joint", "assembly": root(&app), "joint": elbow }));
    assert!(call(&app, "state", json!({}))["document"]["extra"]["poses"][0]["values"].get(&elbow).is_none());
    call(&app, "undo", json!({}));
    assert_eq!(call(&app, "state", json!({}))["document"]["extra"]["poses"], poses);
}

/// Plate with two holes of 10 mm for the pins of a linkage
fn bar(app: &Arc<App>, name: &str, a: [f64; 2], b: [f64; 2], z: f64) -> String {
    let (long, turn) = ((b[0] - a[0]).hypot(b[1] - a[1]), (b[1] - a[1]).atan2(b[0] - a[0]));
    let hole = json!({ "name": "Holes", "type": "hole", "frame": { "origin": [0, 0, 5], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[0, 0], [long, 0]], "diameter": 10 });
    let part = json!({ "name": name, "material": "aluminium_6061", "features": [block([-15.0, -15.0, 0.0], [long + 30.0, 30.0, 5.0]), hole] });
    let place = json!({ "at": [a[0], a[1], z], "rotation": [0, 0, (turn / 2.0).sin(), (turn / 2.0).cos()] });
    run(app, json!({ "do": "put_part", "part": part, "place": { "assembly": root(app), "transform": place } }))["touched"][1].as_str().unwrap().into()
}

#[test]
fn a_linkage_with_four_bars_moves_and_stops_where_it_locks() {
    let app = app();
    // Ground 300, crank 100, coupler from the crank to the rocker, rocker 200
    let top = [300.0 - 200.0 * 60f64.to_radians().cos(), 200.0 * 60f64.to_radians().sin()];
    let ground = bar(&app, "Ground", [0.0; 2], [300.0, 0.0], 0.0);
    let crank = bar(&app, "Crank", [0.0; 2], [0.0, 100.0], 6.0);
    let rocker = bar(&app, "Rocker", [300.0, 0.0], top, 6.0);
    let coupler = bar(&app, "Coupler", [0.0, 100.0], top, 12.0);
    let long = top[0].hypot(top[1] - 100.0);
    let drive = joint(&app, "Crank", "revolute", &ground, &crank, [0.0; 3], json!({ "limits": [-60, 60] }));
    let second = joint(&app, "Rocker", "revolute", &ground, &rocker, [300.0, 0.0, 0.0], json!({}));
    let third = joint(&app, "Coupler", "revolute", &crank, &coupler, [100.0, 0.0, 0.0], json!({}));
    // The two items share exactly the pin at the top
    let axes = call(&app, "shared_axes", json!({ "a": [rocker], "b": [coupler] }))["axes"].clone();
    assert_eq!(axes.as_array().unwrap().len(), 1, "{axes}");
    close(&axes[0]["origin"][0], 200.0, 1e-6);
    close(&axes[0]["origin"][1], 0.0, 1e-6);
    let chain = json!({ "name": "Pin", "kind": "revolute", "parent": rocker, "child": coupler, "origin": [200, 0, 0], "axis": [0, 0, 1] });
    let made = run(&app, json!({ "do": "put_loop", "assembly": root(&app), "chain": chain, "drive": drive }));
    let kept = made["state"]["document"]["assemblies"][0]["loops"][0].clone();
    assert_eq!(kept["sets"].as_array().unwrap().len(), 2, "{kept}");
    for angle in [-50.0, -20.0, 15.0, 40.0] {
        let values = json!({ &drive: angle });
        let all = call(&app, "joint_values", json!({ "values": values }))["values"].clone();
        close(&all[&drive], angle, 1e-9);
        // The ends of the coupler are on the crank and on the rocker
        let a = (90f64 + angle).to_radians();
        let pin = [100.0 * a.cos(), 100.0 * a.sin()];
        let b = PI - 60f64.to_radians() + all[&second].as_f64().unwrap().to_radians();
        let end = [300.0 + 200.0 * b.cos(), 200.0 * b.sin()];
        assert!(((end[0] - pin[0]).hypot(end[1] - pin[1]) - long).abs() < 0.05, "{angle}: {all}");
        let place = at(&app, "Coupler", &values);
        assert!((place[0] - pin[0]).hypot(place[1] - pin[1]) < 1e-6, "{place:?} {pin:?}");
        assert!(all[&third].is_number());
    }
    // The coupler is pulled, and the crank finds its position
    let r = call(&app, "pull", json!({ "path": [coupler], "point": [0, 100, 12], "ray": { "from": [-50, 100.0 * 30f64.to_radians().cos(), 500], "way": [0, 0, -1] }, "values": {} }));
    close(&r["values"][&drive], 30.0, 0.1);
    // The collision search moves the chain with the crank only
    let found = call(&app, "collisions", json!({}));
    assert_eq!(found["joints"].as_array().unwrap().len(), 1, "{found}");
    // The rocker cannot be moved alone, and the answer names the joint that moves it
    let why = call(&app, "why", json!({ "path": [rocker] }));
    let reason = why["reasons"].as_array().unwrap().iter().find(|r| r["code"] == "chain").unwrap_or_else(|| panic!("{why}")).clone();
    assert_eq!(reason["args"], json!(["Rocker", "Pin", "Crank"]));
    // With another joint in front
    let made = run(&app, json!({ "do": "put_loop", "assembly": root(&app), "chain": kept, "drive": second }));
    assert!(!made["state"]["document"]["assemblies"][0]["loops"][0]["sets"].as_array().unwrap().contains(&json!(second)));
    run(&app, json!({ "do": "delete_loop", "assembly": root(&app), "chain": kept["id"] }));
    assert_eq!(call(&app, "collisions", json!({}))["joints"].as_array().unwrap().len(), 3);
}

fn sprocket(teeth: u32) -> Value {
    json!([{ "name": "Teeth", "type": "sprocket", "frame": base(), "teeth": teeth, "pitch": 6.35, "roller": 3.302, "width": 2.794, "bore": { "shape": "none" } }])
}

fn pulley(teeth: u32, width: f64) -> Value {
    json!([{ "name": "Teeth", "type": "pulley", "frame": base(), "teeth": teeth, "profile": "htd5m", "width": width, "bore": { "shape": "none" } }])
}

#[test]
fn belts_and_chains_come_from_joints_that_follow() {
    let app = app();
    let plate = cube(&app, "Plate", [0.0, 0.0, -30.0], [400.0, 200.0, 5.0]);
    let small = add(&app, "Small sprocket", sprocket(16), json!({}), [0.0, 0.0, 0.0]);
    let large = add(&app, "Large sprocket", sprocket(48), json!({}), [150.0, 0.0, 1.0]);
    let (a, b) = (add(&app, "Pulley A", pulley(24, 15.0), json!({}), [0.0, 0.0, 20.0]), add(&app, "Pulley B", pulley(24, 15.0), json!({}), [0.0, 125.0, 20.0]));
    let first = joint(&app, "Motor", "revolute", &plate, &small, [0.0; 3], json!({}));
    run(&app, json!({ "do": "put_joint", "assembly": root(&app), "joint": { "name": "On it", "kind": "fixed", "parent": small, "child": a, "origin": [0, 0, 0], "axis": [0, 0, 1] } }));
    joint(&app, "Roller", "revolute", &plate, &large, [150.0, 0.0, 0.0], json!({ "follows": { "joint": first, "ratio": 16.0 / 48.0 } }));
    let belt = joint(&app, "Belt side", "revolute", &plate, &b, [0.0, 125.0, 0.0], json!({ "follows": { "joint": first, "ratio": 1 } }));
    let found = call(&app, "drives", json!({}));
    let of = |kind: &str| found["all"].as_array().unwrap().iter().find(|d| d["kind"] == kind).unwrap_or_else(|| panic!("{found}")).clone();
    assert_eq!((found["all"].as_array().unwrap().len(), found["missing"].as_array().unwrap().len()), (2, 0), "{found}");
    let chain = of("chain");
    assert_eq!((&chain["teeth"], &chain["straight"], &chain["profile"]), (&json!([16, 48]), &json!(false), &json!("#25")));
    close(&chain["offset"], 1.0, 1e-9);
    // The usual formula with the smaller even number of links beside it
    let links = 2.0 * 150.0 / 6.35 + 32.0 + (32.0 / (2.0 * PI)).powi(2) * 6.35 / 150.0;
    let count = chain["count"].as_f64().unwrap();
    assert!(count % 2.0 == 0.0 && (count - links).abs() <= 1.0, "{count} {links}");
    close(&chain["mass_kg"], count * 6.35 / 1000.0 * 0.14, 1e-9);
    // 24 teeth on both: 74 teeth fit 125 mm exactly; the shop has 75, for 127.5 mm
    let b = of("belt");
    assert_eq!((&b["count"], &b["stock"]["count"], &b["width"]), (&json!(74), &json!(75), &json!(15.0)));
    close(&b["loose"], 0.0, 1e-6);
    close(&b["stock"]["distance"], 127.5, 1e-6);
    // The line goes around both pulleys, and it has the length of the belt
    let points: Vec<f64> = found["lines"].as_array().unwrap().iter().find(|l| l["kind"] == "belt").unwrap()["points"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let points: Vec<&[f64]> = points.chunks(3).collect();
    let long: f64 = (0..points.len()).map(|i| { let (p, q) = (points[i], points[(i + 1) % points.len()]); (p[0] - q[0]).hypot(p[1] - q[1]) }).sum();
    assert!((long - 370.0).abs() < 0.5, "{long}");
    // Parts list and mass
    let analysis = call(&app, "analysis", json!({}));
    let names: Vec<&str> = analysis["bom"].as_array().unwrap().iter().map(|l| l["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"HTD 5 mm belt, 15 mm wide, 74 teeth") && names.contains(&&*format!("#25 chain, {count} links")), "{names:?}");
    close(&analysis["mass"]["drives_kg"], chain["mass_kg"].as_f64().unwrap() + 0.370 * 0.0585, 1e-9);
    // Without the coupling there is no belt; with another ratio nothing fits it
    let mut j = call(&app, "state", json!({}))["document"]["assemblies"][0]["joints"].as_array().unwrap().iter().find(|j| j["id"] == belt).unwrap().clone();
    j["follows"]["ratio"] = json!(2);
    run(&app, json!({ "do": "put_joint", "assembly": root(&app), "joint": j }));
    let found = call(&app, "drives", json!({}));
    assert_eq!((found["all"].as_array().unwrap().len(), &found["missing"]), (1, &json!(["Belt side"])));
}

#[test]
fn a_rope_goes_from_the_spool_around_a_guide_to_the_carriage() {
    let app = app();
    let disc = |r: f64| json!([{ "name": "Drum", "type": "cylinder", "frame": base(), "diameter": 2.0 * r, "length": 10, "bore": { "shape": "none" }, "mode": "add" }]);
    let wheel = |kind: &str, radius: f64| json!({ "rope": { "kind": kind, "radius": radius, "rope": 4, "center": [0, 0, 5] } });
    let frame = cube(&app, "Frame", [0.0, 0.0, -20.0], [300.0, 600.0, 5.0]);
    let spool = add(&app, "Spool", disc(18.0), wheel("spool", 20.0), [0.0, 0.0, 0.0]);
    let guide = add(&app, "Guide", disc(8.0), wheel("spool", 10.0), [0.0, 500.0, 0.0]);
    run(&app, json!({ "do": "put_joint", "assembly": root(&app), "joint": { "name": "F", "kind": "fixed", "parent": frame, "child": guide, "origin": [0, 0, 0], "axis": [0, 0, 1] } }));
    let carriage = add(&app, "Carriage", disc(5.0), json!({ "rope": { "kind": "end", "radius": 0, "rope": 0, "center": [0, 0, 5] } }), [60.0, 100.0, 0.0]);
    let turn = joint(&app, "Winch", "revolute", &frame, &spool, [0.0; 3], json!({ "limits": [0, 720] }));
    joint(&app, "Lift", "slider", &frame, &carriage, [60.0, 100.0, 0.0], json!({ "axis": [0, 1, 0], "limits": [0, 200], "follows": { "joint": turn, "ratio": 20.0 * PI / 180.0 } }));
    let found = call(&app, "drives", json!({}));
    assert_eq!(found["all"].as_array().unwrap().len(), 1, "{found}");
    let rope = &found["all"][0];
    assert_eq!((&rope["kind"], &rope["width"], &rope["mass_kg"]), (&json!("rope"), &json!(4.0), &json!(null)));
    let line = |values: Value| -> (f64, f64) {
        let l = call(&app, "drives", json!({ "values": values, "lines": true }));
        let p: Vec<f64> = l["lines"][0]["points"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let p: Vec<&[f64]> = p.chunks(3).collect();
        (p.windows(2).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum(), p.iter().map(|p| p[1]).fold(f64::MIN, f64::max))
    };
    let ((down, top), (up, _)) = (line(json!({})), line(json!({ &turn: 90 })));
    // Over the guide, which is 10 mm high above its middle
    assert!((top - 510.0).abs() < 0.2, "{top}");
    // A quarter turn takes 31.4 mm of rope
    assert!((down - up - 10.0 * PI).abs() < 2.0, "{down} {up}");
    // Longest way, five turns on the spool and 200 mm for the knots, to the next 100 mm
    close(&rope["length"], ((down + 200.0 * PI + 200.0) / 100.0).ceil() * 100.0, 1e-6);
}
