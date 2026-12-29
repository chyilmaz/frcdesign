//! Patterns, mirror, groups, locks and replacing as the window asks for them.
//!
//! FRC_GEOMETRY is the path of the geometry program; `tools/test.sh` sets it.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-app-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(data: &Path) -> Arc<App> {
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    Arc::new(App::new(Places { geometry: geometry.into(), data: data.into() }).unwrap())
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(b)) => panic!("{name} gave {} bytes", b.len()),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn error(app: &Arc<App>, name: &str, args: Value) -> String {
    match app.invoke(name, &args) {
        Err(e) => e,
        Ok(_) => panic!("{name} must fail"),
    }
}

fn bytes(app: &Arc<App>, name: &str, args: Value) -> Vec<u8> {
    match app.invoke(name, &args) {
        Ok(Reply::Bytes(b)) => b,
        Ok(Reply::Json(v)) => panic!("{name} gave {v}"),
        Err(e) => panic!("{name}: {e}"),
    }
}

/// Head of a body
fn body(app: &Arc<App>, key: &Value) -> Value {
    let b = bytes(app, "body", json!({ "key": key }));
    let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
    serde_json::from_slice(&b[4..4 + n]).unwrap()
}

fn drilled(app: &Arc<App>, name: &str, size: [f64; 3], holes: Vec<[f64; 2]>, at: [f64; 3], degrees: f64) {
    use frc_model::*;
    let root = call(app, "state", json!({}))["document"]["root"].clone();
    let mut part = Part::plate(name, size[0], size[1], size[2]);
    let frame = math::Frame { origin: [0.0, 0.0, size[2]], ..Default::default() };
    part.features.push(Feature::new("Holes", FeatureKind::Hole { frame, points: holes, diameter: 5.1, depth: None, counterbore: None }));
    let turn = Transform { at, ..Transform::turn([0.0, 0.0, 1.0], degrees.to_radians()) };
    call(app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root, "transform": turn } } }));
}

struct Items(Arc<App>);

impl Items {
    /// Two plates with screws in the two holes that they share, and a loose one
    fn new() -> Items {
        let app = app_in(&folder());
        drilled(&app, "Base", [200.0, 100.0, 6.0], vec![[20.0, 20.0], [20.0, 80.0], [180.0, 20.0]], [0.0; 3], 0.0);
        drilled(&app, "Tab", [60.0, 100.0, 6.0], vec![[20.0, 20.0], [20.0, 80.0]], [0.0, 0.0, 6.0], 0.0);
        drilled(&app, "Loose", [30.0, 20.0, 10.0], vec![[15.0, 10.0]], [300.0, 40.0, 0.0], 0.0);
        let r = call(&app, "add_screws", json!({ "paths": [] }));
        assert_eq!(r["screws"]["added"], 2, "{}", r["screws"]);
        Items(app)
    }
    fn document(&self) -> Value {
        call(&self.0, "state", json!({}))["document"].clone()
    }
    fn root(&self) -> Value {
        let d = self.document();
        d["assemblies"].as_array().unwrap().iter().find(|a| a["id"] == d["root"]).unwrap().clone()
    }
    fn path(&self, name: &str) -> Value {
        json!([self.root()["instances"].as_array().unwrap().iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("{name}"))["id"]])
    }
    /// Low and high corner of an item in the robot
    fn size(&self, path: &Value) -> [[f64; 3]; 2] {
        let scene = call(&self.0, "scene", json!({}));
        let leaf = scene["leaves"].as_array().unwrap().iter().find(|l| l["path"] == *path).unwrap();
        let head = body(&self.0, &scene["shapes"][leaf["shape"].as_u64().unwrap() as usize]["key"]);
        let m: Vec<f64> = leaf["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let c = |name: &str, i: usize| head["solid"][name][i].as_f64().unwrap();
        let mut out = [[f64::MAX; 3], [f64::MIN; 3]];
        for n in 0..8 {
            let p: [f64; 3] = std::array::from_fn(|i| c(if n >> i & 1 == 1 { "high" } else { "low" }, i));
            for k in 0..3 {
                let v = m[k] * p[0] + m[4 + k] * p[1] + m[8 + k] * p[2] + m[12 + k];
                (out[0][k], out[1][k]) = (out[0][k].min(v), out[1][k].max(v));
            }
        }
        out
    }
    fn middle(&self, name: &str) -> [f64; 3] {
        let b = self.size(&self.path(name));
        std::array::from_fn(|i| (b[0][i] + b[1][i]) / 2.0)
    }
    fn arrange(&self, paths: Value, tool: Value) -> Value {
        let mut args = tool;
        args["paths"] = paths;
        let before = self.document();
        args["preview"] = json!(true);
        let preview = call(&self.0, "arrange", args.clone());
        assert_eq!(self.document(), before, "a preview changes nothing");
        args["preview"] = json!(false);
        let done = call(&self.0, "arrange", args);
        // What the preview showed is there now
        let scene = call(&self.0, "scene", json!({}));
        for g in preview["ghosts"].as_array().unwrap() {
            let at = |m: &Value| -> Vec<f64> { m.as_array().unwrap()[12..15].iter().map(|v| v.as_f64().unwrap()).collect() };
            let turned = g["matrix"][0].as_f64().unwrap() * g["matrix"][5].as_f64().unwrap() * g["matrix"][10].as_f64().unwrap() < 0.0;
            let there = scene["leaves"].as_array().unwrap().iter().any(|l| at(&l["matrix"]).iter().zip(at(&g["matrix"])).all(|(a, b)| (a - b).abs() < 1e-4));
            assert!(turned || there, "{g}");
        }
        done
    }
    fn count(&self, name: &str) -> usize {
        self.root()["instances"].as_array().unwrap().iter().filter(|i| i["name"].as_str().unwrap().starts_with(name)).count()
    }
}

fn near(a: [f64; 3], b: [f64; 3]) {
    assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3), "{a:?} is not {b:?}");
}

#[test]
fn a_row_takes_its_screws_along() {
    let i = Items::new();
    let joints = i.root()["joints"].as_array().unwrap().len();
    let screws = i.root()["instances"].as_array().unwrap().len() - 3;
    // The screws are joined to the base
    let r = i.arrange(json!([i.path("Base")]), json!({ "tool": "linear", "axis": [0, 1, 0], "gap": 120.0, "count": 3 }));
    assert_eq!((i.count("Base"), i.root()["instances"].as_array().unwrap().len()), (3, 3 + screws + 2 * (1 + screws)));
    assert!(i.root()["joints"].as_array().unwrap().len() > joints);
    let mut at: Vec<f64> = r["paths"].as_array().unwrap().iter().map(|p| i.size(p)[0][1]).collect();
    at.sort_by(f64::total_cmp);
    assert!(at.iter().any(|x| (x - 120.0).abs() < 1e-6) && at.iter().any(|x| (x - 240.0).abs() < 1e-6), "{at:?}");
    // One step back takes all of it away
    call(&i.0, "undo", json!({}));
    assert_eq!(i.count("Base"), 1);
    // Without a distance the copies are beside each other
    let r = i.arrange(json!([i.path("Loose")]), json!({ "tool": "linear", "axis": [0, 1, 0], "count": 2 }));
    assert_eq!(r["facts"]["gap"], 25.4);
    for (count, text) in [(1, "from 2 to 200"), (900, "from 2 to 200")] {
        assert!(error(&i.0, "arrange", json!({ "paths": [i.path("Loose")], "tool": "linear", "axis": [1, 0, 0], "count": count })).contains(text));
    }
}

#[test]
fn a_circle_and_a_mirror() {
    let i = Items::new();
    let r = i.arrange(json!([i.path("Loose")]), json!({ "tool": "circular", "axis": [0, 0, 1], "center": [0, 0, 0], "count": 4 }));
    let mut at: Vec<[i64; 2]> = r["paths"].as_array().unwrap().iter().map(|p| i.size(p)).map(|b| [0, 1].map(|k| ((b[0][k] + b[1][k]) / 2.0).round() as i64)).collect();
    at.sort();
    assert_eq!(at, [[-315, -50], [-50, 315], [50, -315]]);
    call(&i.0, "undo", json!({}));

    // The loose block is equal on both sides, so the same part is used again
    let parts = i.document()["parts"].as_array().unwrap().len();
    let r = i.arrange(json!([i.path("Loose")]), json!({ "tool": "mirror", "normal": [0, 1, 0], "at": 0.0 }));
    let b = i.size(&r["paths"][0]);
    near(b[0], [300.0, -60.0, 0.0]);
    assert_eq!(i.document()["parts"].as_array().unwrap().len(), parts);
    // Now both have a partner
    assert!(error(&i.0, "arrange", json!({ "paths": [i.path("Loose")], "tool": "mirror", "normal": [0, 1, 0] })).contains("already"));

    // The base with its three holes is only turned over
    i.arrange(json!([i.path("Base")]), json!({ "tool": "mirror", "normal": [0, 1, 0], "at": -100.0 }));
    assert_eq!(i.document()["parts"].as_array().unwrap().len(), parts);
    call(&i.0, "undo", json!({}));

    // With blind holes the mirrored form is another part
    drilled(&i.0, "Blind", [200.0, 100.0, 6.0], vec![[20.0, 20.0], [20.0, 80.0], [180.0, 20.0]], [0.0; 3], 0.0);
    let mut blind = i.document()["parts"].as_array().unwrap().iter().find(|p| p["name"] == "Blind").unwrap().clone();
    blind["features"][1]["depth"] = json!(3.0);
    let feature = blind["features"][1].clone();
    call(&i.0, "run", json!({ "command": { "do": "put_feature", "part": blind["id"], "feature": feature } }));
    let parts = parts + 1;
    let r = i.arrange(json!([i.path("Blind")]), json!({ "tool": "mirror", "normal": [0, 1, 0], "at": -100.0 }));
    assert_eq!(r["notes"], json!([]));
    assert_eq!(i.document()["parts"].as_array().unwrap().len(), parts + 1);
    let scene = call(&i.0, "scene", json!({}));
    let mirrored = r["paths"].as_array().unwrap().iter().find(|p| (i.size(p)[1][0] - i.size(p)[0][0] - 200.0).abs() < 1e-6).unwrap();
    near(i.size(mirrored)[0], [0.0, -300.0, 0.0]);
    // The third hole is at y 20, and so it must be at -220 now
    let leaf = scene["leaves"].as_array().unwrap().iter().find(|l| l["path"] == *mirrored).unwrap();
    let head = body(&i.0, &scene["shapes"][leaf["shape"].as_u64().unwrap() as usize]["key"]);
    let m: Vec<f64> = leaf["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let mut holes: Vec<[i64; 2]> = head["solid"]["faces"].as_array().unwrap().iter().filter(|f| f["surface"] == "cylinder").map(|f| {
        let c: Vec<f64> = f["center"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        [0, 1].map(|k| (m[k] * c[0] + m[4 + k] * c[1] + m[8 + k] * c[2] + m[12 + k]).round() as i64)
    }).collect();
    holes.sort();
    assert_eq!(holes, [[20, -280], [20, -220], [180, -220]]);
}

#[test]
fn align_distribute_and_centre() {
    let i = Items::new();
    drilled(&i.0, "Second", [30.0, 20.0, 10.0], vec![[5.0, 5.0]], [500.0, 90.0, 30.0], 0.0);
    drilled(&i.0, "Third", [10.0, 10.0, 10.0], vec![[5.0, 5.0]], [340.0, 200.0, 0.0], 30.0);
    let three = json!([i.path("Loose"), i.path("Second"), i.path("Third")]);
    i.arrange(three.clone(), json!({ "tool": "distribute", "axis": 0 }));
    let at = ["Loose", "Second", "Third"].map(|n| i.middle(n)[0]);
    assert!((at[2] - (at[0] + at[1]) / 2.0).abs() < 1e-3, "{at:?}");
    i.arrange(three, json!({ "tool": "align", "axis": 1, "side": "low" }));
    let low = i.size(&i.path("Loose"))[0][1];
    assert!((i.size(&i.path("Second"))[0][1] - low).abs() < 1e-6 && low == 40.0);
    // The third one goes between the other two
    i.arrange(json!([i.path("Loose"), i.path("Second"), i.path("Third")]), json!({ "tool": "between" }));
    assert!((i.middle("Third")[0] - (330.0 + 500.0) / 2.0).abs() < 1e-3);
    let faces = json!([[[0, 0, 0], [0, 0, 1]], [[0, 0, 100], [0, 0, -1]]]);
    i.arrange(json!([i.path("Third")]), json!({ "tool": "between", "faces": faces }));
    assert!((i.middle("Third")[2] - 50.0).abs() < 1e-3);
    i.arrange(json!([i.path("Third")]), json!({ "tool": "center", "axis": 1 }));
    assert!(i.middle("Third")[1].abs() < 1e-3);
    // The base goes with the tab and the screws, because they are joined
    let r = i.arrange(json!([i.path("Base")]), json!({ "tool": "place", "to": [null, null, 100.0] }));
    near(r["facts"]["center"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>().try_into().unwrap(), [100.0, 50.0, 3.0]);
    near(i.middle("Base"), [100.0, 50.0, 100.0]);
    for (args, text) in [
        (json!({ "tool": "align", "axis": 0, "side": "low" }), "at least two"), (json!({ "tool": "distribute", "axis": 0 }), "at least three"), (json!({ "tool": "between" }), "two outer"),
        (json!({ "tool": "between", "faces": [[[0, 0, 0], [0, 0, 1]], [[0, 0, 1], [0, 1, 0]]] }), "not parallel"),
    ] {
        let mut args = args;
        args["paths"] = json!([i.path("Loose")]);
        assert!(error(&i.0, "arrange", args).contains(text), "{text}");
    }
}

#[test]
fn an_angle_and_a_straight_part() {
    let i = Items::new();
    let before = i.middle("Loose");
    i.arrange(json!([i.path("Loose")]), json!({ "tool": "turn", "axis": [0.2, 0.3, 1], "degrees": 17.0 }));
    let turned = i.size(&i.path("Loose"));
    assert!(turned[1][2] - turned[0][2] > 11.0);
    near(i.middle("Loose"), before);
    i.arrange(json!([i.path("Loose")]), json!({ "tool": "straighten" }));
    let b = i.size(&i.path("Loose"));
    near([b[1][0] - b[0][0], b[1][1] - b[0][1], b[1][2] - b[0][2]], [30.0, 20.0, 10.0]);
    near(i.middle("Loose"), before);
    assert!(error(&i.0, "arrange", json!({ "paths": [i.path("Loose")], "tool": "straighten" })).contains("already straight"));
}

#[test]
fn a_locked_item_does_not_move() {
    let i = Items::new();
    let id = i.path("Loose")[0].clone();
    call(&i.0, "run", json!({ "command": { "do": "lock", "ids": [id], "locked": true } }));
    for (name, args) in [
        ("arrange", json!({ "paths": [[id]], "tool": "center", "axis": 0 })), ("run", json!({ "command": { "do": "delete", "ids": [id] } })),
        ("move", json!({ "paths": [[id]], "by": { "at": [1, 0, 0], "rotation": [0, 0, 0, 1] } })),
    ] {
        assert!(error(&i.0, name, args).ends_with("\"Loose\" is locked"));
    }
    call(&i.0, "run", json!({ "command": { "do": "lock", "ids": [id], "locked": false } }));
    call(&i.0, "arrange", json!({ "paths": [[id]], "tool": "center", "axis": 0 }));
    assert!(i.document()["assemblies"][0]["instances"].as_array().unwrap().iter().all(|x| x["locked"].is_null()));
}

#[test]
fn another_part_takes_the_place() {
    let i = Items::new();
    // The same holes, and longer: everything stays
    drilled(&i.0, "Long tab", [90.0, 100.0, 6.0], vec![[20.0, 20.0], [20.0, 80.0]], [0.0, 400.0, 0.0], 0.0);
    drilled(&i.0, "Thick tab", [60.0, 100.0, 9.0], vec![[20.0, 20.0], [20.0, 80.0]], [0.0, 600.0, 0.0], 0.0);
    let part = |name: &str| i.document()["parts"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].clone();
    let (tab, before) = (i.path("Tab"), i.root());
    let r = call(&i.0, "replace", json!({ "paths": [tab], "source": { "type": "part", "id": part("Long tab") } }));
    assert_eq!((&r["notes"], &r["holes"]), (&json!([]), &json!([2, 2])));
    near(i.size(&tab)[0], [0.0, 0.0, 6.0]);
    near(i.size(&tab)[1], [90.0, 100.0, 12.0]);
    assert_eq!(i.root()["joints"], before["joints"]);
    assert_eq!(i.root()["instances"].as_array().unwrap().len(), before["instances"].as_array().unwrap().len());
    // Its screws are too short for the thick one, and the window says it
    let r = call(&i.0, "replace", json!({ "paths": [tab], "source": { "type": "part", "id": part("Thick tab") } }));
    assert!(r["notes"][0]["text"].as_str().unwrap().contains("were removed"), "{}", r["notes"]);
    near(i.size(&tab)[0], [0.0, 0.0, 6.0]);
    call(&i.0, "undo", json!({}));
    // A component; a group is refused
    let r = call(&i.0, "replace", json!({ "paths": [i.path("Loose")], "source": { "type": "component", "key": "rev-neo-550" } }));
    assert_eq!(r["replaced"], 1);
    assert!(error(&i.0, "replace", json!({ "paths": [tab], "source": { "type": "component", "key": "nothing" } })).contains("library"));
}

#[test]
fn all_modules_are_replaced_at_once() {
    let i = Items::new();
    call(&i.0, "new", json!({ "name": "R" }));
    call(&i.0, "template", json!({ "template": { "template": "swerve_chassis", "length_mm": 700, "width_mm": 650, "module": "sds-mk4i", "motor": "wcp-kraken-x60" } }));
    let used = |key: &str| i.document()["assemblies"].as_array().unwrap().iter().flat_map(|a| a["instances"].as_array().unwrap().clone()).filter(|x| x["source"]["key"] == key).collect::<Vec<_>>();
    let first = used("sds-mk4i")[0]["id"].clone();
    let scene = call(&i.0, "scene", json!({}));
    let module = scene["leaves"].as_array().unwrap().iter().find(|l| l["path"].as_array().unwrap().last() == Some(&first)).unwrap()["path"].clone();
    let before = i.size(&module);
    let r = call(&i.0, "replace", json!({ "paths": [module], "source": { "type": "component", "key": "sds-mk4n" }, "all": true }));
    assert_eq!(r["replaced"], 4);
    assert_eq!((used("sds-mk4n").len(), used("sds-mk4i").len()), (4, 0));
    let after = i.size(&module);
    // It stands on the same height, near the same place
    assert!((before[0][2] - after[0][2]).abs() < 1.0 && (before[0][0] - after[0][0]).abs() < 60.0, "{before:?} {after:?}");
}

#[test]
fn the_centre_of_mass_and_the_steps() {
    let i = Items::new();
    let r = call(&i.0, "balance", json!({ "paths": [i.path("Loose")] }));
    let kg = 2700.0 * (30.0 * 20.0 - std::f64::consts::PI * 2.55 * 2.55) * 10.0 * 1e-9;
    assert!((r["chosen"]["kg"].as_f64().unwrap() - kg).abs() < 1e-4, "{r}");
    near(serde_json::from_value(r["chosen"]["center"].clone()).unwrap(), [315.0, 50.0, 5.0]);
    let mass = call(&i.0, "analysis", json!({}))["mass"]["mass_kg"].as_f64().unwrap();
    assert!((r["robot"]["kg"].as_f64().unwrap() - mass).abs() < 1e-9);
    // Each leaf is added once
    let r = call(&i.0, "build_steps", json!({}));
    let mut all: Vec<u64> = r["steps"].as_array().unwrap().iter().flat_map(|s| s["leaves"].as_array().unwrap()).map(|l| l.as_u64().unwrap()).collect();
    all.sort();
    assert_eq!(all, (0..r["leaves"].as_u64().unwrap()).collect::<Vec<_>>());
    assert_eq!(r["steps"][0]["first"], true);
}
