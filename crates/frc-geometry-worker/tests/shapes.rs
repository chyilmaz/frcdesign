//! Real shapes through the real geometry process, compared with calculated values.

use frc_geometry::files::{self, Item, Line};
use frc_geometry::protocol::{Child, Curve, Node, Product, Request, Surface};
use frc_geometry::{Body, Engine, Failure, canonical};
use frc_model::sketch::Sketch;
use frc_model::*;
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn assets() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-assets-{}", Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine() -> Engine {
    Engine::new(env!("CARGO_BIN_EXE_frc-geometry").into(), assets(), 1, Duration::from_secs(60))
}

fn features(kinds: Vec<FeatureKind>) -> Vec<Feature> {
    kinds.into_iter().map(|k| Feature::new("Step", k)).collect()
}

fn body(e: &Engine, kinds: Vec<FeatureKind>) -> Arc<Body> {
    e.body(&canonical(&features(kinds)).0).unwrap_or_else(|f| panic!("{f}"))
}

fn near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a}, expected {b}");
}

fn block(size: [f64; 3], mode: Mode) -> FeatureKind {
    FeatureKind::Box { frame: Frame::default(), size, mode }
}

fn hole(points: Vec<[f64; 2]>, diameter: f64, depth: Option<f64>, z: f64) -> FeatureKind {
    FeatureKind::Hole { frame: Frame { origin: [0.0, 0.0, z], ..Frame::default() }, points, diameter, depth, counterbore: None }
}

#[test]
fn a_plate_with_holes_and_round_corners() {
    let e = engine();
    let points: Vec<[f64; 2]> = (0..20).map(|i| [10.0 + 9.0 * (i % 10) as f64, if i < 10 { 15.0 } else { 45.0 }]).collect();
    let b = body(&e, vec![
        block([100.0, 60.0, 6.0], Mode::Add),
        hole(points, 5.0, None, 6.0),
        FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius: 5.0 },
    ]);
    let area = 100.0 * 60.0 - 20.0 * PI * 2.5f64.powi(2) - (4.0 - PI) * 25.0;
    near(b.solid.volume, area * 6.0, 1e-6);
    assert_eq!((b.solid.faces.len(), b.solid.bodies), (6 + 20 + 4, 1));
    near(b.solid.high[0], 100.0, 1e-6);
    // The Z axis is not parallel to the edges of the holes, so only the corners became round
    let holes = b.solid.faces.iter().filter(|f| matches!(f.surface, Surface::Cylinder { hole: true, .. })).count();
    assert_eq!(holes, 20);
}

#[test]
fn every_solid_has_its_calculated_volume() {
    let e = engine();
    let f = Frame::on([5.0, 6.0, 7.0], [1.0, 2.0, 3.0]);
    let hex = |w: f64| w * w * 3f64.sqrt() / 2.0;
    let cases = [
        (FeatureKind::Tube { frame: f, width: 50.8, height: 25.4, wall: 1.5875, length: 700.0 }, (50.8 * 25.4 - 47.625 * 22.225) * 700.0),
        (FeatureKind::Cylinder { frame: f, diameter: 28.575, length: 7.9375, bore: Bore::Hex { across_flats: 12.7 }, mode: Mode::Add },
            (PI * 28.575f64.powi(2) / 4.0 - hex(12.7)) * 7.9375),
        (FeatureKind::HexShaft { frame: f, across_flats: 12.7, length: 300.0, bore: Bore::Round { diameter: 5.0 } }, (hex(12.7) - PI * 6.25) * 300.0),
        (FeatureKind::Extrude { frame: f, sketch: Sketch::circle([3.0, 4.0], 10.0), depth: 8.0, symmetric: true, mode: Mode::Add }, PI * 800.0),
        (FeatureKind::Revolve { frame: f, sketch: Sketch::rectangle([20.0, 0.0], 5.0, 10.0), angle: 90.0, mode: Mode::Add },
            PI / 4.0 * (25f64.powi(2) - 20f64.powi(2)) * 10.0),
        (FeatureKind::Revolve { frame: f, sketch: Sketch::rectangle([20.0, 0.0], 5.0, 10.0), angle: 360.0, mode: Mode::Add },
            PI * (25f64.powi(2) - 20f64.powi(2)) * 10.0),
    ];
    for (kind, volume) in cases {
        near(body(&e, vec![kind]).solid.volume, volume, 1e-6 * volume);
    }
}

#[test]
fn inertia_is_about_the_centre_of_mass() {
    let b = body(&engine(), vec![FeatureKind::Box { frame: Frame { origin: [500.0, 0.0, 0.0], ..Frame::default() }, size: [30.0, 20.0, 10.0], mode: Mode::Add }]);
    let v = 6000.0;
    near(b.solid.center[0], 515.0, 1e-6);
    near(b.solid.inertia[0], v * (400.0 + 100.0) / 12.0, 1e-3);
    near(b.solid.inertia[2], v * (900.0 + 400.0) / 12.0, 1e-3);
}

#[test]
fn gears_and_sprockets_are_solids() {
    let e = engine();
    for teeth in [14, 60] {
        let b = body(&e, vec![FeatureKind::Gear {
            frame: Frame::default(), teeth, module_mm: 1.27, width: 12.7, pressure_angle: 14.5, backlash: 0.0, bore: Bore::Hex { across_flats: 12.7 / 2.0 },
        }]);
        near(b.solid.high[0], 1.27 * (teeth as f64 / 2.0 + 1.0), 1e-3);
        // Teeth and gaps are nearly equal, so the area is near the one of the pitch circle
        let disc = PI * (0.635 * teeth as f64).powi(2) * 12.7;
        let bore = 6.35f64.powi(2) * 3f64.sqrt() / 2.0 * 12.7;
        assert!(((b.solid.volume + bore) / disc - 1.0).abs() < 0.06, "{}", (b.solid.volume + bore) / disc);
    }
    let b = body(&e, vec![FeatureKind::Sprocket { frame: Frame::default(), teeth: 22, pitch: 6.35, roller: 3.302, width: 2.8, bore: Bore::None }]);
    assert_eq!(b.solid.bodies, 1);
}

#[test]
fn pulleys_and_letters_are_exact_solids() {
    let e = engine();
    for profile in [BeltProfile::Htd5m, BeltProfile::Htd3m, BeltProfile::Gt2_3m, BeltProfile::Gt2_2m] {
        let b = body(&e, vec![FeatureKind::Pulley { frame: Frame::default(), teeth: 24, profile, width: 10.0, clearance: 0.0, bore: Bore::Round { diameter: 5.0 } }]);
        // A tooth is not exactly on the X axis, so the box can be a little smaller than the circle
        near(b.solid.high[0].max(b.solid.high[1]), profile.outside(24), 0.2);
        let (high, low) = (profile.outside(24), profile.outside(24) - profile.groove().depth);
        assert!(b.solid.volume < PI * (high * high - 6.25) * 10.0 && b.solid.volume > PI * (low * low - 6.25) * 10.0);
        assert_eq!(b.solid.bodies, 1);
    }
    let text = |text: &str, mode, z| FeatureKind::Text { frame: Frame { origin: [50.0, 15.0, z], ..Frame::default() }, text: text.into(), height: 12.0, depth: 1.0, mode };
    let area = |t: &str| frc_model::text::regions(t, 12.0).iter()
        .map(|r| frc_model::sketch::area(&frc_model::sketch::flatten(&r.outer)).abs() - r.holes.iter().map(|h| frc_model::sketch::area(&frc_model::sketch::flatten(h)).abs()).sum::<f64>()).sum::<f64>();
    let sign = body(&e, vec![block([100.0, 30.0, 3.0], Mode::Add), text("Ağrı 8", Mode::Add, 3.0)]);
    near(sign.solid.volume, 9000.0 + area("Ağrı 8"), 0.01 * area("Ağrı 8"));
    let cut = body(&e, vec![block([100.0, 30.0, 3.0], Mode::Add), text("Ağrı 8", Mode::Cut, 2.0)]);
    near(cut.solid.volume + sign.solid.volume, 18000.0, 1e-3);
    assert_eq!(sign.solid.bodies, 1);
}

#[test]
fn patterns_and_mirrors_repeat_a_step() {
    let e = engine();
    let mut list = features(vec![block([100.0, 60.0, 5.0], Mode::Add), hole(vec![[10.0, 10.0]], 4.0, None, 5.0)]);
    let one = PI * 4.0 * 5.0;
    let hole_id = list[1].id;
    let pattern = |feature| FeatureKind::LinearPattern {
        feature, direction: [1.0, 0.0, 0.0], spacing: 12.7, count: 5,
        second: Some(Repeat { direction: [0.0, 1.0, 0.0], spacing: 20.0, count: 2 }),
    };
    list.push(Feature::new("P", pattern(hole_id)));
    let b = e.body(&canonical(&list).0).unwrap();
    near(b.solid.volume, 30000.0 - 10.0 * one, 1e-6);

    list[2].kind = FeatureKind::CircularPattern { feature: hole_id, center: [30.0, 30.0, 0.0], axis: [0.0, 0.0, 1.0], count: 4, angle: 360.0 };
    near(e.body(&canonical(&list).0).unwrap().solid.volume, 30000.0 - 4.0 * one, 1e-6);

    list[2].kind = FeatureKind::Mirror { feature: hole_id, center: [50.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0] };
    let b = e.body(&canonical(&list).0).unwrap();
    near(b.solid.volume, 30000.0 - 2.0 * one, 1e-6);
    near(b.solid.center[0], 50.0, 1e-6);
    list[2].enabled = false;
    near(e.body(&canonical(&list).0).unwrap().solid.volume, 30000.0 - one, 1e-6);
}

#[test]
fn a_failed_step_is_named_and_the_process_lives() {
    let e = engine();
    let bad = vec![block([20.0, 20.0, 5.0], Mode::Add), FeatureKind::Fillet { edges: EdgeSet::All, radius: 9.0 }];
    let Err(Failure::Operation(f)) = e.body(&canonical(&features(bad)).0) else { panic!("a radius that does not fit") };
    assert_eq!(f.step, Some(1), "{}", f.message);
    let gone = vec![block([20.0, 20.0, 5.0], Mode::Add), FeatureKind::Chamfer { edges: EdgeSet::Near { points: vec![[10.0, 0.0, 2.5]] }, distance: 1.0 }];
    let Err(Failure::Operation(f)) = e.body(&canonical(&features(gone)).0) else { panic!("an edge that does not exist") };
    assert!(f.message.contains("does not exist any more"), "{}", f.message);
    let nothing = vec![block([20.0, 20.0, 5.0], Mode::Add), block([30.0, 30.0, 30.0], Mode::Cut)];
    let Err(Failure::Operation(f)) = e.body(&canonical(&features(nothing)).0) else { panic!("nothing is left") };
    assert!(f.message.contains("nothing is left"), "{}", f.message);
    body(&e, vec![block([1.0, 2.0, 3.0], Mode::Add)]);
}

#[test]
fn a_chosen_edge_is_found_after_the_part_became_longer() {
    let e = engine();
    for length in [20.0, 35.0] {
        let edge = EdgeSet::Near { points: vec![[10.0, 0.0, 5.0]] };
        let b = body(&e, vec![block([length, 20.0, 5.0], Mode::Add), FeatureKind::Chamfer { edges: edge, distance: 1.0 }]);
        near(b.solid.volume, length * 20.0 * 5.0 - 0.5 * length, 1e-6);
    }
}

#[test]
fn a_crash_and_a_time_limit_end_only_the_process() {
    let e = engine();
    assert_eq!(e.raw(&Request::Crash), Err(Failure::Stopped));
    body(&e, vec![block([1.0, 2.0, 3.0], Mode::Add)]);
    let short = Engine::new(env!("CARGO_BIN_EXE_frc-geometry").into(), assets(), 1, Duration::from_millis(1500));
    assert_eq!(short.raw(&Request::Hang), Err(Failure::TimeLimit));
    assert_eq!(short.raw(&Request::Ready), Ok(()));
    let missing = Engine::new("/does/not/exist".into(), assets(), 1, Duration::from_secs(1));
    assert!(matches!(missing.warm_up(), Err(Failure::Start(_))));
    assert!(matches!(missing.warm_up(), Err(Failure::Start(_))), "a failed start must not use up a process");
}

#[test]
fn the_last_step_changes_without_the_earlier_ones() {
    let e = engine();
    let points: Vec<[f64; 2]> = (0..200).map(|i| [5.0 + 4.5 * (i % 20) as f64, 5.0 + 5.0 * (i / 20) as f64]).collect();
    let part = |r: f64| vec![
        block([100.0, 60.0, 6.0], Mode::Add), hole(points.clone(), 3.0, None, 6.0),
        FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius: r },
    ];
    let first = body(&e, part(1.0)).solid.ms;
    let second = body(&e, part(1.5)).solid.ms;
    eprintln!("200 holes: first {first:.0} ms, new corner radius {second:.0} ms");
    assert!(second < first);
}

fn plate(e: &Engine) -> Arc<Body> {
    body(e, vec![
        block([100.0, 60.0, 6.0], Mode::Add), hole(vec![[20.0, 20.0], [60.0, 40.0]], 10.0, None, 6.0),
        FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius: 5.0 },
    ])
}

#[test]
fn a_step_file_comes_back_with_the_same_volume() {
    let e = engine();
    let steps = canonical(&features(vec![block([100.0, 60.0, 6.0], Mode::Add), hole(vec![[20.0, 20.0]], 10.0, None, 6.0)])).0;
    let place = |x| Transform { at: [x, 0.0, 0.0], ..Transform::turn([0.0, 1.0, 0.0], 0.5) };
    let request = Request::Step {
        products: vec![Product { name: "Plaka ğü".into(), steps: steps.clone(), color: [1.0, 0.5, 0.0] }],
        nodes: vec![Node { name: "Robot".into(), children: vec![
            Child { name: "left".into(), index: 0, transform: place(0.0) },
            Child { name: "right".into(), index: 0, transform: place(500.0) },
        ] }],
    };
    let file = e.step_file(&request).unwrap();
    let text = String::from_utf8_lossy(&file);
    assert!(text.starts_with("ISO-10303-21") && text.contains("COLOUR_RGB") && text.contains("left"));

    // Import it again as a part
    let dir = assets();
    let sha256 = "ab".repeat(32);
    std::fs::write(dir.join(format!("{sha256}.step")), &file).unwrap();
    let reader = Engine::new(env!("CARGO_BIN_EXE_frc-geometry").into(), dir, 1, Duration::from_secs(60));
    let b = body(&reader, vec![FeatureKind::Step { sha256, file_name: "robot.step".into(), place: None }]);
    let one = e.body(&steps).unwrap().solid.volume;
    assert_eq!(b.solid.bodies, 2);
    near(b.solid.volume, 2.0 * one, 1e-6 * one);
    let missing = canonical(&features(vec![FeatureKind::Step { sha256: "cd".repeat(32), file_name: "x.step".into(), place: None }])).0;
    assert!(reader.body(&missing).unwrap_err().to_string().contains("import it again"));
}

#[test]
fn two_parts_with_the_same_shape_stay_two_products() {
    let e = engine();
    let steps = canonical(&features(vec![block([30.0, 20.0, 6.0], Mode::Add)])).0;
    let product = |name: &str| Product { name: name.into(), steps: steps.clone(), color: [0.5; 3] };
    let child = |index| Child { name: format!("item {index}"), index, transform: Transform::default() };
    let file = e.robot_file(&[product("Left"), product("Right")], &[Node { name: "Robot".into(), children: vec![child(0), child(1)] }]).unwrap();
    let text = String::from_utf8_lossy(&file);
    assert!(["PRODUCT('Left'", "PRODUCT('Right'"].iter().all(|n| text.contains(n)));
}

#[test]
fn a_finished_part_comes_from_the_disk() {
    let dir = assets();
    let at = |program: &str| Engine::new(program.into(), dir.clone(), 1, Duration::from_secs(60));
    let program = env!("CARGO_BIN_EXE_frc-geometry");
    let steps = canonical(&features(vec![block([40.0, 30.0, 5.0], Mode::Add)])).0;
    let first = at(program).body(&steps).unwrap();
    let made = || std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "made")).collect::<Vec<_>>();
    let [file] = &made()[..] else { panic!("one file") };
    let again = at(program).body(&steps).unwrap();
    assert_eq!(first, again);
    assert_eq!(first.solid.ms, again.solid.ms, "it was not built a second time");
    // A damaged file is made again
    let good = std::fs::read(file).unwrap();
    for bad in [&good[..good.len() / 2], b"", &[255; 64]] {
        std::fs::write(file, bad).unwrap();
        assert_eq!(at(program).body(&steps).unwrap().mesh, first.mesh);
        assert_eq!(std::fs::read(file).unwrap().len() / 100, good.len() / 100);
    }
    // Another program does not use it
    assert!(at("/does/not/exist").body(&steps).is_err());
}

#[test]
fn mesh_files_have_the_volume_of_the_solid() {
    let e = engine();
    let b = plate(&e);
    let exact = b.solid.volume;
    let fine = Arc::new(e.fine_body(&canonical(&features(vec![
        block([100.0, 60.0, 6.0], Mode::Add), hole(vec![[20.0, 20.0], [60.0, 40.0]], 10.0, None, 6.0),
        FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius: 5.0 },
    ])).0).unwrap());
    let item = |body: &Arc<Body>, x: f64| Item { name: "Plate <1>".into(), body: body.clone(), transform: Transform::translation([x, 0.0, 0.0]), color: "#ff8800".into() };

    let stl = files::stl(&[item(&fine, 0.0), item(&fine, 200.0)]);
    let count = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    assert_eq!(stl.len(), 84 + 50 * count);
    let mut six = 0.0;
    for t in stl[84..].chunks(50) {
        let v = |i: usize| f32::from_le_bytes(t[i * 4..i * 4 + 4].try_into().unwrap()) as f64;
        let p = |k: usize| [v(k), v(k + 1), v(k + 2)];
        six += math::dot(p(3), math::cross(p(6), p(9)));
    }
    near(six / 6.0, 2.0 * exact, 2.0 * exact * 2e-4);

    let obj = files::obj(&[item(&b, 0.0), item(&b, 200.0)]);
    assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 2 * b.solid.triangles);

    let zip = files::three_mf(&[item(&b, 0.0), item(&b, 200.0)]).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut model = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("3D/3dmodel.model").unwrap(), &mut model).unwrap();
    assert_eq!((model.matches("<object ").count(), model.matches("<item ").count()), (1, 2), "one shape, two uses");
    // Closed: each side of a triangle is used once in each direction
    let number = |t: &str, k: &str| t.split(&format!("{k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<u32>().unwrap();
    let mut sides = std::collections::HashSet::new();
    for t in model.lines().filter(|l| l.starts_with("<triangle ")) {
        let v = ["v1", "v2", "v3"].map(|k| number(t, k));
        for i in 0..3 {
            assert!(sides.insert((v[i], v[(i + 1) % 3])));
        }
    }
    assert!(sides.iter().all(|(a, b)| sides.contains(&(*b, *a))), "the mesh is not closed");
}

#[test]
fn a_drawing_has_exact_lines() {
    let (_, lines) = files::drawing(&plate(&engine()), None).unwrap();
    let count = |f: fn(&Line) -> bool| lines.iter().filter(|l| f(l)).count();
    assert_eq!(count(|l| matches!(l, Line::Straight(..))), 4);
    assert_eq!(count(|l| matches!(l, Line::Arc { radius, from, to, .. } if (*radius - 5.0).abs() < 1e-9 && (to - from - PI / 2.0).abs() < 1e-6)), 4);
    assert_eq!(count(|l| matches!(l, Line::Circle { radius, .. } if (*radius - 5.0).abs() < 1e-9)), 2);
    let dxf = files::dxf(&lines);
    assert!(dxf.ends_with("EOF\n") && dxf.matches("\nARC\n").count() == 4 && dxf.matches("\nCIRCLE\n").count() == 2);
    assert!(files::svg(&lines).contains("width=\"102.0000mm\""));
}

#[test]
fn edges_know_their_curves() {
    let b = plate(&engine());
    let circles = b.solid.edges.iter().filter(|e| matches!(e.curve, Curve::Circle { .. })).count();
    assert_eq!((b.solid.edges.len(), circles), (4 * 2 + 4 * 2 + 8 + 4, 4 + 8));
    assert_eq!(b.edge_lines().len(), b.solid.edges.len());
}

#[test]
fn the_volume_that_two_solids_share() {
    let e = engine();
    let steps = |k: Vec<FeatureKind>| canonical(&features(k)).0;
    let cube = steps(vec![block([10.0; 3], Mode::Add)]);
    let shared = |a: &[FeatureKind], b: &[FeatureKind], t: Transform| e.overlap(a, b, t).unwrap();
    near(shared(&cube, &cube, Transform::translation([8.0, 0.0, 0.0])), 200.0, 1e-6);
    near(shared(&cube, &cube, Transform::default()), 1000.0, 1e-6);
    // Touching and separate
    assert_eq!(shared(&cube, &cube, Transform::translation([10.0, 0.0, 0.0])), 0.0);
    assert_eq!(shared(&cube, &cube, Transform::translation([30.0, 0.0, 0.0])), 0.0);
    // Turned by 45 degrees about its corner, a square keeps the part √2 - 1 of its area
    near(shared(&cube, &cube, Transform::turn_about([0.0; 3], [0.0, 0.0, 1.0], PI / 4.0)), 1000.0 * (2f64.sqrt() - 1.0), 1e-6);
    // A pin in its hole shares nothing; a thicker pin shares a ring
    let plate = steps(vec![block([40.0, 40.0, 6.0], Mode::Add), hole(vec![[20.0, 20.0]], 8.0, None, 6.0)]);
    let pin = |d: f64| steps(vec![FeatureKind::Cylinder { frame: Frame::default(), diameter: d, length: 20.0, bore: Bore::None, mode: Mode::Add }]);
    let at = Transform::translation([20.0, 20.0, -5.0]);
    assert_eq!(shared(&plate, &pin(8.0), at), 0.0);
    near(shared(&plate, &pin(10.0), at), PI * (25.0 - 16.0) * 6.0, 1e-4);
}

#[test]
fn views_show_what_is_in_front_and_what_is_hidden() {
    let e = engine();
    // A block with a blind hole from above
    let steps = canonical(&features(vec![block([100.0, 60.0, 20.0], Mode::Add), hole(vec![[30.0, 20.0]], 10.0, Some(8.0), 20.0)])).0;
    let up = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let front = ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
    let below = ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]);
    let v = e.views(&steps, &[up, front, below]).unwrap();
    let long = |n: usize, hidden: bool| -> f64 {
        let lines = v[n].lines.iter().filter(|l| l.hidden == hidden);
        lines.flat_map(|l| l.points.windows(2)).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
    };
    let on = |n: usize, hidden: bool, p: [f64; 2]| v[n].lines.iter().filter(|l| l.hidden == hidden).any(|l| l.points.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-6));
    // Outline and circle; the circle is a polygon here
    near(long(0, false), 320.0 + PI * 10.0, 0.2);
    assert!(on(0, false, [100.0, 60.0]) && on(0, false, [35.0, 20.0]));
    // From the front the hole is hidden, from its upper end to 8 mm below
    near(long(1, false), 240.0, 1e-6);
    assert!(on(1, true, [25.0, 12.0]) && on(1, true, [35.0, 20.0]) && !on(1, false, [25.0, 12.0]));
    // From below too
    near(long(2, false), 320.0, 1e-6);
    assert!(on(2, true, [-35.0, 20.0]));
}

#[test]
fn thin_shapes_with_an_inner_corner_are_valid_in_both_directions() {
    let e = engine();
    for (a, b, w) in [(45.0, 45.0, 5.0), (600.0, 101.6, 25.4), (101.6, 101.6, 10.0), (101.6, 101.6, 25.4), (300.0, 20.0, 1.0)] {
        let mut points = vec![[0.0, 0.0], [a, 0.0], [a, w], [w, w], [w, b], [0.0, b]];
        for _ in 0..2 {
            let sketch = Sketch::polygon(&points);
            let made = body(&e, vec![FeatureKind::Extrude { frame: Frame::default(), sketch, depth: 3.0, symmetric: false, mode: Mode::Add }]);
            near(made.solid.volume, (a * w + (b - w) * w) * 3.0, 1e-3);
            points.reverse();
        }
    }
}
