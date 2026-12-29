//! Wires of small robots with the real geometry process, see app.rs.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

fn app() -> Arc<App> {
    let dir = std::env::temp_dir().join(format!("frc-wires-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    Arc::new(App::new(Places { geometry: geometry.into(), data: dir }).unwrap())
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(b)) => panic!("{name} gave {} bytes", b.len()),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn run(app: &Arc<App>, command: Value) -> Vec<Value> {
    call(app, "run", json!({ "command": command }))["touched"].as_array().unwrap().clone()
}

fn document(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))["document"].clone()
}

type P = [f64; 3];

/// An instance in the robot; `turn` is a quarter about Z
fn put(app: &Arc<App>, name: &str, source: Value, at: P, turn: bool) -> Value {
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let rotation = if turn { [0.0, 0.0, h, h] } else { [0.0, 0.0, 0.0, 1.0] };
    run(app, json!({ "do": "put_instance", "assembly": document(app)["root"], "instance": { "name": name, "source": source, "transform": { "at": at, "rotation": rotation } } }))[0].clone()
}

fn component(app: &Arc<App>, name: &str, key: &str, at: P) -> Value {
    put(app, name, json!({ "type": "component", "key": key }), at, false)
}

fn part(app: &Arc<App>, name: &str, features: Value, at: P) -> Value {
    let id = run(app, json!({ "do": "put_part", "part": { "name": name, "material": "aluminium_6061", "features": features } }))[0].clone();
    put(app, name, json!({ "type": "part", "id": id }), at, false)
}

fn block(app: &Arc<App>, name: &str, size: P, at: P) -> Value {
    part(app, name, json!([{ "name": "Body", "type": "box", "size": size }]), at)
}

fn wire(app: &Arc<App>, name: &str, from: &Value, to: &Value, more: Value) {
    let mut wire = json!({ "name": name, "from": { "instance": from }, "to": { "instance": to }, "awg": 12, "breaker_a": 40 });
    more.as_object().unwrap().iter().for_each(|(k, v)| wire[k] = v.clone());
    run(app, json!({ "do": "put_wire", "wire": wire }));
}

fn points(w: &Value) -> Vec<P> {
    w["points"].as_array().unwrap().iter().map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap())).collect()
}

fn far(a: P, b: P) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

fn long(p: &[P]) -> f64 {
    p.windows(2).map(|w| far(w[0], w[1])).sum()
}

/// Places each 2 mm along the wire
fn along(p: &[P]) -> Vec<P> {
    p.windows(2).flat_map(|w| {
        let n = (far(w[0], w[1]) / 2.0).ceil() as usize;
        (0..=n).map(|k| std::array::from_fn(|i| w[0][i] + (w[1][i] - w[0][i]) * k as f64 / n.max(1) as f64)).collect::<Vec<P>>()
    }).collect()
}

fn inside(p: &P, low: P, high: P) -> bool {
    (0..3).all(|i| p[i] > low[i] && p[i] < high[i])
}

fn findings(app: &Arc<App>) -> HashMap<String, Value> {
    call(app, "analysis", json!({}))["findings"].as_array().unwrap().iter().map(|f| (f["code"].as_str().unwrap().to_owned(), f.clone())).collect()
}

/// A plate with two blocks and a wall between them
fn table(app: &Arc<App>, hole: Option<f64>) -> (Value, Value) {
    block(app, "Base", [600.0, 300.0, 5.0], [-300.0, -150.0, 0.0]);
    let mut wall = json!([{ "name": "Body", "type": "box", "size": [6, 300, 150] }]);
    if let Some(d) = hole {
        let frame = json!({ "origin": [0, 0, 0], "z": [-1, 0, 0], "x": [0, 1, 0] });
        wall.as_array_mut().unwrap().push(json!({ "name": "Hole", "type": "hole", "frame": frame, "points": [[150, -20]], "diameter": d }));
    }
    part(app, "Wall", wall, [-3.0, -150.0, 5.0]);
    (block(app, "Left box", [40.0, 40.0, 30.0], [-240.0, -20.0, 5.0]), block(app, "Right box", [40.0, 40.0, 30.0], [200.0, -20.0, 5.0]))
}

#[test]
fn a_wire_goes_over_a_wall_or_through_its_hole() {
    let mut lengths = vec![];
    for (hole, rings) in [(None, 0), (Some(20.0), 1), (Some(8.0), 0)] {
        let app = app();
        let (a, b) = table(&app, hole);
        wire(&app, "W", &a, &b, json!({}));
        let r = call(&app, "wires", json!({}));
        assert_eq!((r["wires"].as_array().unwrap().len(), r["lost"].as_array().unwrap().len()), (1, 0));
        let p = points(&r["wires"][0]);
        // From the inner side of one box to the inner side of the other one, 400 mm apart
        assert!((p[0][0] + 200.0).abs() < 0.1 && (p[p.len() - 1][0] - 200.0).abs() < 0.1, "{p:?}");
        for q in along(&p) {
            assert!(q[2] > 5.0, "{q:?} is in the base");
            let ring = hole.is_some_and(|d| rings == 1 && q[1].hypot(q[2] - 25.0) < d / 2.0);
            assert!(ring || !inside(&q, [-3.0, -150.0, 5.0], [3.0, 150.0, 155.0]), "{q:?} is in the wall");
        }
        let marks = r["grommets"].as_array().unwrap();
        assert_eq!(marks.len(), rings, "{marks:?}");
        if rings == 1 {
            assert!((marks[0]["size"][0].as_f64().unwrap() - 20.0).abs() < 0.01 && marks[0]["at"][2].as_f64().unwrap() == 25.0, "{marks:?}");
        }
        // The length to cut is the one of the way with 5 % and the two ends; the picture has round corners
        let cut = call(&app, "analysis", json!({}))["wires"][0]["length_mm"].as_f64().unwrap();
        let least = long(&p) * 1.05 + 100.0;
        assert!((0.0..80.0).contains(&(cut - least)), "{cut} for {}", long(&p));
        lengths.push(long(&p));
    }
    // Over the wall it is up and down at least 125 mm longer than through the hole
    assert!(lengths[1] > 400.0 && lengths[1] < 480.0 && lengths[0] > lengths[1] + 160.0 && (lengths[2] - lengths[0]).abs() < 40.0, "{lengths:?}");
}

#[test]
fn wires_that_go_the_same_way_make_a_bundle() {
    let app = app();
    let (a, b) = table(&app, None);
    for i in 0..4 {
        wire(&app, &format!("W{i}"), &a, &b, json!({ "channel": i }));
    }
    let r = call(&app, "wires", json!({}));
    let lines: Vec<Vec<P>> = r["wires"].as_array().unwrap().iter().map(points).collect();
    assert_eq!(lines.len(), 4);
    // Above the wall they are side by side: none at the same place, all within the width of a bundle
    let at: Vec<P> = lines.iter().map(|l| *along(l).iter().filter(|p| p[2] > 155.0).min_by(|a, b| a[0].abs().total_cmp(&b[0].abs())).unwrap()).collect();
    for i in 0..4 {
        for j in 0..i {
            let d = far(at[i], at[j]);
            assert!((5.0..40.0).contains(&d), "{at:?}");
        }
    }
    let clips = r["clips"].as_array().unwrap();
    assert!(!clips.is_empty() && clips.iter().any(|c| c["wires"] == 4), "{clips:?}");
}

#[test]
fn a_wire_over_a_joint_is_long_enough_in_each_position() {
    for (kind, axis, limits) in [("slider", [0.0, 0.0, 1.0], [0.0, 400.0]), ("revolute", [0.0, 1.0, 0.0], [-100.0, 60.0])] {
        let app = app();
        block(&app, "Base", [500.0, 300.0, 5.0], [-250.0, -150.0, 0.0]);
        let post = block(&app, "Post", [30.0, 60.0, 500.0], [-15.0, -30.0, 5.0]);
        let arm = block(&app, "Arm", [300.0, 40.0, 30.0], [20.0, -20.0, 100.0]);
        let fixed = block(&app, "Fixed box", [40.0, 40.0, 30.0], [-200.0, -20.0, 5.0]);
        let load = block(&app, "Load", [40.0, 40.0, 40.0], [250.0, -20.0, 130.0]);
        let root = document(&app)["root"].clone();
        let joint = |name: &str, kind: &str, parent: &Value, child: &Value, origin: P, more: Value| {
            let mut j = json!({ "name": name, "kind": kind, "parent": parent, "child": child, "origin": origin, "axis": axis });
            more.as_object().unwrap().iter().for_each(|(k, v)| j[k] = v.clone());
            json!({ "do": "put_joint", "assembly": root, "joint": j })
        };
        run(&app, joint("Load on arm", "fixed", &arm, &load, [0.0; 3], json!({})));
        let id = run(&app, joint("Moves", kind, &post, &arm, [20.0, 30.0, 110.0], json!({ "limits": limits })))[0].clone();
        wire(&app, "W", &fixed, &load, json!({}));
        let rest = call(&app, "wires", json!({}));
        assert_eq!(rest["lost"], json!([]), "{kind}");
        let longest = long(&points(&rest["wires"][0]));
        for k in 0..=20 {
            let v = limits[0] + (limits[1] - limits[0]) * k as f64 / 20.0;
            let r = call(&app, "wires", json!({ "values": { id.as_str().unwrap(): v } }));
            let p = points(&r["wires"][0]);
            // A wire that is too short would be stretched in the picture
            assert!((long(&p) / longest - 1.0).abs() < 0.03, "{kind} at {v}: {} and {longest}", long(&p));
            assert_eq!(r["ms"], rest["ms"], "no new search for another position");
        }
        assert_eq!(call(&app, "analysis", json!({}))["wires"][0]["moves"], json!(true));
    }
}

/// Chassis with the devices of the belly pan
fn chassis(app: &Arc<App>) -> HashMap<&'static str, Value> {
    call(app, "new", json!({ "name": "Wired", "season": 2026 }));
    call(app, "template", json!({ "template": { "template": "swerve_chassis", "length_mm": 700, "width_mm": 650, "module": "sds-mk4i", "motor": "wcp-kraken-x60" } }));
    [
        ("Battery", "mk-es17-12", [0.0, 0.0, 60.0]), ("Breaker", "bussmann-cb285-120", [0.0, 130.0, 60.0]), ("PDH", "rev-pdh", [0.0, -170.0, 60.0]),
        ("roboRIO", "ni-roborio-2", [0.0, 230.0, 60.0]), ("Arm controller", "rev-spark-max", [230.0, 20.0, 60.0]), ("Arm motor", "rev-neo-v1-1", [230.0, -60.0, 95.0]),
    ].into_iter().map(|(name, key, at)| (name, component(app, name, key, at))).collect()
}

#[test]
fn a_robot_gets_all_its_wires_in_one_step() {
    let app = app();
    let id = chassis(&app);
    let r = call(&app, "wires_propose", json!({}))["proposal"].clone();
    let wires = r["wires"].as_array().unwrap().clone();
    let count = |kind: &str| wires.iter().filter(|w| w["kind"].as_str().unwrap_or("power") == kind).count();
    // Eight motors in the modules, the arm controller, and the roboRIO
    assert_eq!(["power", "positive", "negative", "phase", "signal", "can", "network"].map(count), [10, 2, 1, 1, 1, 6, 0], "{wires:#?}");
    let missing: Vec<&str> = r["missing"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(missing, ["radio", "signal_light"]);
    let power: Vec<&Value> = wires.iter().filter(|w| w["from"]["instance"] == id["PDH"] && w["channel"].is_u64()).collect();
    let mut channels: Vec<u64> = power.iter().map(|w| w["channel"].as_u64().unwrap()).collect();
    channels.sort();
    channels.dedup();
    assert_eq!(channels.len(), 10, "one channel for each wire");
    for w in &power {
        let brain = w["to"]["instance"] == id["roboRIO"];
        let (channel, breaker) = (w["channel"].as_u64().unwrap(), w["breaker_a"].as_f64().unwrap());
        // The small channels 20 to 22 are not switched; 23 can be switched off
        assert_eq!((breaker, w["awg"].as_u64().unwrap(), (20..23).contains(&channel)), if brain { (10.0, 18, true) } else { (40.0, 12, false) }, "{w}");
    }
    // CAN is one line from the roboRIO to the PDH
    let can: Vec<&Value> = wires.iter().filter(|w| w["kind"] == "can").collect();
    assert!(can[0]["from"]["instance"] == id["roboRIO"] && can[5]["to"]["instance"] == id["PDH"]);
    assert!(can.windows(2).all(|w| w[0]["to"]["instance"] == w[1]["from"]["instance"]));

    let before = call(&app, "state", json!({}))["undo"].as_array().unwrap().len();
    run(&app, r["command"].clone());
    let state = call(&app, "state", json!({}));
    assert_eq!((state["undo"].as_array().unwrap().len(), state["document"]["wires"].as_array().unwrap().len()), (before + 1, wires.len()));
    assert_eq!(call(&app, "wires_propose", json!({}))["proposal"]["command"], Value::Null, "nothing is new");

    let routes = call(&app, "wires", json!({}));
    assert_eq!(routes["lost"], json!([]));
    assert!(routes["wires"].as_array().unwrap().iter().all(|w| points(w).iter().all(|p| p[2] > 0.0)), "no wire is below the floor");
    // No wire goes through the box of a device that is not at its end
    let scene = call(&app, "scene", json!({}));
    let mut boxes = vec![];
    for l in scene["leaves"].as_array().unwrap() {
        let shape = &scene["shapes"][l["shape"].as_u64().unwrap() as usize];
        if !shape["origin"]["component"].is_string() || shape["key"].is_null() {
            continue;
        }
        let Ok(Reply::Bytes(b)) = app.invoke("body", &json!({ "key": shape["key"] })) else { panic!("no body") };
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        let solid = serde_json::from_slice::<Value>(&b[4..4 + n]).unwrap()["solid"].clone();
        let v = |k: &str, by: f64| -> P { std::array::from_fn(|i| solid[k][i].as_f64().unwrap() + l["matrix"][12 + i].as_f64().unwrap() + by) };
        boxes.push((l["path"].as_array().unwrap().last().unwrap().clone(), v("low", 1.0), v("high", -1.0)));
    }
    assert!(boxes.len() >= 8);
    for (w, line) in wires.iter().zip(routes["wires"].as_array().unwrap()) {
        assert_eq!(w["id"], line["wire"]);
        for (id, low, high) in boxes.iter().filter(|b| b.0 != w["from"]["instance"] && b.0 != w["to"]["instance"]) {
            assert!(!along(&points(line)).iter().any(|p| inside(p, *low, *high)), "{} goes through {id}", w["name"]);
        }
    }
    let a = call(&app, "analysis", json!({}));
    assert!(a["wires"].as_array().unwrap().iter().all(|l| l["routed"] == true));
    let copper: f64 = a["wires"].as_array().unwrap().iter().filter_map(|l| l["copper_kg"].as_f64()).sum();
    assert!(copper > 0.1 && (a["mass"]["wires_kg"].as_f64().unwrap() - copper).abs() < 1e-9);
    let codes = findings(&app);
    for code in ["wire_no_breaker", "channel_unknown", "breaker_channel", "channel_switched", "main_wire", "can_branch", "can_end_open", "can_not_connected", "can_too_long", "channel_shared", "wire_too_thin", "breaker_too_large", "wire_no_route"] {
        assert!(!codes.contains_key(code), "{code}: {}", codes[code]);
    }
    assert_eq!(codes["device_missing"]["value"], json!(2.0));

    // Another run after a change keeps the wires that are still right, and the ones by hand
    let mut own = wires.iter().find(|w| w["name"] == "Battery plus").unwrap().clone();
    own["auto"] = json!(false);
    own["length_mm"] = json!(400);
    run(&app, json!({ "do": "put_wire", "wire": own }));
    component(&app, "Radio", "vivid-vh-109", [130.0, 230.0, 60.0]);
    let r = call(&app, "wires_propose", json!({}))["proposal"].clone();
    assert_eq!((r["new"].as_u64(), r["removed"].as_u64(), r["kept_by_hand"].as_u64()), (Some(2), Some(0), Some(1)), "{r:#}");
    run(&app, r["command"].clone());
    let now = document(&app);
    assert!(now["wires"].as_array().unwrap().iter().any(|w| w["id"] == own["id"] && w["length_mm"] == 400.0));

    // The cut list has a line for each wire and the sums; the guide shows the same wires
    let file = |format: &str| {
        let path = std::env::temp_dir().join(format!("{}.{format}", frc_model::Id::new()));
        call(&app, "export", json!({ "format": format, "path": path, "turkish": true }));
        std::fs::read_to_string(path).unwrap()
    };
    let csv = file("wires");
    let (list, sums) = csv.split_once("\r\nTotal for").unwrap();
    assert_eq!(list.lines().count(), 1 + now["wires"].as_array().unwrap().len(), "{csv}");
    assert!(list.contains("\"Battery plus\"") && list.contains("\"measured\"") && sums.contains("\"yellow\",22,6,"), "{csv}");
    let guide = file("guide");
    assert!(guide.contains("Kesilecek kablolar") && guide.contains("sarı + yeşil") && guide.trim_end().ends_with("</html>"));
}

#[test]
fn wrong_wires_are_found() {
    let app = app();
    let id = chassis(&app);
    let (pdh, brain, controller, motor) = (&id["PDH"], &id["roboRIO"], &id["Arm controller"], &id["Arm motor"]);
    wire(&app, "No fuse", pdh, controller, json!({ "channel": 1, "breaker_a": null }));
    wire(&app, "Twice", pdh, motor, json!({ "channel": 1 }));
    wire(&app, "Not there", pdh, controller, json!({ "channel": 30 }));
    wire(&app, "Small channel", pdh, controller, json!({ "channel": 21 }));
    wire(&app, "Switched", pdh, brain, json!({ "channel": 23, "breaker_a": 10 }));
    wire(&app, "Thin main", &id["Battery"], pdh, json!({ "kind": "negative", "breaker_a": 120 }));
    wire(&app, "Long", pdh, controller, json!({ "channel": 5, "length_mm": 5000 }));
    for (name, to, length) in [("CAN a", brain, 26_000), ("CAN b", pdh, 300), ("CAN c", motor, 300)] {
        wire(&app, name, controller, to, json!({ "kind": "can", "awg": 22, "breaker_a": null, "length_mm": length }));
    }
    let f = findings(&app);
    for (code, level, detail) in [
        ("wire_no_breaker", "warning", "No fuse"), ("channel_unknown", "error", "Not there"), ("breaker_channel", "error", "Small channel"), ("channel_switched", "error", "Switched"),
        ("main_wire", "error", "Thin main"), ("wire_loss", "warning", "Long"), ("can_branch", "error", "Arm controller"), ("can_end_open", "warning", "Arm motor"),
    ] {
        assert_eq!((f[code]["level"].as_str().unwrap(), f[code]["detail"].as_str().unwrap()), (level, detail), "{code}");
    }
    assert_eq!((f["channel_shared"]["value"].as_f64(), f["can_too_long"]["value"].as_f64()), (Some(1.0), Some(26_600.0)));
    assert_eq!(f["can_not_connected"]["items"].as_array().unwrap().len(), 4, "the modules");
    // 5 m of 12 AWG there and back at 40 A
    assert!((f["wire_loss"]["value"].as_f64().unwrap() - 2.0 * 5.0 * 5.211e-3 * 40.0).abs() < 0.01);
    assert!(!f.contains_key("breaker_too_large"), "the main breaker is not a channel");
}

#[test]
fn a_moving_part_must_not_touch_a_wire() {
    let app = app();
    block(&app, "Base", [600.0, 300.0, 5.0], [-300.0, -150.0, 0.0]);
    let a = block(&app, "A", [40.0, 40.0, 30.0], [-240.0, -20.0, 5.0]);
    let b = block(&app, "B", [40.0, 40.0, 30.0], [200.0, -20.0, 5.0]);
    let post = block(&app, "Post", [20.0, 20.0, 300.0], [-10.0, 120.0, 5.0]);
    let foot = block(&app, "Foot", [100.0, 280.0, 20.0], [-50.0, -150.0, 200.0]);
    wire(&app, "W", &a, &b, json!({}));
    assert!(!findings(&app).contains_key("wire_pinched"));
    // It goes down until it is 2 mm above the base
    run(&app, json!({ "do": "put_joint", "assembly": document(&app)["root"], "joint": { "name": "Down", "kind": "slider", "parent": post, "child": foot, "origin": [0, 0, 0], "axis": [0, 0, -1], "limits": [0, 193] } }));
    assert_eq!(findings(&app)["wire_pinched"]["detail"], "W");
}
