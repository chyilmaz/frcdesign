use super::field::of_season;
use super::motors::tests::{MOTOR, spec};
use super::*;

/// Free speed 4.44 m/s: 600 rad/s, 6.75 : 1, wheels of 100 mm
fn robot(height: f64, friction: f64) -> Robot {
    Robot {
        mass_kg: 50.0, center: [0.0, 0.0, height], inertia: [4.0, 4.0, 5.0], frame: [0.7, 0.7], height: 0.5, clearance: 0.06, bumper: 0.08, bumper_z: [0.0635, 0.146],
        wheel_base: 0.55, track_width: 0.55, wheel_radius: 0.05, friction, drive: Group { motor: MOTOR, count: 4.0, ratio: 6.75, efficiency: 0.9, limit_a: 60.0 },
        steer: Some(12.0), mechanisms: vec![], intake: None, shooter: None, hook: None, capacity: 0,
    }
}

fn setup(robot: Robot) -> Setup {
    Setup { robot, alliance: Alliance::Blue, start: 0, timed: false, opponent: Opponent::None, preload: 0, auto: vec![], drive_path: false }
}

/// A flat field without anything on it
fn empty(size: [f64; 2]) -> Field {
    let mut f = of_season(None);
    (f.size, f.pieces, f.solids) = (size, vec![], vec![]);
    f.starts.iter_mut().for_each(|s| (s.at, s.yaw) = ([size[0] / 4.0, size[1] / 2.0], 0.0));
    f
}

fn on(field: Field, robot: Robot) -> Sim {
    Sim::new(field, setup(robot)).unwrap()
}

fn go(s: &mut Sim, input: Input, seconds: f64) {
    for _ in 0..(seconds * 60.0).round() as usize {
        s.step(&input, 1.0 / 60.0);
    }
}

fn ahead(v: f64) -> Input {
    Input { forward: v, ..Default::default() }
}

fn speed(s: &Sim) -> f64 {
    let v = s.world.bodies[s.bots[0].body].linvel();
    v.x.hypot(v.y)
}

/// Robot with everything for a match of 2026
fn complete() -> Robot {
    Robot {
        mechanisms: vec![
            spec(Role::Intake, 3.0),
            spec(Role::Feeder, 3.0),
            MechanismSpec { speed: 420.0, ..spec(Role::Shooter, 1.0) },
            MechanismSpec { inertia: 0.02, arm: 0.1, from: 50f64.to_radians(), to: 78f64.to_radians(), ..spec(Role::Hood, 80.0) },
            MechanismSpec { inertia: 3.0, weight_kg: 3.0, to: 0.6, ..spec(Role::Climber, 20.0 / 0.015) },
        ],
        intake: Some(Intake { side: Side::Front, width: 0.6, reach: 0.15, rate: 20.0 }),
        shooter: Some(Shooter { exit: [0.0, 0.0, 0.5], yaw: 0.0, angle: 1.2, wheel_radius: 0.05, transfer: 0.5, rate: 8.0 }),
        hook: Some(Hook { at: [0.475, 0.45], width: 0.5 }),
        capacity: 30,
        ..robot(0.15, 1.1)
    }
}

#[test]
fn a_robot_stands_still_and_its_wheels_carry_the_weight() {
    let mut s = on(empty([40.0, 20.0]), Robot { center: [0.05, 0.0, 0.2], ..robot(0.2, 1.1) });
    let from = s.pose(0).0;
    go(&mut s, Input::default(), 2.0);
    assert!((s.pose(0).0 - from).length() < 2e-3 && speed(&s) < 1e-3);
    let loads = s.bots[0].wheels.map(|w| w.load);
    assert!((loads.iter().sum::<f64>() - 50.0 * G).abs() < 1.0, "{loads:?}");
    // The centre of mass is in front of the middle
    let front = (loads[0] + loads[1]) / (50.0 * G);
    assert!((front - (0.5 + 0.05 / 0.55)).abs() < 0.01, "{front}");
}

#[test]
fn top_speed_and_way_agree_with_the_calculation() {
    let mut s = on(empty([80.0, 20.0]), Robot { drive: Group { count: 1.0, limit_a: 1e6, efficiency: 1.0, ..robot(0.1, 5.0).drive }, ..robot(0.1, 5.0) });
    let from = s.pose(0).0.x;
    let top = 600.0 / 6.75 * 0.05;
    // Without a limit: m dv/dt = F (1 - v / top), with the battery and the turning mass in the numbers. F at 12 V with
    // 0.02 Ω of the battery and 12/360 Ω of one motor, which is weak enough for a battery without brownout.
    let r = 12.0 / 360.0;
    let force = 6.75 / 0.05 * 7.0 * (r / (r + 0.02));
    let mass = 50.0 * 1.05;
    // The current is smaller than at the start later, but u = 1, so the line stays straight
    let time = mass * top / force;
    let way = |t: f64| top * (t - time * (1.0 - (-t / time).exp()));
    for t in [0.5, 1.0, 2.0] {
        let rest = t - s.t;
        go(&mut s, ahead(1.0), rest);
        let x = s.pose(0).0.x - from;
        assert!((x - way(t)).abs() < 0.03 * way(t) + 0.02, "after {t} s: {x} m, calculated {} m", way(t));
    }
    go(&mut s, ahead(1.0), 2.0);
    assert!(speed(&s) > 0.985 * top && speed(&s) <= top * 1.001, "{} of {top}", speed(&s));
    go(&mut s, Input::default(), 1.5);
    assert!(speed(&s) < 0.01, "it stops: {}", speed(&s));
}

#[test]
fn acceleration_and_wheel_speed_follow_the_grip() {
    for friction in [0.4, 0.8] {
        let mut s = on(empty([40.0, 20.0]), robot(0.1, friction));
        // Without the first moment, in which the load on the wheels moves to the back
        go(&mut s, ahead(1.0), 0.1);
        let before = speed(&s);
        go(&mut s, ahead(1.0), 0.2);
        assert!(s.peak_g <= friction * 1.05 && s.peak_g > friction * 0.87, "{friction}: {}", s.peak_g);
        let calculated = friction * G * 0.2;
        assert!((speed(&s) - before - calculated).abs() < 0.1 * calculated, "v = µ g t: {} of {calculated}", speed(&s) - before);
        assert!(!s.warnings().contains(&"slipping"), "the controller stays below the slip");
        // Full voltage at once makes the wheels slip, also without more acceleration
        let mut s = on(empty([40.0, 20.0]), robot(0.1, friction));
        s.program = Some(Program { wheels: [[1.0, 0.0]; 4], ..Default::default() });
        go(&mut s, Input::default(), 0.2);
        assert!(s.bots[0].wheels[0].speed > speed(&s) + 0.5 && s.warnings().contains(&"slipping"), "a wheel that slips is faster than the floor");
        assert!(s.peak_g <= friction * 1.05, "{}", s.peak_g);
    }
}

#[test]
fn a_high_centre_of_mass_tips_and_a_low_one_does_not() {
    assert!((tip_limit(&robot(0.55, 1.0))[0] - 0.5).abs() < 1e-9);
    // The limit is 0.275 / height in g, and the grip is 1.1 g
    let run = |height| {
        let mut s = on(empty([60.0, 20.0]), Robot { height: 0.9, bumper: 0.0, ..robot(height, 1.1) });
        go(&mut s, ahead(1.0), 1.5);
        go(&mut s, ahead(-1.0), 1.5);
        s.warnings().contains(&"tipped")
    };
    assert!(!run(0.12) && !run(0.23));
    assert!(run(0.65));
}

#[test]
fn swerve_moves_sideways_and_turns_in_place_and_tank_does_not() {
    let mut s = on(empty([40.0, 20.0]), robot(0.15, 1.1));
    let from = s.pose(0).0;
    go(&mut s, Input { left: 0.5, ..Default::default() }, 1.0);
    let d = s.pose(0).0 - from;
    assert!(d.y > 1.0 && d.x.abs() < 0.15, "{d:?}");
    let mut s = on(empty([40.0, 20.0]), robot(0.15, 1.1));
    go(&mut s, Input { turn: 0.3, ..Default::default() }, 0.6);
    let d = s.pose(0).0 - from;
    assert!(d.x.hypot(d.y) < 0.05 && s.pose(0).2 > 0.3, "{d:?} {}", s.pose(0).2);
    let mut s = on(empty([40.0, 20.0]), Robot { steer: None, ..robot(0.15, 1.0) });
    go(&mut s, Input { left: 1.0, ..Default::default() }, 1.0);
    assert!((s.pose(0).0 - from).length() < 0.01);
    go(&mut s, Input { turn: 0.5, ..Default::default() }, 0.5);
    assert!(s.pose(0).2 > 0.3, "{}", s.pose(0).2);
}

#[test]
fn field_relative_means_away_from_the_own_wall() {
    for alliance in [Alliance::Blue, Alliance::Red] {
        let mut s = Sim::new(of_season(None), Setup { alliance, ..setup(robot(0.15, 1.1)) }).unwrap();
        let from = s.pose(0).0.x;
        go(&mut s, Input { turn: 0.4, ..Default::default() }, 0.8);
        go(&mut s, Input { forward: 0.5, field_relative: true, ..Default::default() }, 0.8);
        let x = s.pose(0).0.x - from;
        assert!(if alliance == Alliance::Blue { x > 0.5 } else { x < -0.5 }, "{alliance:?} {x}");
    }
}

#[test]
fn the_robot_goes_over_a_bump_and_not_through_the_hub() {
    let field = of_season(Some(2026));
    let hub = field.goals[0].at;
    let run = |start: usize, height: f64| {
        let mut s = Sim::new(field.clone(), Setup { start, ..setup(Robot { height, clearance: 0.08, ..robot(0.15, 1.1) }) }).unwrap();
        let mut high: f64 = 0.0;
        for _ in 0..180 {
            // Slower on the bump, like a person; it stays on its line
            let y = s.field.start(Alliance::Blue, start).at[1] - s.pose(0).0.y;
            s.step(&Input { forward: 0.45, left: limit(y), field_relative: true, ..Default::default() }, 1.0 / 60.0);
            high = high.max(s.pose(0).0.z);
        }
        (s.pose(0).0.x, high, s.warnings().contains(&"tipped"))
    };
    let (x, high, tipped) = run(0, 0.5);
    assert!(x > hub[0] + 1.0 && !tipped, "over the bump: {x} {high}");
    // The bump is 0.165 m high; the middle of the robot is on it at one moment
    assert!(high > 0.07 && high < 0.25, "{high}");
    let (x, high, _) = run(1, 0.5);
    assert!(x < hub[0] - 0.55 && high < 0.03, "the hub stops it: {x} {high}");
}

#[test]
fn a_low_robot_goes_below_the_trench_and_a_high_one_does_not() {
    let mut field = of_season(Some(2026));
    // Opening: 0 to 1.28 m from the guardrail, 0.565 m high
    field.starts.iter_mut().for_each(|s| s.at = [3.3, 0.64]);
    field.pieces.clear();
    let run = |height| {
        let mut s = Sim::new(field.clone(), setup(Robot { height, ..robot(0.15, 1.1) })).unwrap();
        go(&mut s, ahead(0.5), 1.5);
        s.pose(0).0.x
    };
    assert!(run(0.55) > 5.5 && run(0.58) < 4.7, "{} {}", run(0.55), run(0.58));
}

#[test]
fn walls_stop_the_robot_and_it_pushes_pieces_and_another_robot() {
    let mut s = on(empty([8.0, 8.0]), robot(0.15, 1.1));
    go(&mut s, ahead(-0.6), 2.0);
    let x = s.pose(0).0.x;
    assert!(x > 0.42 && x < 0.5, "{x}");
    // A robot in the way: with equal mass and grip the motors push as hard as the brakes hold, so only the run-up moves it
    let way = |opponent| {
        let mut s = Sim::new(empty([24.0, 8.0]), Setup { opponent, ..setup(robot(0.12, 1.1)) }).unwrap();
        let from = s.pose(0).0.x;
        go(&mut s, ahead(0.8), 2.5);
        s.pose(0).0.x - from
    };
    let (free, blocked) = (way(Opponent::None), way(Opponent::Still));
    assert!(blocked > 1.0 && blocked < 0.75 * free, "{blocked} of {free}");
    let mut s = Sim::new(empty([16.0, 8.0]), Setup { opponent: Opponent::Push, ..setup(robot(0.12, 1.1)) }).unwrap();
    let from = s.pose(1).0.x;
    go(&mut s, Input::default(), 1.5);
    assert!(s.pose(1).0.x < from - 1.0, "it comes to the robot");
}

#[test]
fn pieces_go_through_the_robot_into_the_hub_and_come_out() {
    let mut s = Sim::new(of_season(Some(2026)), Setup { preload: 8, start: 1, ..setup(complete()) }).unwrap();
    assert_eq!(s.held.len(), 8);
    let [near, far] = s.range().unwrap();
    assert!(near < 2.0 && far > 3.5, "{near} {far}");
    // Away from the hub, until the distance is good
    go(&mut s, Input { forward: -0.4, ..Default::default() }, 0.8);
    go(&mut s, Input { aim: true, shoot: true, ..Default::default() }, 5.0);
    assert_eq!(s.counts.shots, 8, "{:?} {:?}", s.aim, s.state());
    assert!(s.counts.scored >= 7, "{:?}", s.counts);
    assert_eq!(s.score[0], s.counts.scored as i64);
    go(&mut s, Input::default(), 2.0);
    let out = s.pieces.iter().filter(|p| p.2 == Place::Field && s.world.bodies[p.0].translation().z > 0.0).count();
    assert_eq!(out, 408 + 8, "all pieces are on the field again");
    assert!(s.places().iter().all(|p| p.iter().all(|v| v.is_finite())));
}

#[test]
fn a_shooter_low_on_the_robot_hits_while_it_stops() {
    let mut r = complete();
    r.shooter.as_mut().unwrap().exit = [0.0, 0.0, 0.17];
    let mut s = Sim::new(of_season(Some(2026)), Setup { preload: 8, ..setup(r) }).unwrap();
    go(&mut s, Input { aim: true, shoot: true, forward: -0.6, field_relative: true, ..Default::default() }, 0.7);
    go(&mut s, Input { aim: true, shoot: true, ..Default::default() }, 4.0);
    assert!(s.counts.shots == 8 && s.counts.scored >= 7, "{:?} {:?}", s.counts, s.aim);
}

#[test]
fn the_intake_takes_pieces_until_the_robot_is_full() {
    let mut field = of_season(None);
    let from = field.start(Alliance::Blue, 0).at;
    field.pieces = (0..12).map(|i| [from[0] + 1.0 + i as f64 * 0.17, from[1]]).collect();
    let mut s = on(field.clone(), Robot { capacity: 5, ..complete() });
    go(&mut s, ahead(0.3), 1.5);
    assert_eq!(s.held.len(), 0, "the roller does not turn");
    let mut s = on(field, Robot { capacity: 5, ..complete() });
    go(&mut s, Input { intake: 1, ..ahead(0.3) }, 2.5);
    assert_eq!((s.held.len(), s.counts.taken), (5, 5));
    go(&mut s, Input { intake: -1, ..Default::default() }, 1.0);
    assert_eq!(s.held.len(), 0, "it gives them back");
}

#[test]
fn an_unaimed_shot_flies_like_the_calculation() {
    let mut field = empty([30.0, 10.0]);
    field.starts.iter_mut().for_each(|s| s.at = [2.0, 5.0]);
    let mut s = Sim::new(field, Setup { preload: 1, ..setup(complete()) }).unwrap();
    let mut from = None;
    for _ in 0..600 {
        s.step(&Input { shoot: true, ..Default::default() }, 1.0 / 60.0);
        if let Some(e) = s.events().iter().find(|e| e.name == "shot") {
            from = Some((e.t, e.value));
            break;
        }
    }
    let (at, v) = from.unwrap();
    // 420 rad/s, 50 mm, half of the speed of the rim
    assert!((v - 420.0 * 0.05 * 0.5).abs() < 0.08 * 10.5, "{v}");
    let angle = 50f64.to_radians();
    let f = shot::fall(s.drag, v, angle, 0.075 - 0.5).unwrap();
    while s.t < at + f.time - 0.01 {
        s.step(&Input::default(), DT);
    }
    let p = s.world.bodies[s.pieces[0].0].translation();
    assert!((p.x - 2.0 - f.distance).abs() < 0.15 && p.z < 0.4, "{p:?}, calculated {f:?}");
}

#[test]
fn the_climber_lifts_the_robot_on_the_tower() {
    let field = of_season(Some(2026));
    let c = field.climbs[0].clone();
    let mut field = field;
    // In front of the uprights, with its front to the wall
    field.starts.iter_mut().for_each(|s| (s.at, s.yaw) = ([c.at[0] + 0.475, c.at[1]], PI));
    field.pieces.clear();
    let mut s = on(field, complete());
    let climber = |v: f64| Input { orders: [("Climber".to_string(), Order { goto: Some(v), ..Default::default() })].into(), ..Default::default() };
    go(&mut s, climber(0.4), 1.5);
    assert!(s.level().is_none());
    go(&mut s, climber(0.0), 3.0);
    assert!(s.hanging.is_some(), "{} {:?}", s.hook_before, s.pose(0).0);
    assert_eq!(s.level(), Some(0), "off the floor, below the rung: {:?} {}", s.pose(0).0, s.state());
    // Without the tower, and with the hook above the centre of mass, the climber only holds the weight of the robot and of
    // itself: m g on a drum of 15 mm radius with a ratio of 20
    let mut field = s.field.clone();
    field.solids.clear();
    field.starts.iter_mut().for_each(|s| s.at = [c.at[0], c.at[1]]);
    let mut s = on(field, Robot { hook: Some(Hook { at: [0.0, 0.45], width: 0.5 }), ..complete() });
    go(&mut s, climber(0.4), 1.5);
    go(&mut s, climber(0.0), 3.0);
    let hold = 53.0 * G * 0.015 / 20.0 / 0.9 / (7.0 / 360.0);
    let amps = s.mechanisms.last().unwrap().push.stator;
    assert!((amps - hold).abs() < 0.02 * hold, "{amps} A, calculated {hold} A");
}

#[test]
fn the_clock_the_active_hub_and_the_points_follow_the_rules() {
    let mut s = Sim::new(of_season(Some(2026)), Setup { timed: true, ..setup(robot(0.15, 1.1)) }).unwrap();
    assert!(s.autonomous() && s.enabled() && s.clock() == 20.0);
    let from = s.pose(0).0;
    go(&mut s, ahead(1.0), 1.0);
    assert!((s.pose(0).0 - from).length() < 0.05, "nobody drives in autonomous");
    // Blue has more pieces in autonomous, so its hub is off in the shifts 1 and 3
    s.score = [5, 0];
    let mut at = |t: f64| {
        s.t = t;
        s.after_auto();
        (s.active(Alliance::Blue), s.active(Alliance::Red), s.enabled(), s.clock())
    };
    assert_eq!(at(21.0), (true, true, false, 2.0));
    assert_eq!(at(25.0), (true, true, true, 138.0));
    assert_eq!(at(34.0).0, true, "3 s after the change a piece still counts");
    assert_eq!(at(40.0), (false, true, true, 123.0));
    assert_eq!(at(70.0), (true, false, true, 93.0));
    assert_eq!(at(140.0), (true, true, true, 23.0));
    assert_eq!(at(170.0), (false, false, false, 0.0));
    assert!(s.over());
}

#[test]
fn the_autonomous_drive_goes_to_its_points_and_scores() {
    let from = of_season(Some(2026)).start(Alliance::Blue, 0).at;
    let auto = vec![
        Point { x: from[0] - 1.0, y: from[1], yaw: Some(0.0), act: Act::None },
        Point { x: 2.2, y: 5.4, yaw: Some(-30.0), act: Act::Shoot },
        Point { x: 2.2, y: 6.4, yaw: Some(0.0), act: Act::Stop },
    ];
    let mut s = Sim::new(of_season(Some(2026)), Setup { timed: true, preload: 8, auto: auto.clone(), ..setup(complete()) }).unwrap();
    go(&mut s, Input::default(), 14.0);
    let p = s.pose(0).0;
    assert_eq!(s.way, 3, "{p:?} {:?}", s.aim);
    assert!((p.x - 2.2).hypot(p.y - 6.4) < 0.08, "{p:?}");
    assert!(s.score[0] >= 7, "{:?} {:?}", s.score, s.counts);
    // A tank drive goes there too, without the last direction
    let mut s = Sim::new(of_season(None), Setup { auto: vec![Point { x: 4.0, y: 5.5, ..Default::default() }], drive_path: true, ..setup(Robot { steer: None, ..robot(0.15, 1.1) }) }).unwrap();
    go(&mut s, Input::default(), 6.0);
    let p = s.pose(0).0;
    assert!((p.x - 4.0).hypot(p.y - 5.5) < 0.15, "{p:?}");
}

#[test]
fn a_robot_program_moves_the_motors() {
    let mut s = on(empty([40.0, 20.0]), complete());
    let from = s.pose(0).0.x;
    s.program = Some(Program { wheels: [[0.5, 0.0]; 4], mechanisms: [("Shooter".to_string(), 0.5)].into() });
    go(&mut s, ahead(-1.0), 2.0);
    // Half of the voltage gives half of the free speed; the input of the person has no meaning
    let top = 600.0 / 6.75 * 0.05;
    assert!((speed(&s) - top / 2.0).abs() < 0.06 * top && s.pose(0).0.x > from, "{}", speed(&s));
    assert!((s.mechanisms[2].speed - 300.0).abs() < 15.0, "{}", s.mechanisms[2].speed);
    // It started with slip, so the encoder is some way ahead; from now on it reads the way of the robot
    let (way, x) = (s.wheels()[0].way, s.pose(0).0.x);
    go(&mut s, Input::default(), 1.0);
    assert!((s.wheels()[0].way - way - (s.pose(0).0.x - x)).abs() < 0.01, "{:?}", s.wheels()[0]);
    s.program = Some(Program { wheels: [[0.0, 0.5]; 4], ..Default::default() });
    let before = s.wheels()[0].angle;
    go(&mut s, Input::default(), 0.1);
    assert!((s.wheels()[0].angle - before - 0.6).abs() < 0.05);
}

#[test]
fn too_much_current_gives_a_brownout() {
    let mut s = on(empty([40.0, 20.0]), Robot { drive: Group { limit_a: 500.0, ..robot(0.1, 3.0).drive }, ..robot(0.1, 3.0) });
    go(&mut s, ahead(1.0), 0.3);
    assert!(s.lowest < 6.75 && s.events().iter().any(|e| e.name == "brownout"), "{}", s.lowest);
    let mut s = on(empty([40.0, 20.0]), robot(0.1, 1.1));
    go(&mut s, ahead(1.0), 1.0);
    assert!(s.lowest >= 12.0 - 0.02 * 240.0 - 1e-6, "four motors with 60 A: {}", s.lowest);
}

#[test]
fn two_equal_runs_are_equal() {
    let run = || {
        let mut s = Sim::new(of_season(Some(2026)), Setup { preload: 8, opponent: Opponent::Push, ..setup(complete()) }).unwrap();
        go(&mut s, Input { forward: 0.5, left: 0.2, turn: 0.1, intake: 1, ..Default::default() }, 3.0);
        s.state()
    };
    assert_eq!(run(), run());
}

#[test]
fn a_robot_without_mass_is_refused() {
    assert!(Sim::new(of_season(None), setup(Robot { mass_kg: 0.0, ..robot(0.2, 1.0) })).is_err());
}

/// The worst usual case: all pieces of 2026, two robots, and driving through the pile in the middle. Real time needs
/// 1000 ms for each second; the window needs time too.
#[test]
fn a_full_field_is_faster_than_real_time() {
    let mut s = Sim::new(of_season(Some(2026)), Setup { opponent: Opponent::Push, ..setup(complete()) }).unwrap();
    // The bodies start in the pile, so everything moves
    let started = std::time::Instant::now();
    let mut worst: f64 = 0.0;
    let pictures = if cfg!(debug_assertions) { 30 } else { 600 };
    for i in 0..pictures {
        let one = std::time::Instant::now();
        let a = i as f64 / 60.0;
        s.step(&Input { forward: 0.8, left: (a * 1.3).sin() * 0.6, turn: 0.2, intake: 1, field_relative: true, ..Default::default() }, 1.0 / 60.0);
        worst = worst.max(one.elapsed().as_secs_f64());
    }
    let moving = s.world.active_bodies().count();
    let each = started.elapsed().as_secs_f64() / (pictures as f64 / 60.0) * 1000.0;
    println!("{each:.0} ms for each second, slowest picture {:.1} ms, {moving} bodies move", worst * 1000.0);
    // Builds for tests are not optimised everywhere
    assert!(each < if cfg!(debug_assertions) { 20_000.0 } else { 500.0 }, "{each} ms");
}

/// Also the way of the shot is looked for all the time
#[test]
fn aiming_costs_little() {
    if cfg!(debug_assertions) {
        return;
    }
    let mut s = Sim::new(of_season(Some(2026)), Setup { preload: 8, ..setup(complete()) }).unwrap();
    let started = std::time::Instant::now();
    go(&mut s, Input { forward: -0.2, intake: 1, aim: true, shoot: true, field_relative: true, ..Default::default() }, 5.0);
    let each = started.elapsed().as_secs_f64() / 5.0 * 1000.0;
    println!("{each:.0} ms for each second");
    assert!(each < 400.0, "{each} ms");
}

#[test]
fn a_piece_falls_through_the_funnel_and_one_beside_it_does_not_count() {
    let mut s = Sim::new(of_season(Some(2026)), setup(robot(0.15, 1.1))).unwrap();
    let g = s.field.goals[0].clone();
    // On the wall of the funnel, 0.42 m from the middle: it rolls into the neck
    s.free(0, Vector::new(g.at[0] - 0.3, g.at[1] + 0.3, 2.0), Vector::new(0.0, 0.0, 0.0), 0.0);
    // Onto the cover, outside of the funnel
    s.free(1, Vector::new(g.at[0] - 0.55, g.at[1] - 0.5, 1.9), Vector::new(0.0, 0.0, 0.0), 0.0);
    // Against the net behind the hub, which stops it
    s.free(2, Vector::new(g.at[0] + 0.7, g.at[1], 2.4), Vector::new(5.0, 0.0, 0.0), 0.0);
    let mut furthest: f64 = 0.0;
    for _ in 0..60 {
        s.step(&Input::default(), 1.0 / 60.0);
        furthest = furthest.max(s.world.bodies[s.pieces[2].0].translation().x);
    }
    assert!(furthest < g.at[0] + 0.86, "the net is 0.857 m behind the middle of the hub: {}", furthest - g.at[0]);
    go(&mut s, Input::default(), 1.0);
    assert_eq!((s.counts.scored, s.score[0]), (1, 1), "{:?}", s.counts);
    assert!(s.world.bodies[s.pieces[1].0].translation().x < g.at[0] - 0.6, "the cover brings it to the own side");
    go(&mut s, Input::default(), 1.0);
    // The first one came out at the side of the middle of the field
    let p = s.world.bodies[s.pieces[0].0].translation();
    assert!(s.pieces[0].2 == Place::Field && p.x > g.at[0] + 0.6 && p.z < 0.9, "{p:?}");
}

#[test]
fn pieces_pile_up_in_the_corner_of_the_field() {
    let mut s = Sim::new(of_season(Some(2026)), setup(robot(0.15, 1.1))).unwrap();
    for i in 0..36 {
        let k = i as f64;
        s.free(i, Vector::new(0.12 + (k % 3.0) * 0.16, 7.95 - (k / 3.0).floor() % 3.0 * 0.16, 0.08 + (k / 9.0).floor() * 0.155), Vector::new(-0.3, 0.0, 0.0), 0.0);
    }
    go(&mut s, Input::default(), 0.3);
    let r = s.field.piece.as_ref().unwrap().radius;
    let near: Vec<Vector> = (0..36).map(|i| s.world.bodies[s.pieces[i].0].translation()).collect();
    assert!(near.iter().filter(|p| p.z > 2.5 * r).count() > 5, "some are on others");
    go(&mut s, Input::default(), 4.0);
    let near: Vec<Vector> = (0..36).map(|i| s.world.bodies[s.pieces[i].0].translation()).collect();
    // They do not go into each other or into the walls
    for (i, a) in near.iter().enumerate() {
        assert!(a.z > 0.9 * r && a.x > 0.9 * r && a.y < s.field.size[1] - 0.9 * r, "{a:?}");
        assert!(near[i + 1..].iter().all(|b| (a - b).length() > 1.85 * r));
    }
}
