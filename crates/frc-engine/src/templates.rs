//! Starting points for common parts of a robot. A template gives commands, so its result can be changed and undone like
//! everything else. The dimensions are the ones that the person gives; the stock and the components come from the library.

use crate::Library;
use crate::library::Shape;
use frc_model::*;
use serde::{Deserialize, Serialize};

const IN: f64 = 25.4;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "template", rename_all = "snake_case")]
pub enum Template {
    /// Rectangular frame of 2x1 tube with four swerve modules and a plate below
    SwerveChassis {
        length_mm: f64,
        width_mm: f64,
        /// Library key of the module
        module: String,
        #[serde(default)]
        motor: Option<String>,
    },
    /// Two fixed rails and a carriage that moves on a slider joint. A travel longer than the rails gets a second stage.
    Elevator { height_mm: f64, width_mm: f64, travel_mm: f64, #[serde(default)] base_z_mm: f64, #[serde(default)] x_mm: f64 },
    /// A tube on a turning joint
    Arm { length_mm: f64, pivot_z_mm: f64, #[serde(default)] x_mm: f64, min_deg: f64, max_deg: f64 },
    /// Two plates with a hole pattern, joined by standoffs
    Gearbox { width_mm: f64, height_mm: f64, spacing_mm: f64, thickness_mm: f64 },
}

fn tube(name: &str, width: f64, height: f64, wall: f64, length: f64) -> Part {
    let kind = FeatureKind::Tube { frame: Frame::default(), width, height, wall, length };
    Part::new(name, "aluminium_6061", vec![Feature::new("Tube", kind)])
}

/// The Z axis of a part to X, or to Y
fn lay(along_x: bool, at: [f64; 3]) -> Transform {
    let frame = if along_x {
        Frame { origin: at, z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] }
    } else {
        Frame { origin: at, z: [0.0, 1.0, 0.0], x: [1.0, 0.0, 0.0] }
    };
    Transform::from_frame(&frame)
}

struct Maker {
    commands: Vec<Command>,
    assembly: Assembly,
}

impl Maker {
    fn new(name: &str) -> Self {
        Maker { commands: vec![], assembly: Assembly::new(name) }
    }

    fn part(&mut self, part: Part) -> Id {
        let id = part.id;
        self.commands.push(Command::PutPart { part, place: None });
        id
    }

    fn put(&mut self, name: &str, source: Source, transform: Transform) -> Id {
        let i = Instance::new(name, source, transform);
        let id = i.id;
        self.assembly.instances.push(i.into());
        id
    }

    fn fix(&mut self, parent: Id, children: &[Id]) {
        self.assembly.joints.extend(children.iter().map(|c| Joint::fixed(parent, *c)));
    }

    fn done(mut self, root: Id, label: &str, more: Vec<Command>) -> Command {
        let place = Some(Placement { assembly: root, transform: Transform::default() });
        self.commands.push(Command::PutAssembly { assembly: self.assembly, place });
        self.commands.extend(more);
        Command::Batch { label: label.into(), commands: self.commands }
    }
}

fn need(ok: bool, text: &str) -> std::result::Result<(), String> {
    if ok { Ok(()) } else { Err(text.into()) }
}

/// The command that builds a template in the robot assembly
pub fn build(document: &Document, library: &Library, template: &Template) -> std::result::Result<Command, String> {
    let root = document.root;
    match template {
        Template::SwerveChassis { length_mm: l, width_mm: w, module, motor } => {
            need((400.0..=1200.0).contains(l) && (400.0..=1200.0).contains(w), "length and width must be from 400 to 1200 mm")?;
            let c = library.get(module).filter(|c| c.category == "swerve_module").ok_or("this swerve module is not in the library")?;
            let Some(Shape::Swerve { footprint: [fx, fy], wheel_diameter, ref slot, .. }) = c.shape else { return Err("the module has no documented size".into()) };
            need(*l > 2.2 * fx && *w > 2.2 * fy, "the frame is too small for these modules")?;
            let mut m = Maker::new("Chassis");
            // Frame tubes stand on their narrow side, 60 mm above the floor
            let z = 60.0 + IN;
            let long = m.part(tube("Side rail 2x1", IN, 2.0 * IN, IN / 16.0, *l));
            let cross = m.part(tube("Cross rail 2x1", IN, 2.0 * IN, IN / 16.0, w - 2.0 * IN));
            let y = w / 2.0 - IN / 2.0;
            let base = m.put("Left rail", Source::Part { id: long }, lay(true, [-l / 2.0, y, z]));
            let mut fixed = vec![m.put("Right rail", Source::Part { id: long }, lay(true, [-l / 2.0, -y, z]))];
            for (name, x) in [("Front rail", l / 2.0 - IN / 2.0), ("Back rail", IN / 2.0 - l / 2.0)] {
                fixed.push(m.put(name, Source::Part { id: cross }, lay(false, [x, IN - w / 2.0, z])));
            }
            let mut plate = Part { material: "aluminium_5052".into(), ..Part::plate("Belly pan", l - 2.0, w - 2.0, 2.0) };
            // Open corners, 2 mm larger than the modules, because the wheels go through
            let side = fx.max(fy);
            let (cx, cy) = (IN + side + 1.0, IN + side + 1.0);
            for (name, x, y) in [("Corner 1", 0.0, 0.0), ("Corner 2", l - 2.0 - cx, 0.0), ("Corner 3", 0.0, w - 2.0 - cy), ("Corner 4", l - 2.0 - cx, w - 2.0 - cy)] {
                let frame = Frame { origin: [x, y, 0.0], ..Frame::default() };
                plate.features.push(Feature::new(name, FeatureKind::Box { frame, size: [cx, cy, 2.0], mode: Mode::Cut }));
            }
            let plate = m.part(plate);
            fixed.push(m.put("Belly pan", Source::Part { id: plate }, Transform::translation([1.0 - l / 2.0, 1.0 - w / 2.0, 58.0])));
            // The corner of the module is inside of the corner of the frame. The library shows the one of the front left corner.
            let edge = slot.as_ref().map_or(side / 2.0, |s| s.to_edge + 0.5);
            let (mx, my) = (l / 2.0 - IN - edge, w / 2.0 - IN - edge);
            for (name, x, y, turn) in [("Front left module", mx, my, 0.0), ("Front right module", mx, -my, 270.0), ("Back left module", -mx, my, 90.0), ("Back right module", -mx, -my, 180.0)] {
                let at = Transform::translation([x, y, 0.0]).then_local(&Transform::turn([0.0, 0.0, 1.0], f64::to_radians(turn)));
                fixed.push(m.put(name, Source::Component { key: module.clone(), length: None }, at));
            }
            m.fix(base, &fixed);
            let ratio = c.specs.get("driveRatios").and_then(|r| r.get(0)).and_then(|r| r.get("ratio")).and_then(|r| r.as_f64());
            let motor = motor.clone().or_else(|| library.get("rev-neo-v1-1").map(|c| c.id.clone()));
            let more = match (ratio, motor) {
                (Some(ratio), Some(motor)) => vec![Command::PutMechanism {
                    mechanism: Mechanism {
                        id: Id::new(), name: "Drivetrain".into(), motor, motors: 4, ratio, efficiency: 0.9, current_limit_a: 60.0, joint: None,
                        kind: MechanismKind::Drivetrain {
                            wheel_diameter_mm: wheel_diameter, robot_mass_kg: 60.0, friction: 1.0, wheel_base_mm: 2.0 * mx, track_width_mm: 2.0 * my,
                            cg_height_mm: 200.0,
                        },
                        extra: Default::default(),
                    },
                }],
                _ => vec![],
            };
            Ok(m.done(root, "Add swerve chassis", more))
        }
        Template::Elevator { height_mm: h, width_mm: w, travel_mm: travel, base_z_mm: z, x_mm: x } => {
            need((200.0..=2000.0).contains(h) && (150.0..=1000.0).contains(w), "height must be from 200 to 2000 mm and width from 150 to 1000 mm")?;
            // The overlap of the rails stays 60 mm. Two stages move together, each one half of the travel.
            let stages = if travel + 60.0 < *h { 1 } else { 2 };
            need(*travel > 0.0 && travel / 2.0 + 60.0 < *h, "the travel must be shorter than two times the rails")?;
            let mut m = Maker::new("Elevator");
            let rail = m.part(tube("Elevator rail 2x1", 2.0 * IN, IN, IN / 8.0, *h));
            let bar = m.part(tube("Elevator cross bar 1x1", IN, IN, IN / 16.0, w - 2.0 * IN));
            let y = w / 2.0 - IN / 2.0;
            // The second frame stands in front of the first one
            let deep = 2.0 * IN + 3.0;
            let mut frames = vec![];
            for (n, name) in ["", "Moving "].into_iter().enumerate().take(stages) {
                let x = x + deep * n as f64;
                let title = |text: &str| if n == 0 { text.to_owned() } else { format!("{name}{}", text.to_lowercase()) };
                let left = m.put(&title("Left rail"), Source::Part { id: rail }, Transform::translation([x, y, *z]));
                let fixed = [
                    m.put(&title("Right rail"), Source::Part { id: rail }, Transform::translation([x, -y, *z])),
                    m.put(&title("Top bar"), Source::Part { id: bar }, lay(false, [x, IN - w / 2.0, z + h - IN / 2.0])),
                    m.put(&title("Bottom bar"), Source::Part { id: bar }, lay(false, [x, IN - w / 2.0, z + IN / 2.0])),
                ];
                m.fix(left, &fixed);
                frames.push(left);
            }
            let plate = Part::plate("Carriage plate", w - 2.0 * IN - 10.0, 120.0, 6.35);
            let plate = m.part(plate);
            // The plate stands across the robot, in front of the rails
            let front = x + deep * (stages - 1) as f64 + IN + 3.0;
            let frame = Frame { origin: [front, 5.0 + IN - w / 2.0, z + IN + 5.0], z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] };
            let carriage = m.put("Carriage", Source::Part { id: plate }, Transform::from_frame(&frame));
            let slider = |name: &str, child| Joint { name: name.into(), kind: JointKind::Slider, axis: [0.0, 0.0, 1.0], ..Joint::fixed(frames[0], child) };
            let joint = Joint { limits: Some([0.0, *travel]), ..slider("Elevator", carriage) };
            if let Some(second) = frames.get(1) {
                m.assembly.joints.push(Joint { follows: Some(Follow { joint: joint.id, ratio: 0.5 }), ..slider("Second stage", *second) });
            }
            m.assembly.joints.push(joint);
            Ok(m.done(root, "Add elevator", vec![]))
        }
        Template::Arm { length_mm: l, pivot_z_mm: z, x_mm: x, min_deg, max_deg } => {
            need((100.0..=1500.0).contains(l), "the arm must be from 100 to 1500 mm long")?;
            need(min_deg < max_deg && *min_deg <= 0.0 && *max_deg >= 0.0, "the angles must go from at most 0 to at least 0 degrees")?;
            let mut m = Maker::new("Arm");
            let post = m.part(tube("Arm post 2x1", 2.0 * IN, IN, IN / 8.0, z + IN));
            let arm = m.part(tube("Arm tube 2x1", IN, 2.0 * IN, IN / 16.0, *l));
            let left = m.put("Left post", Source::Part { id: post }, Transform::translation([*x, 1.2 * IN, 0.0]));
            let right = m.put("Right post", Source::Part { id: post }, Transform::translation([*x, -1.2 * IN, 0.0]));
            m.fix(left, &[right]);
            let moving = m.put("Arm", Source::Part { id: arm }, lay(true, [x - IN, 0.0, *z]));
            // The axis points to -Y, so a positive angle lifts the arm. The joint is in the coordinates of the post.
            let joint = Joint {
                name: "Shoulder".into(), kind: JointKind::Revolute, origin: [0.0, -1.2 * IN, *z], axis: [0.0, -1.0, 0.0],
                limits: Some([*min_deg, *max_deg]), ..Joint::fixed(left, moving)
            };
            m.assembly.joints.push(joint);
            Ok(m.done(root, "Add arm", vec![]))
        }
        Template::Gearbox { width_mm: w, height_mm: h, spacing_mm: s, thickness_mm: t } => {
            need(*w >= 60.0 && *h >= 60.0 && *s >= 10.0 && *t >= 1.0, "the gearbox is too small")?;
            let mut m = Maker::new("Gearbox");
            let mut plate = Part::plate("Gearbox plate", *w, *h, *t);
            let top = Frame { origin: [0.0, 0.0, *t], ..Frame::default() };
            let edge = 10.0;
            let corners = vec![[edge, edge], [w - edge, edge], [w - edge, h - edge], [edge, h - edge]];
            let hole = |points, diameter| FeatureKind::Hole { frame: top, points, diameter, depth: None, counterbore: None };
            plate.features.push(Feature::new("Standoff holes", hole(corners.clone(), 5.1)));
            // 1.125 inch bearings of 1/2 inch hex shafts
            plate.features.push(Feature::new("Bearing holes", hole(vec![[w / 3.0, h / 2.0], [2.0 * w / 3.0, h / 2.0]], 1.125 * IN)));
            plate.features.push(Feature::new("Corners", FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius: 6.0 }));
            let plate = m.part(plate);
            let post = FeatureKind::Cylinder { frame: Frame::default(), diameter: 9.525, length: *s, bore: Bore::Round { diameter: 4.1 }, mode: Mode::Add };
            let post = m.part(Part::new("Standoff", "aluminium_6061", vec![Feature::new("Standoff", post)]));
            let base = m.put("Plate A", Source::Part { id: plate }, Transform::default());
            let mut fixed = vec![m.put("Plate B", Source::Part { id: plate }, Transform::translation([0.0, 0.0, t + s]))];
            for (i, [x, y]) in corners.into_iter().enumerate() {
                fixed.push(m.put(&format!("Standoff {}", i + 1), Source::Part { id: post }, Transform::translation([x, y, *t])));
            }
            m.fix(base, &fixed);
            Ok(m.done(root, "Add gearbox", vec![]))
        }
    }
}
