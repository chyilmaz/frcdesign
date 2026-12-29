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

/// Three blocks on a plate; the middle one is far beside the straight way
fn row(app: &Arc<App>) -> [Value; 3] {
    block(app, "Base", [600.0, 500.0, 5.0], [-300.0, -250.0, 0.0]);
    [("A", [-240.0, -200.0, 5.0]), ("B", [200.0, -200.0, 5.0]), ("Post", [-20.0, 150.0, 5.0])].map(|(name, at)| block(app, name, [40.0, 40.0, 30.0], at))
}

#[test]
fn a_wire_goes_along_a_chosen_part_with_its_own_slack() {
    let app = app();
    let [a, b, post] = row(&app);
    wire(&app, "W", &a, &b, json!({}));
    let near_post = |app: &Arc<App>| along(&points(&call(app, "wires", json!({}))["wires"][0])).iter().any(|p| inside(p, [-30.0, 140.0, 0.0], [30.0, 200.0, 50.0]));
    let length = |app: &Arc<App>| call(app, "analysis", json!({}))["wires"][0]["length_mm"].as_f64().unwrap();
    let (straight, way) = (length(&app), long(&points(&call(&app, "wires", json!({}))["wires"][0])));
    assert!(!near_post(&app));

    let mut w = document(&app)["wires"][0].clone();
    w["slack_percent"] = json!(50);
    run(&app, json!({ "do": "put_wire", "wire": w }));
    let loose = length(&app);
    assert!((loose - straight - 0.45 * way).abs() < 25.0, "{straight} and {loose} for {way}");
    w["slack_percent"] = Value::Null;
    w["via"] = json!([{ "instance": post }]);
    run(&app, json!({ "do": "put_wire", "wire": w }));
    assert!(near_post(&app) && length(&app) > straight + 250.0, "{straight} and {}", length(&app));
    // The part goes away, the wire stays and takes the short way again; undo brings both back
    run(&app, json!({ "do": "delete", "ids": [post] }));
    assert_eq!((document(&app)["wires"][0].get("via"), length(&app)), (None, straight));
    call(&app, "undo", json!({}));
    assert_eq!(document(&app)["wires"][0]["via"][0]["instance"], post);
    // An item that hangs in the air far away gives a finding and not a wire without a way
    assert!(!findings(&app).contains_key("wire_via"));
}

#[test]
fn a_wire_without_a_way_has_a_reason() {
    let app = app();
    block(&app, "Base", [600.0, 300.0, 5.0], [-300.0, -150.0, 0.0]);
    let a = block(&app, "A", [40.0, 40.0, 30.0], [-240.0, -20.0, 5.0]);
    let post = block(&app, "Post", [40.0, 40.0, 100.0], [100.0, -20.0, 5.0]);
    let turret = block(&app, "Turret", [200.0, 200.0, 5.0], [20.0, -100.0, 110.0]);
    let motor = block(&app, "Motor", [40.0, 40.0, 40.0], [100.0, 40.0, 115.0]);
    let root = document(&app)["root"].clone();
    let joint = |name: &str, kind: &str, parent: &Value, child: &Value| run(&app, json!({ "do": "put_joint", "assembly": root, "joint": { "name": name, "kind": kind, "parent": parent, "child": child, "origin": [120, 0, 105], "axis": [0, 0, 1] } }))[0].clone();
    joint("Screws", "fixed", &turret, &motor);
    let turn = joint("Turntable", "revolute", &post, &turret);
    wire(&app, "W", &a, &motor, json!({}));
    let r = call(&app, "wires", json!({}));
    assert_eq!((r["lost"].as_array().unwrap().len(), &r["why"]), (1, &json!([{ "endless": turn }])));
    let f = findings(&app);
    assert_eq!((f["wire_joint_endless"]["level"].as_str(), f["wire_joint_endless"]["detail"].as_str()), (Some("error"), Some("W")));
    assert!(!f.contains_key("wire_no_route"));

    // Two plates that nothing joins, far from each other
    let app = self::app();
    let (a, b) = (block(&app, "A", [100.0, 100.0, 5.0], [0.0, 0.0, 0.0]), block(&app, "B", [100.0, 100.0, 5.0], [3000.0, 0.0, 0.0]));
    wire(&app, "W", &a, &b, json!({}));
    assert_eq!(call(&app, "wires", json!({}))["why"], json!(["no_way"]));
    assert_eq!(findings(&app)["wire_no_route"]["detail"], "W");
}

#[test]
fn a_wire_is_never_in_the_material_of_a_shaft_or_beside_it() {
    // The joint of an arm goes through a tube and a shaft that fills it, so the axis is inside of material
    let app = app();
    block(&app, "Base", [500.0, 400.0, 5.0], [-250.0, -200.0, 0.0]);
    let bar = |z: [f64; 3], origin: P, d: f64, l: f64| json!([{ "name": "Body", "type": "cylinder", "frame": { "origin": origin, "z": z, "x": [1, 0, 0] }, "diameter": d, "length": l }]);
    let sides = [-60.0, 50.0].map(|y| block(&app, "Side", [80.0, 10.0, 260.0], [-40.0, y, 5.0]));
    let shaft = part(&app, "Shaft", bar([0.0, 1.0, 0.0], [0.0, 0.0, 0.0], 30.0, 160.0), [0.0, -80.0, 220.0]);
    let arm = block(&app, "Arm", [250.0, 40.0, 30.0], [16.0, -20.0, 205.0]);
    let a = block(&app, "A", [40.0, 40.0, 30.0], [-200.0, -20.0, 5.0]);
    let load = block(&app, "Load", [40.0, 40.0, 40.0], [220.0, -20.0, 235.0]);
    let root = document(&app)["root"].clone();
    for (name, kind, parent, child, limits) in [("S", "fixed", &sides[0], &shaft, Value::Null), ("L", "fixed", &arm, &load, Value::Null), ("Turn", "revolute", &sides[0], &arm, json!([-60, 60]))] {
        run(&app, json!({ "do": "put_joint", "assembly": root, "joint": { "name": name, "kind": kind, "parent": parent, "child": child, "origin": [0, 0, 220], "axis": [0, 1, 0], "limits": limits } }));
    }
    wire(&app, "W", &a, &load, json!({}));
    let r = call(&app, "wires", json!({}));
    assert_eq!(r["lost"], json!([]));
    for p in along(&points(&r["wires"][0])) {
        let in_shaft = p[1].abs() < 79.0 && p[0].hypot(p[2] - 220.0) < 14.5;
        assert!(!in_shaft && !inside(&p, [-39.0, -59.0, 5.0], [39.0, -51.0, 264.0]) && !inside(&p, [-39.0, 51.0, 5.0], [39.0, 59.0, 264.0]), "{p:?}");
    }
    assert!(!findings(&app).contains_key("wire_through"));
}

#[test]
fn a_terminal_close_to_another_part_still_has_a_way() {
    let app = app();
    block(&app, "Base", [600.0, 300.0, 5.0], [-300.0, -150.0, 0.0]);
    let first = component(&app, "First", "rev-spark-max", [0.0, 0.0, 5.0]);
    let power = component(&app, "PDH", "rev-pdh", [-180.0, 0.0, 5.0]);
    let size = {
        let scene = call(&app, "scene", json!({}));
        let leaf = scene["leaves"].as_array().unwrap().iter().find(|l| l["path"][0] == first).unwrap();
        let key = scene["shapes"][leaf["shape"].as_u64().unwrap() as usize]["key"].clone();
        let Ok(Reply::Bytes(b)) = app.invoke("body", &json!({ "key": key })) else { panic!("no body") };
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        let solid = serde_json::from_slice::<Value>(&b[4..4 + n]).unwrap()["solid"].clone();
        let v = |k: &str| -> P { std::array::from_fn(|i| solid[k][i].as_f64().unwrap()) };
        (v("low"), v("high"))
    };
    // Walls 1.5 mm before each side of the controller, as in a row of controllers
    let (low, high) = size;
    let (wide, deep, tall) = (high[0] - low[0], high[1] - low[1], high[2] - low[2]);
    block(&app, "Left", [10.0, deep, tall], [low[0] - 11.5, low[1], 5.0 + low[2]]);
    block(&app, "Right", [10.0, deep, tall], [high[0] + 1.5, low[1], 5.0 + low[2]]);
    block(&app, "Front", [wide, 10.0, tall], [low[0], low[1] - 11.5, 5.0 + low[2]]);
    block(&app, "Back", [wide, 10.0, tall], [low[0], high[1] + 1.5, 5.0 + low[2]]);
    wire(&app, "W", &power, &first, json!({ "channel": 0 }));
    assert_eq!(call(&app, "wires", json!({}))["lost"], json!([]));
    let f = findings(&app);
    assert!(f.contains_key("wire_tight"), "2.05 mm of copper do not fit into 1.5 mm: {:?}", f.keys());
    assert!(!f.contains_key("wire_through"));
}

#[test]
fn holes_for_cables_make_the_wires_shorter() {
    let app = app();
    let (a, b) = table(&app, None);
    for i in 0..3 {
        wire(&app, &format!("W{i}"), &a, &b, json!({ "channel": i }));
    }
    let total = |app: &Arc<App>| call(app, "analysis", json!({}))["wires"].as_array().unwrap().iter().map(|w| w["length_mm"].as_f64().unwrap()).sum::<f64>();
    let before = total(&app);
    let r = call(&app, "wire_holes", json!({ "wall": 1.5 }));
    let holes = r["found"]["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 1, "{r:#}");
    let (d, inner) = (holes[0]["diameter"].as_f64().unwrap(), holes[0]["inner"].as_f64().unwrap());
    // Three wires of 12 AWG are about 4 mm thick each
    assert!((8.0..16.0).contains(&inner) && d == inner + 3.0 && holes[0]["wires"].as_array().unwrap().len() == 3, "{r:#}");
    assert!((holes[0]["thickness"].as_f64().unwrap() - 6.0).abs() < 0.01);
    let steps = call(&app, "state", json!({}))["undo"].as_array().unwrap().len();
    run(&app, r["command"].clone());
    let wires = call(&app, "wires", json!({}));
    assert_eq!((wires["lost"].as_array().unwrap().len(), wires["grommets"].as_array().unwrap().len(), wires["grommets"][0]["wires"].as_u64()), (0, 1, Some(3)));
    let after = total(&app);
    assert!(before - after > 3.0 * 150.0, "{before} and {after}");
    assert!((before - after - r["found"]["saved_mm"].as_f64().unwrap()).abs() < 150.0, "{before}, {after} and {}", r["found"]["saved_mm"]);
    assert_eq!(call(&app, "wire_holes", json!({ "wall": 1.5 }))["command"], Value::Null, "one hole is enough");
    assert_eq!(call(&app, "state", json!({}))["undo"].as_array().unwrap().len(), steps + 1);
    call(&app, "undo", json!({}));
    assert_eq!(total(&app), before);
    assert!(app.invoke("wire_holes", &json!({ "wall": -1 })).is_err());
}

#[test]
fn the_power_circuit_is_checked() {
    let app = app();
    let id = chassis(&app);
    let radio = component(&app, "Radio", "vivid-vh-109", [130.0, 230.0, 60.0]);
    wire(&app, "Around", &id["Battery"], &id["PDH"], json!({ "kind": "positive", "awg": 6, "breaker_a": 120 }));
    wire(&app, "Brain", &id["PDH"], &id["roboRIO"], json!({ "channel": 20, "breaker_a": 15 }));
    wire(&app, "Radio fuse", &id["PDH"], &radio, json!({ "channel": 21, "breaker_a": 5, "awg": 18 }));
    let f = findings(&app);
    let is = |code: &str| (f[code]["level"].as_str().unwrap(), f[code]["rule"].as_str(), f[code]["detail"].as_str().unwrap());
    assert_eq!(is("main_bypass"), ("error", Some("R609"), "Around"));
    assert_eq!(is("main_minus"), ("error", None, "PDH"));
    let dark = is("device_no_power").2;
    assert!(dark.contains("Arm controller") && dark.contains("Arm motor") && !dark.contains("roboRIO") && !dark.contains("PDH") && !dark.contains("Battery"), "{dark}");
    let fuses: Vec<Value> = call(&app, "analysis", json!({}))["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "small_fuse").map(|f| json!([f["rule"], f["value"], f["limit"], f["detail"]])).collect();
    assert_eq!(json!(fuses), json!([["R615", 15.0, 10.0, "Brain"], ["R617", 5.0, 10.0, "Radio fuse"]]));
    assert!(!f.contains_key("controller_2026"));

    // A connector between the two does not hide it, and the right way is no finding
    let mut w = document(&app)["wires"][0].clone();
    let plug = block(&app, "Plug", [30.0, 30.0, 20.0], [0.0, 60.0, 66.0]);
    w["to"] = json!({ "instance": plug });
    run(&app, json!({ "do": "put_wire", "wire": w }));
    assert!(!findings(&app).contains_key("main_bypass"));
    wire(&app, "Second half", &plug, &id["PDH"], json!({ "kind": "positive", "awg": 6, "breaker_a": 120 }));
    assert_eq!(findings(&app)["main_bypass"]["detail"], "Around, Second half");
    run(&app, json!({ "do": "delete", "ids": [plug] }));
    let r = call(&app, "wires_propose", json!({}));
    run(&app, r["proposal"]["command"].clone());
    let f = findings(&app);
    assert!(["main_bypass", "main_minus", "device_no_power"].iter().all(|c| !f.contains_key(*c)), "{f:#?}");

    // Each season has its controller
    run(&app, json!({ "do": "set_project", "season": 2027 }));
    assert_eq!(findings(&app)["controller_2027"]["detail"], "roboRIO");
    component(&app, "Systemcore", "limelight-systemcore", [0.0, 230.0, 160.0]);
    run(&app, json!({ "do": "delete", "ids": [id["roboRIO"]] }));
    assert!(!findings(&app).contains_key("controller_2027"));
    run(&app, json!({ "do": "set_project", "season": 2026 }));
    let f = findings(&app);
    assert_eq!((f["controller_2026"]["rule"].as_str(), f["controller_2026"]["detail"].as_str()), (Some("R701"), Some("Systemcore")));
}

/// Hubs, battery, motors and servos of an FTC robot on a plate; the switch is a part of the team with the right name
fn ftc(app: &Arc<App>, motors: usize, servos: usize) -> HashMap<String, Value> {
    call(app, "new", json!({ "name": "FTC" }));
    block(app, "Deck", [440.0, 440.0, 4.0], [-220.0, -220.0, 60.0]);
    let mut out = HashMap::new();
    let mut add = |name: String, key: &str, at: P| out.insert(name.clone(), component(app, &name, key, at));
    add("Control Hub".into(), "rev-control-hub", [-80.0, 0.0, 64.0]);
    add("Battery".into(), "rev-slim-battery", [80.0, 0.0, 64.0]);
    for i in 0..motors {
        add(format!("Motor {}", i + 1), "gobilda-5203-312", [-180.0 + 50.0 * i as f64, 170.0, 100.0]);
    }
    for i in 0..servos {
        add(format!("Servo {}", i + 1), "gobilda-servo-2000-torque", [-180.0 + 50.0 * i as f64, -170.0, 100.0]);
    }
    out
}

#[test]
fn an_ftc_robot_gets_its_wires() {
    let app = app();
    let id = ftc(&app, 5, 2);
    let propose = || call(&app, "wires_propose", json!({}))["proposal"].clone();
    let r = propose();
    let missing: Vec<&str> = r["missing"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(missing, ["main_breaker", "hub"], "the switch, and a hub for the fifth motor");
    component(&app, "Expansion Hub", "rev-expansion-hub", [-80.0, 0.0, 120.0]);
    let switch = block(&app, "Power switch", [30.0, 20.0, 20.0], [150.0, 100.0, 64.0]);
    let r = propose();
    assert_eq!((&r["missing"], &r["notes"]), (&json!([]), &json!([])));
    let wires = r["wires"].as_array().unwrap();
    let mut names: Vec<&str> = wires.iter().map(|w| w["name"].as_str().unwrap()).collect();
    names.retain(|n| !n.starts_with("Motor"));
    assert_eq!(names, ["Battery", "Control Hub power", "Expansion Hub power", "Expansion Hub data", "Servo 1 servo cable", "Servo 2 servo cable"]);
    let of = |name: &str| wires.iter().find(|w| w["name"] == name).unwrap();
    // All power goes through the switch
    assert!(of("Battery")["to"]["instance"] == switch && of("Control Hub power")["from"]["instance"] == switch);
    assert_eq!((of("Battery")["awg"].as_u64(), of("Battery")["breaker_a"].as_f64(), of("Motor 1 power")["awg"].as_u64()), (Some(18), Some(20.0), Some(18)));
    let on_first = wires.iter().filter(|w| w["name"].as_str().unwrap().ends_with("power") && w["from"]["instance"] == id["Control Hub"] && w["name"].as_str().unwrap().starts_with("Motor")).count();
    assert!((1..=4).contains(&on_first), "a hub has four motor ports, not {on_first}");
    run(&app, r["command"].clone());
    assert_eq!((propose()["command"].clone(), call(&app, "wires", json!({}))["lost"].clone()), (Value::Null, json!([])));
    let f = findings(&app);
    let wrong: Vec<&String> = f.iter().filter(|(_, f)| f["level"] == "error" || f["level"] == "warning").map(|x| x.0).collect();
    assert!(wrong.iter().all(|c| ["wire_hangs"].contains(&c.as_str())), "{wrong:?}");

    // What the rules of FTC do not allow
    wire(&app, "Around", &id["Battery"], &id["Control Hub"], json!({ "awg": 20, "breaker_a": 20 }));
    component(&app, "Third hub", "rev-expansion-hub", [-80.0, 0.0, 180.0]);
    let f = findings(&app);
    let is = |code: &str| (f[code]["level"].as_str().unwrap(), f[code]["rule"].as_str().unwrap(), f[code]["detail"].as_str().unwrap());
    assert_eq!(is("main_switch_bypass"), ("error", "FTC R603", "Around"));
    assert_eq!(is("ftc_wire"), ("error", "FTC R609", "Around"));
    assert_eq!(is("hub_count"), ("error", "FTC R701", "Expansion Hub, Third hub"));
    assert_eq!(f["device_no_power"]["detail"], "Third hub");
    for i in 0..9 {
        let servo = &id[if i % 2 == 0 { "Servo 1" } else { "Servo 2" }];
        let motor = &id[&format!("Motor {}", i % 5 + 1)];
        wire(&app, &format!("M{i}"), &id["Control Hub"], motor, json!({ "awg": 18, "breaker_a": null }));
        wire(&app, &format!("S{i}"), &id["Control Hub"], servo, json!({ "kind": "signal", "breaker_a": null }));
    }
    let f = findings(&app);
    assert_eq!((f["hub_ports"]["rule"].as_str(), f["hub_ports"]["limit"].as_f64(), f["hub_ports"]["detail"].as_str()), (Some("FTC R505"), Some(8.0), Some("Control Hub")));
}

#[test]
fn two_robots_in_one_project_have_two_circuits() {
    let app = app();
    chassis(&app);
    let first = call(&app, "wires_propose", json!({}))["proposal"].clone();
    for (name, key, at) in [
        ("Battery 2", "mk-es17-12", [3000.0, 0.0, 60.0]), ("Breaker 2", "bussmann-cb285-120", [3000.0, 130.0, 60.0]), ("PDH 2", "rev-pdh", [3000.0, -170.0, 60.0]),
        ("roboRIO 2", "ni-roborio-2", [3000.0, 230.0, 60.0]), ("Kraken", "wcp-kraken-x60", [3200.0, 0.0, 60.0]),
    ] {
        component(&app, name, key, at);
    }
    let r = call(&app, "wires_propose", json!({}))["proposal"].clone();
    let count = |r: &Value| r["wires"].as_array().unwrap().len();
    // Plus, plus, minus, the controller, the motor, and CAN from the controller to the motor and the power distribution
    assert_eq!(count(&r), count(&first) + 7, "{:#}", r["wires"]);
    let place = |v: &Value| document(&app)["assemblies"][0]["instances"].as_array().unwrap().iter().find(|i| i["id"] == *v).map(|i| i["transform"]["at"][0].as_f64().unwrap() > 1500.0);
    for w in r["wires"].as_array().unwrap() {
        let [a, b] = ["from", "to"].map(|e| place(&w[e]["instance"]).unwrap_or(false));
        assert_eq!(a, b, "{}", w["name"]);
    }
    run(&app, r["command"].clone());
    let f = findings(&app);
    assert!(!f.contains_key("channel_shared") && !f.contains_key("main_bypass"), "{f:#?}");
}
