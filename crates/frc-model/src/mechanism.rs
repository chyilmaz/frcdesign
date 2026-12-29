//! Data for calculations, wiring and notes. The numbers of motors and components are in the engineering data.

use crate::part::check_name;
use crate::{Error, Id, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A motor group that drives something
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mechanism {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    /// Key of a motor in the library
    pub motor: String,
    pub motors: u32,
    /// Motor turns for one turn of the output
    pub ratio: f64,
    /// From 0 to 1
    #[serde(default = "efficiency")]
    pub efficiency: f64,
    /// Supply limit of each motor
    #[serde(default = "limit")]
    pub current_limit_a: f64,
    /// Joint that shows the result of a simulation
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint: Option<Id>,
    #[serde(flatten)]
    pub kind: MechanismKind,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn efficiency() -> f64 {
    0.9
}

fn limit() -> f64 {
    40.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MechanismKind {
    Drivetrain {
        wheel_diameter_mm: f64,
        robot_mass_kg: f64,
        /// Between wheel and carpet
        friction: f64,
        wheel_base_mm: f64,
        track_width_mm: f64,
        cg_height_mm: f64,
    },
    Elevator {
        spool_diameter_mm: f64,
        load_kg: f64,
        travel_mm: f64,
        /// A cascade moves the load this many times as far as the rope
        #[serde(default = "one")]
        stages: u32,
    },
    Arm {
        /// From the joint to the centre of mass
        cg_distance_mm: f64,
        load_kg: f64,
        /// From the horizontal
        from_deg: f64,
        to_deg: f64,
    },
    Flywheel {
        /// Of all turning parts at the output
        inertia_kg_m2: f64,
        target_rpm: f64,
    },
}

fn one() -> u32 {
    1
}

impl Mechanism {
    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        let bad = |text: &str| Err(Error::Validation(format!("{:?}: {text}", self.name)));
        let positive = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v > 0.0);
        if !(1..=16).contains(&self.motors) {
            return bad("the number of motors must be from 1 to 16");
        }
        if !positive(&[self.ratio, self.efficiency, self.current_limit_a]) || self.efficiency > 1.0 {
            return bad("ratio, efficiency and current limit must be positive, and the efficiency at most 1");
        }
        let ok = match self.kind {
            MechanismKind::Drivetrain { wheel_diameter_mm, robot_mass_kg, friction, wheel_base_mm, track_width_mm, cg_height_mm } => {
                positive(&[wheel_diameter_mm, robot_mass_kg, friction, wheel_base_mm, track_width_mm, cg_height_mm])
            }
            MechanismKind::Elevator { spool_diameter_mm, load_kg, travel_mm, stages } => {
                positive(&[spool_diameter_mm, load_kg, travel_mm]) && (1..=5).contains(&stages)
            }
            MechanismKind::Arm { cg_distance_mm, load_kg, from_deg, to_deg } => {
                positive(&[cg_distance_mm, load_kg]) && from_deg.is_finite() && to_deg.is_finite() && from_deg != to_deg
            }
            MechanismKind::Flywheel { inertia_kg_m2, target_rpm } => positive(&[inertia_kg_m2, target_rpm]),
        };
        if ok { Ok(()) } else { bad("every value must be a positive number, and the range must not be empty") }
    }
}

/// One end of a wire
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WireEnd {
    pub instance: Id,
    #[serde(default)]
    pub port: String,
    /// Assemblies from the robot down to the instance. Only needed if one of them is used more than once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<Id>,
}

/// What a wire carries, which also gives its colours
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireKind {
    /// Plus and minus together
    #[default]
    Power,
    /// Only plus, for example through the main breaker
    Positive,
    Negative,
    /// The three phases of a brushless motor
    Phase,
    Can,
    /// Encoder, switch or another small cable
    Signal,
    /// Ethernet or USB
    Network,
}

impl WireKind {
    /// Conductors of the given size; `None` for a finished cable
    pub fn conductors(self) -> Option<u32> {
        match self {
            WireKind::Power | WireKind::Can => Some(2),
            WireKind::Positive | WireKind::Negative => Some(1),
            WireKind::Phase => Some(3),
            WireKind::Signal | WireKind::Network => None,
        }
    }

    /// In the power circuit, with a breaker
    pub fn is_power(self) -> bool {
        matches!(self, WireKind::Power | WireKind::Positive | WireKind::Negative | WireKind::Phase)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "usual")]
    pub kind: WireKind,
    pub from: WireEnd,
    pub to: WireEnd,
    /// Of the power distribution where the wire starts
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
    /// Made by the automatic wiring, which can replace it. A change by hand clears this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awg: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaker_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    /// Items that the wire goes along on its way, in this order
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<WireEnd>,
    /// Longer than its way by this part; without a value the program uses its own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slack_percent: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Largest slack and largest number of items on the way, so a wrong number cannot stop the program
pub const MOST_SLACK: f64 = 200.0;
pub const MOST_VIA: usize = 20;

fn usual(kind: &WireKind) -> bool {
    *kind == WireKind::Power
}

impl WireEnd {
    /// True if everything that this end names is in the list
    pub fn is_in(&self, instances: &std::collections::HashSet<Id>) -> bool {
        self.path.iter().chain([&self.instance]).all(|id| instances.contains(id))
    }
}

impl Wire {
    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        let numbers = [self.breaker_a, self.length_mm].into_iter().flatten().all(|v| v.is_finite() && v > 0.0);
        if !numbers {
            return Err(Error::Validation(format!("wire {:?}: a value must be positive", self.name)));
        }
        if self.slack_percent.is_some_and(|v| !(0.0..=MOST_SLACK).contains(&v)) {
            return Err(Error::Validation(format!("wire {:?}: the slack must be from 0 to {MOST_SLACK} %", self.name)));
        }
        if self.via.len() > MOST_VIA {
            return Err(Error::Validation(format!("wire {:?} can go along {MOST_VIA} parts at most", self.name)));
        }
        Ok(())
    }
}

/// A decision, a requirement or a fact that people and the assistant can use later
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub text: String,
    /// Where it comes from: a person, a rule number, a model name
    #[serde(default)]
    pub source: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Note {
    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        if self.text.len() > 100_000 { Err(Error::Validation("the note is too long".into())) } else { Ok(()) }
    }
}
