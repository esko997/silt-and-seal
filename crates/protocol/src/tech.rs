use crate::ids::{ActorId, RegionId};
use crate::skills::{
    WorkplaceKind, APT_ATTUNEMENT, APT_DEXTERITY, APT_STRENGTH, APT_WIT,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Simulation tick alias used by tech blueprints and provenance timestamps.
pub type Tick = u64;

/// Relative physical material properties (0..=1000 scale) governing composable tech viability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialProps {
    pub density: u16,
    pub hardness: u16,
    pub tensile: u16,
    pub melt_temp: u16,
    pub pressure_seal: u16,
    pub conductivity: u16,
    pub energy_density: u16,
    pub workability: u16,
}

/// Twelve physical material classes available across Far-Future Earth geology and ecology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    Wood,
    Stone,
    Clay,
    Fiber,
    Leather,
    Salt,
    SilicaGlass,
    Copper,
    Iron,
    Coal,
    CrudeOil,
    SalvageAlloy,
}

const ALL_MATERIALS: [MaterialKind; 12] = [
    MaterialKind::Wood,
    MaterialKind::Stone,
    MaterialKind::Clay,
    MaterialKind::Fiber,
    MaterialKind::Leather,
    MaterialKind::Salt,
    MaterialKind::SilicaGlass,
    MaterialKind::Copper,
    MaterialKind::Iron,
    MaterialKind::Coal,
    MaterialKind::CrudeOil,
    MaterialKind::SalvageAlloy,
];

impl MaterialKind {
    pub fn all() -> &'static [MaterialKind] {
        &ALL_MATERIALS
    }

    pub fn code(self) -> &'static str {
        match self {
            MaterialKind::Wood => "wood",
            MaterialKind::Stone => "stone",
            MaterialKind::Clay => "clay",
            MaterialKind::Fiber => "fiber",
            MaterialKind::Leather => "leather",
            MaterialKind::Salt => "salt",
            MaterialKind::SilicaGlass => "silica_glass",
            MaterialKind::Copper => "copper",
            MaterialKind::Iron => "iron",
            MaterialKind::Coal => "coal",
            MaterialKind::CrudeOil => "crude_oil",
            MaterialKind::SalvageAlloy => "salvage_alloy",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MaterialKind::Wood => "Wood",
            MaterialKind::Stone => "Stone",
            MaterialKind::Clay => "Clay",
            MaterialKind::Fiber => "Fiber",
            MaterialKind::Leather => "Leather",
            MaterialKind::Salt => "Salt",
            MaterialKind::SilicaGlass => "Silica Glass",
            MaterialKind::Copper => "Copper",
            MaterialKind::Iron => "Iron",
            MaterialKind::Coal => "Coal",
            MaterialKind::CrudeOil => "Crude Oil",
            MaterialKind::SalvageAlloy => "Salvage Alloy",
        }
    }

    pub fn props(self) -> MaterialProps {
        match self {
            MaterialKind::Wood => MaterialProps {
                density: 280,
                hardness: 260,
                tensile: 380,
                melt_temp: 180,
                pressure_seal: 140,
                conductivity: 5,
                energy_density: 380,
                workability: 600,
            },
            MaterialKind::Stone => MaterialProps {
                density: 680,
                hardness: 620,
                tensile: 180,
                melt_temp: 720,
                pressure_seal: 360,
                conductivity: 10,
                energy_density: 0,
                workability: 280,
            },
            MaterialKind::Clay => MaterialProps {
                density: 520,
                hardness: 300,
                tensile: 150,
                melt_temp: 540,
                pressure_seal: 320,
                conductivity: 15,
                energy_density: 0,
                workability: 820,
            },
            MaterialKind::Fiber => MaterialProps {
                density: 160,
                hardness: 90,
                tensile: 540,
                melt_temp: 140,
                pressure_seal: 80,
                conductivity: 10,
                energy_density: 180,
                workability: 860,
            },
            MaterialKind::Leather => MaterialProps {
                density: 240,
                hardness: 180,
                tensile: 620,
                melt_temp: 160,
                pressure_seal: 420,
                conductivity: 15,
                energy_density: 120,
                workability: 780,
            },
            MaterialKind::Salt => MaterialProps {
                density: 460,
                hardness: 220,
                tensile: 80,
                melt_temp: 440,
                pressure_seal: 120,
                conductivity: 85,
                energy_density: 0,
                workability: 500,
            },
            MaterialKind::SilicaGlass => MaterialProps {
                density: 580,
                hardness: 560,
                tensile: 220,
                melt_temp: 640,
                pressure_seal: 460,
                conductivity: 5,
                energy_density: 0,
                workability: 420,
            },
            MaterialKind::Copper => MaterialProps {
                density: 840,
                hardness: 460,
                tensile: 580,
                melt_temp: 660,
                pressure_seal: 680,
                conductivity: 940,
                energy_density: 0,
                workability: 740,
            },
            MaterialKind::Iron => MaterialProps {
                density: 780,
                hardness: 720,
                tensile: 760,
                melt_temp: 860,
                pressure_seal: 820,
                conductivity: 260,
                energy_density: 0,
                workability: 600,
            },
            MaterialKind::Coal => MaterialProps {
                density: 360,
                hardness: 240,
                tensile: 110,
                melt_temp: 320,
                pressure_seal: 90,
                conductivity: 120,
                energy_density: 760,
                workability: 420,
            },
            MaterialKind::CrudeOil => MaterialProps {
                density: 220,
                hardness: 10,
                tensile: 10,
                melt_temp: 80,
                pressure_seal: 40,
                conductivity: 5,
                energy_density: 960,
                workability: 300,
            },
            MaterialKind::SalvageAlloy => MaterialProps {
                density: 820,
                hardness: 900,
                tensile: 920,
                melt_temp: 960,
                pressure_seal: 950,
                conductivity: 860,
                energy_density: 0,
                workability: 780,
            },
        }
    }

    pub fn parse(s: &str) -> Option<MaterialKind> {
        let norm = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match norm.as_str() {
            "wood" | "timber" | "hardwood" => Some(MaterialKind::Wood),
            "stone" | "limestone" | "rock" => Some(MaterialKind::Stone),
            "clay" | "ceramic" | "brick" => Some(MaterialKind::Clay),
            "fiber" | "hemp" | "reed" => Some(MaterialKind::Fiber),
            "leather" | "hide" => Some(MaterialKind::Leather),
            "salt" | "brine" | "brine_salt" => Some(MaterialKind::Salt),
            "silica_glass" | "silica" | "glass" | "silica_sand" => Some(MaterialKind::SilicaGlass),
            "copper" | "copper_ore" => Some(MaterialKind::Copper),
            "iron" | "iron_ore" | "steel" => Some(MaterialKind::Iron),
            "coal" | "coal_seam" | "coke" => Some(MaterialKind::Coal),
            "crude_oil" | "oil" | "crude_oil_seep" | "petroleum" => Some(MaterialKind::CrudeOil),
            "salvage_alloy" | "salvage" | "alloy" | "ancient_salvage" => {
                Some(MaterialKind::SalvageAlloy)
            }
            _ => None,
        }
    }
}

/// Composable physical energy/material transformation coupler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Coupler {
    RollingContact { mat: MaterialKind },
    EdgeTool { mat: MaterialKind },
    HeatVessel { fuel: MaterialKind, vessel_mat: MaterialKind },
    PressureToTorque { fluid: String, chamber_mat: MaterialKind },
    TorqueToCurrent { coil_mat: MaterialKind, core_mat: MaterialKind },
    CurrentToTorque { coil_mat: MaterialKind },
    KilnSmelt { fuel: MaterialKind, ore: MaterialKind },
    PipeConduit { mat: MaterialKind },
    DistillRefine { fuel: MaterialKind, input: MaterialKind },
    Preservation { agent: MaterialKind },
}

impl Coupler {
    pub fn label(&self) -> String {
        match self {
            Coupler::RollingContact { mat } => format!("Rolling Contact ({})", mat.label()),
            Coupler::EdgeTool { mat } => format!("Edge Tool ({})", mat.label()),
            Coupler::HeatVessel { fuel, vessel_mat } => {
                format!("Heat Vessel ({} in {})", fuel.label(), vessel_mat.label())
            }
            Coupler::PressureToTorque { fluid, chamber_mat } => {
                format!("Pressure-to-Torque ({fluid} in {})", chamber_mat.label())
            }
            Coupler::TorqueToCurrent { coil_mat, core_mat } => format!(
                "Torque-to-Current ({} coil / {} core)",
                coil_mat.label(),
                core_mat.label()
            ),
            Coupler::CurrentToTorque { coil_mat } => {
                format!("Current-to-Torque ({} coil)", coil_mat.label())
            }
            Coupler::KilnSmelt { fuel, ore } => {
                format!("Kiln Smelt ({} + {})", fuel.label(), ore.label())
            }
            Coupler::PipeConduit { mat } => format!("Pipe Conduit ({})", mat.label()),
            Coupler::DistillRefine { fuel, input } => {
                format!("Distill & Refine ({} -> {})", fuel.label(), input.label())
            }
            Coupler::Preservation { agent } => format!("Preservation ({})", agent.label()),
        }
    }

    pub fn canonical_token(&self) -> String {
        match self {
            Coupler::RollingContact { mat } => format!("rolling_contact_{}", mat.code()),
            Coupler::EdgeTool { mat } => format!("edge_tool_{}", mat.code()),
            Coupler::HeatVessel { fuel, vessel_mat } => {
                format!("heat_vessel_{}_{}", fuel.code(), vessel_mat.code())
            }
            Coupler::PressureToTorque { fluid, chamber_mat } => {
                let fl = normalize_fluid(fluid);
                format!("pressure_to_torque_{fl}_{}", chamber_mat.code())
            }
            Coupler::TorqueToCurrent { coil_mat, core_mat } => {
                format!("torque_to_current_{}_{}", coil_mat.code(), core_mat.code())
            }
            Coupler::CurrentToTorque { coil_mat } => {
                format!("current_to_torque_{}", coil_mat.code())
            }
            Coupler::KilnSmelt { fuel, ore } => {
                format!("kiln_smelt_{}_{}", fuel.code(), ore.code())
            }
            Coupler::PipeConduit { mat } => format!("pipe_conduit_{}", mat.code()),
            Coupler::DistillRefine { fuel, input } => {
                format!("distill_refine_{}_{}", fuel.code(), input.code())
            }
            Coupler::Preservation { agent } => format!("preservation_{}", agent.code()),
        }
    }

    fn collect_materials(&self, out: &mut BTreeSet<MaterialKind>) {
        match *self {
            Coupler::RollingContact { mat }
            | Coupler::EdgeTool { mat }
            | Coupler::CurrentToTorque { coil_mat: mat }
            | Coupler::PipeConduit { mat }
            | Coupler::Preservation { agent: mat } => {
                out.insert(mat);
            }
            Coupler::HeatVessel { fuel, vessel_mat } => {
                out.insert(fuel);
                out.insert(vessel_mat);
            }
            Coupler::PressureToTorque { chamber_mat, .. } => {
                out.insert(chamber_mat);
            }
            Coupler::TorqueToCurrent { coil_mat, core_mat } => {
                out.insert(coil_mat);
                out.insert(core_mat);
            }
            Coupler::KilnSmelt { fuel, ore } => {
                out.insert(fuel);
                out.insert(ore);
            }
            Coupler::DistillRefine { fuel, input } => {
                out.insert(fuel);
                out.insert(input);
            }
        }
    }
}

fn normalize_fluid(raw: &str) -> String {
    let norm = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match norm.as_str() {
        "water" | "river" | "hydro" => "water".to_string(),
        "steam" | "vapor" => "steam".to_string(),
        "combusted_gas" | "combustion" | "gas" | "fuel_gas" => "combusted_gas".to_string(),
        other => other.to_string(),
    }
}

/// Parse a compact coupler specification string such as `"heat_vessel:coal:iron"`.
pub fn parse_coupler_spec(spec: &str) -> Option<Coupler> {
    let parts: Vec<String> = spec
        .trim()
        .split(':')
        .map(|p| p.trim().to_ascii_lowercase().replace(['-', ' '], "_"))
        .collect();
    if parts.is_empty() {
        return None;
    }
    match parts[0].as_str() {
        "rolling_contact" | "wheel" | "axle" if parts.len() == 2 => {
            Some(Coupler::RollingContact {
                mat: MaterialKind::parse(&parts[1])?,
            })
        }
        "edge_tool" | "tool" if parts.len() == 2 => Some(Coupler::EdgeTool {
            mat: MaterialKind::parse(&parts[1])?,
        }),
        "heat_vessel" | "boiler" if parts.len() == 3 => Some(Coupler::HeatVessel {
            fuel: MaterialKind::parse(&parts[1])?,
            vessel_mat: MaterialKind::parse(&parts[2])?,
        }),
        "pressure_to_torque" | "piston" | "turbine" if parts.len() == 3 => {
            let fluid = normalize_fluid(&parts[1]);
            if !matches!(fluid.as_str(), "water" | "steam" | "combusted_gas") {
                return None;
            }
            Some(Coupler::PressureToTorque {
                fluid,
                chamber_mat: MaterialKind::parse(&parts[2])?,
            })
        }
        "torque_to_current" | "dynamo" | "generator" if parts.len() == 3 => {
            Some(Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::parse(&parts[1])?,
                core_mat: MaterialKind::parse(&parts[2])?,
            })
        }
        "current_to_torque" | "motor" if parts.len() == 2 => Some(Coupler::CurrentToTorque {
            coil_mat: MaterialKind::parse(&parts[1])?,
        }),
        "kiln_smelt" | "smelt" | "furnace" if parts.len() == 3 => Some(Coupler::KilnSmelt {
            fuel: MaterialKind::parse(&parts[1])?,
            ore: MaterialKind::parse(&parts[2])?,
        }),
        "pipe_conduit" | "pipe" if parts.len() == 2 => Some(Coupler::PipeConduit {
            mat: MaterialKind::parse(&parts[1])?,
        }),
        "distill_refine" | "distill" | "refine" if parts.len() == 3 => {
            Some(Coupler::DistillRefine {
                fuel: MaterialKind::parse(&parts[1])?,
                input: MaterialKind::parse(&parts[2])?,
            })
        }
        "preservation" | "cure" if parts.len() == 2 => Some(Coupler::Preservation {
            agent: MaterialKind::parse(&parts[1])?,
        }),
        _ => None,
    }
}

/// Ergonomic named coupler presets for AI stewards and quick prototyping.
pub fn parse_prototype_preset(name: &str) -> Option<Vec<Coupler>> {
    let norm = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match norm.as_str() {
        "freight_cart" => Some(vec![Coupler::RollingContact {
            mat: MaterialKind::Wood,
        }]),
        "watermill" => Some(vec![Coupler::PressureToTorque {
            fluid: "water".to_string(),
            chamber_mat: MaterialKind::Wood,
        }]),
        "hydro_dynamo" => Some(vec![
            Coupler::PressureToTorque {
                fluid: "water".to_string(),
                chamber_mat: MaterialKind::Wood,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Copper,
                core_mat: MaterialKind::Iron,
            },
        ]),
        "steam_piston" => Some(vec![
            Coupler::HeatVessel {
                fuel: MaterialKind::Coal,
                vessel_mat: MaterialKind::Iron,
            },
            Coupler::PressureToTorque {
                fluid: "steam".to_string(),
                chamber_mat: MaterialKind::Iron,
            },
        ]),
        "steam_dynamo" => Some(vec![
            Coupler::HeatVessel {
                fuel: MaterialKind::Coal,
                vessel_mat: MaterialKind::Iron,
            },
            Coupler::PressureToTorque {
                fluid: "steam".to_string(),
                chamber_mat: MaterialKind::Iron,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Copper,
                core_mat: MaterialKind::Iron,
            },
        ]),
        "combustion_engine" => Some(vec![
            Coupler::DistillRefine {
                fuel: MaterialKind::Coal,
                input: MaterialKind::CrudeOil,
            },
            Coupler::PressureToTorque {
                fluid: "combusted_gas".to_string(),
                chamber_mat: MaterialKind::Iron,
            },
        ]),
        "electric_motor" => Some(vec![Coupler::CurrentToTorque {
            coil_mat: MaterialKind::Copper,
        }]),
        "blast_furnace" => Some(vec![Coupler::KilnSmelt {
            fuel: MaterialKind::Coal,
            ore: MaterialKind::Iron,
        }]),
        "oil_refinery" => Some(vec![Coupler::DistillRefine {
            fuel: MaterialKind::Coal,
            input: MaterialKind::CrudeOil,
        }]),
        "pressure_pipe" => Some(vec![Coupler::PipeConduit {
            mat: MaterialKind::Iron,
        }]),
        _ => None,
    }
}

/// Canonical deterministic identifier for a coupler graph (order-independent).
pub fn blueprint_code(couplers: &[Coupler]) -> String {
    let mut tokens: Vec<String> = couplers.iter().map(|c| c.canonical_token()).collect();
    tokens.sort();
    tokens.dedup();
    tokens.join("__")
}

/// Emergent technological domain derived from a coupler graph's physics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TechDomain {
    Hauling,
    HydroMechanical,
    ThermalSmelting,
    SteamPower,
    ElectricalGrid,
    InternalCombustion,
    Refining,
    FluidConduit,
    Toolcraft,
    Preservation,
}

impl TechDomain {
    pub fn code(self) -> &'static str {
        match self {
            TechDomain::Hauling => "hauling",
            TechDomain::HydroMechanical => "hydro_mechanical",
            TechDomain::ThermalSmelting => "thermal_smelting",
            TechDomain::SteamPower => "steam_power",
            TechDomain::ElectricalGrid => "electrical_grid",
            TechDomain::InternalCombustion => "internal_combustion",
            TechDomain::Refining => "refining",
            TechDomain::FluidConduit => "fluid_conduit",
            TechDomain::Toolcraft => "toolcraft",
            TechDomain::Preservation => "preservation",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TechDomain::Hauling => "Hauling & Wheels",
            TechDomain::HydroMechanical => "Hydro-Mechanical",
            TechDomain::ThermalSmelting => "Thermal Smelting",
            TechDomain::SteamPower => "Steam Power",
            TechDomain::ElectricalGrid => "Electrical Grid",
            TechDomain::InternalCombustion => "Internal Combustion",
            TechDomain::Refining => "Chemical Refining",
            TechDomain::FluidConduit => "Fluid Conduit",
            TechDomain::Toolcraft => "Toolcraft",
            TechDomain::Preservation => "Preservation",
        }
    }
}

/// Pure deterministic physics evaluation result for a proposed coupler blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechPhysicsEval {
    pub viable: bool,
    pub failure_reason: Option<String>,
    pub domain: TechDomain,
    pub emergent_name: String,
    pub skill_code: String,
    pub skill_name: String,
    pub skill_title_noun: String,
    pub primary_aptitude: u8,
    pub power_watts: u32,
    pub grid_watts: u32,
    pub efficiency_pct: u8,
    pub reliability_pct: u8,
    pub rolling_factor_x10: u16,
    pub required_materials: Vec<MaterialKind>,
    pub target_workplaces: Vec<WorkplaceKind>,
}

fn rejected_eval(reason: impl Into<String>, required_materials: Vec<MaterialKind>) -> TechPhysicsEval {
    TechPhysicsEval {
        viable: false,
        failure_reason: Some(reason.into()),
        domain: TechDomain::Toolcraft,
        emergent_name: "Failed Prototype".to_string(),
        skill_code: String::new(),
        skill_name: String::new(),
        skill_title_noun: String::new(),
        primary_aptitude: APT_WIT,
        power_watts: 0,
        grid_watts: 0,
        efficiency_pct: 0,
        reliability_pct: 0,
        rolling_factor_x10: 10,
        required_materials,
        target_workplaces: Vec::new(),
    }
}

fn push_unique_workplace(workplaces: &mut Vec<WorkplaceKind>, kind: WorkplaceKind) {
    if !workplaces.contains(&kind) {
        workplaces.push(kind);
    }
}

/// Deterministically evaluate physical viability, emergent domain, power output,
/// and minted craft skill for any composed coupler graph.
pub fn evaluate_blueprint(couplers: &[Coupler]) -> TechPhysicsEval {
    if couplers.is_empty() {
        return rejected_eval("Blueprint contains no physical couplers", Vec::new());
    }

    let mut mat_set = BTreeSet::new();
    for c in couplers {
        c.collect_materials(&mut mat_set);
    }
    let required_materials: Vec<MaterialKind> = mat_set.into_iter().collect();

    let mut rolling_mat: Option<MaterialKind> = None;
    let mut edge_mat: Option<MaterialKind> = None;
    let mut heat_vessel: Option<(MaterialKind, MaterialKind)> = None;
    let mut hydro_chamber: Option<MaterialKind> = None;
    let mut steam_chamber: Option<MaterialKind> = None;
    let mut combustion_chamber: Option<MaterialKind> = None;
    let mut dynamo: Option<(MaterialKind, MaterialKind)> = None;
    let mut motor_coil: Option<MaterialKind> = None;
    let mut kiln: Option<(MaterialKind, MaterialKind)> = None;
    let mut pipe_mat: Option<MaterialKind> = None;
    let mut refine: Option<(MaterialKind, MaterialKind)> = None;
    let mut preservation: Option<MaterialKind> = None;

    // 1. Validate each coupler's local material physics
    for c in couplers {
        match c {
            Coupler::RollingContact { mat } => {
                let p = mat.props();
                if p.hardness < 180 && p.tensile < 500 {
                    return rejected_eval(
                        format!(
                            "Rolling contact material {} hardness ({}) and tensile ({}) too low for axle or rope-hoist load",
                            mat.label(),
                            p.hardness,
                            p.tensile
                        ),
                        required_materials,
                    );
                }
                rolling_mat = Some(*mat);
            }
            Coupler::EdgeTool { mat } => {
                if mat.props().hardness < 350 {
                    return rejected_eval(
                        format!(
                            "Edge tool material {} hardness ({}) too low to hold an edge",
                            mat.label(),
                            mat.props().hardness
                        ),
                        required_materials,
                    );
                }
                edge_mat = Some(*mat);
            }
            Coupler::HeatVessel { fuel, vessel_mat } => {
                let fp = fuel.props();
                let vp = vessel_mat.props();
                if fp.energy_density < 250 {
                    return rejected_eval(
                        format!(
                            "HeatVessel fuel {} energy_density ({}) too low for sustained heat",
                            fuel.label(),
                            fp.energy_density
                        ),
                        required_materials,
                    );
                }
                let needed_melt = fp.energy_density / 2 + 120;
                if vp.melt_temp < needed_melt {
                    return rejected_eval(
                        format!(
                            "Vessel melt_temp too low for fuel heat ({} melt_temp {} < required {} for {})",
                            vessel_mat.label(),
                            vp.melt_temp,
                            needed_melt,
                            fuel.label()
                        ),
                        required_materials,
                    );
                }
                heat_vessel = Some((*fuel, *vessel_mat));
            }
            Coupler::PressureToTorque { fluid, chamber_mat } => {
                let fl = normalize_fluid(fluid);
                let cp = chamber_mat.props();
                match fl.as_str() {
                    "water" => {
                        if cp.hardness < 200 {
                            return rejected_eval(
                                format!(
                                    "Hydro rotor {} hardness ({}) too low for river current",
                                    chamber_mat.label(),
                                    cp.hardness
                                ),
                                required_materials,
                            );
                        }
                        hydro_chamber = Some(*chamber_mat);
                    }
                    "steam" => {
                        if cp.pressure_seal < 550 {
                            return rejected_eval(
                                format!(
                                    "Chamber pressure_seal insufficient for steam ({} seal {} < 550)",
                                    chamber_mat.label(),
                                    cp.pressure_seal
                                ),
                                required_materials,
                            );
                        }
                        steam_chamber = Some(*chamber_mat);
                    }
                    "combusted_gas" => {
                        if cp.pressure_seal < 700 {
                            return rejected_eval(
                                format!(
                                    "Chamber pressure_seal insufficient for combusted_gas ({} seal {} < 700)",
                                    chamber_mat.label(),
                                    cp.pressure_seal
                                ),
                                required_materials,
                            );
                        }
                        combustion_chamber = Some(*chamber_mat);
                    }
                    _ => {
                        return rejected_eval(
                            format!("Unknown working fluid '{fluid}' in PressureToTorque"),
                            required_materials,
                        );
                    }
                }
            }
            Coupler::TorqueToCurrent { coil_mat, core_mat } => {
                if coil_mat.props().conductivity < 200 {
                    return rejected_eval(
                        format!(
                            "Coil material conductivity too low ({} conductivity {} < 200)",
                            coil_mat.label(),
                            coil_mat.props().conductivity
                        ),
                        required_materials,
                    );
                }
                let core_p = core_mat.props();
                if core_p.hardness < 350 || core_p.density < 500 {
                    return rejected_eval(
                        format!(
                            "Dynamo core {} lacks density/hardness for magnetic rotor",
                            core_mat.label()
                        ),
                        required_materials,
                    );
                }
                dynamo = Some((*coil_mat, *core_mat));
            }
            Coupler::CurrentToTorque { coil_mat } => {
                if coil_mat.props().conductivity < 200 {
                    return rejected_eval(
                        format!(
                            "Coil material conductivity too low ({} conductivity {} < 200)",
                            coil_mat.label(),
                            coil_mat.props().conductivity
                        ),
                        required_materials,
                    );
                }
                motor_coil = Some(*coil_mat);
            }
            Coupler::KilnSmelt { fuel, ore } => {
                if fuel.props().energy_density < 250 {
                    return rejected_eval(
                        format!(
                            "Kiln fuel {} energy_density ({}) too low for smelting",
                            fuel.label(),
                            fuel.props().energy_density
                        ),
                        required_materials,
                    );
                }
                if ore.props().melt_temp < 400 || ore.props().density < 450 {
                    return rejected_eval(
                        format!("{} cannot be smelted in a kiln", ore.label()),
                        required_materials,
                    );
                }
                kiln = Some((*fuel, *ore));
            }
            Coupler::PipeConduit { mat } => {
                if mat.props().pressure_seal < 300 {
                    return rejected_eval(
                        format!(
                            "Conduit material {} pressure_seal ({}) too low for piping",
                            mat.label(),
                            mat.props().pressure_seal
                        ),
                        required_materials,
                    );
                }
                pipe_mat = Some(*mat);
            }
            Coupler::DistillRefine { fuel, input } => {
                if fuel.props().energy_density < 250 {
                    return rejected_eval(
                        format!(
                            "Refinery fuel {} energy_density ({}) too low for distillation",
                            fuel.label(),
                            fuel.props().energy_density
                        ),
                        required_materials,
                    );
                }
                if !matches!(
                    input,
                    MaterialKind::CrudeOil | MaterialKind::Salt | MaterialKind::Wood
                ) {
                    return rejected_eval(
                        format!("{} cannot be distilled into refined fractions", input.label()),
                        required_materials,
                    );
                }
                refine = Some((*fuel, *input));
            }
            Coupler::Preservation { agent } => {
                if !matches!(
                    agent,
                    MaterialKind::Salt
                        | MaterialKind::SilicaGlass
                        | MaterialKind::Clay
                        | MaterialKind::Fiber
                ) {
                    return rejected_eval(
                        format!("{} does not inhibit biological spoilage", agent.label()),
                        required_materials,
                    );
                }
                preservation = Some(*agent);
            }
        }
    }

    // 2. Validate cross-coupler causal requirements
    if steam_chamber.is_some() && heat_vessel.is_none() {
        return rejected_eval(
            "Steam PressureToTorque requires a HeatVessel boiler to generate steam",
            required_materials,
        );
    }

    let has_refined_oil = matches!(refine, Some((_, MaterialKind::CrudeOil)))
        || matches!(heat_vessel, Some((MaterialKind::CrudeOil, _)));
    if combustion_chamber.is_some() && !has_refined_oil {
        return rejected_eval(
            "Internal combustion requires refined CrudeOil fuel source",
            required_materials,
        );
    }

    let has_torque_source = hydro_chamber.is_some()
        || steam_chamber.is_some()
        || combustion_chamber.is_some()
        || rolling_mat.is_some();
    if dynamo.is_some() && !has_torque_source {
        return rejected_eval(
            "TorqueToCurrent dynamo requires a mechanical torque source",
            required_materials,
        );
    }

    // 3. Compute emergent rolling factor, mechanical wattage, compound synergies, and grid wattage
    let mut rolling_factor_x10: u16 = if let Some(rm) = rolling_mat {
        let p = rm.props();
        if p.hardness < 180 && p.tensile >= 500 {
            10u16.saturating_add((p.tensile / 2 + p.workability / 2) / 60)
        } else {
            10u16.saturating_add((p.hardness.saturating_add(p.workability)) / 60)
        }
    } else {
        10
    };
    if motor_coil.is_some() && rolling_mat.is_some() {
        rolling_factor_x10 = rolling_factor_x10.saturating_add(6);
    }

    let prime_mover_watts: u32 = if let Some(cc) = combustion_chamber {
        let seal_bonus = (cc.props().pressure_seal.saturating_sub(700) as u32) * 6;
        let refine_fuel_bonus = match refine {
            Some((fuel, _)) => fuel.props().energy_density.saturating_sub(760) as u32,
            None => 0,
        };
        (5200 + seal_bonus)
            .min(6800)
            .saturating_add(refine_fuel_bonus)
    } else if let (Some((fuel, vessel)), Some(sc)) = (heat_vessel, steam_chamber) {
        let fuel_term = ((fuel.props().energy_density as u32) * 14) / 10;
        let seal_term = (sc.props().pressure_seal.saturating_sub(550) as u32) * 2;
        let vessel_term = (vessel.props().melt_temp.saturating_sub(500) as u32) / 2;
        (2400 + fuel_term + seal_term + vessel_term).clamp(2800, 5000)
    } else if let Some(hc) = hydro_chamber {
        1100 + (hc.props().hardness as u32) / 2
    } else {
        0
    };

    let has_prime_mover =
        combustion_chamber.is_some() || steam_chamber.is_some() || hydro_chamber.is_some();

    let mut power_watts: u32 = if has_prime_mover {
        prime_mover_watts
    } else if let Some(mc) = motor_coil {
        1600 + (mc.props().conductivity as u32) * 2
    } else if let Some(rm) = rolling_mat {
        let p = rm.props();
        if p.hardness < 180 && p.tensile >= 500 {
            (260 + (p.tensile as u32) / 3).clamp(300, 520)
        } else {
            (280 + (p.hardness as u32 + p.workability as u32) / 5).clamp(300, 620)
        }
    } else if let Some((fuel, _)) = kiln {
        1400 + (fuel.props().energy_density as u32)
    } else if let Some((fuel, _)) = refine {
        1500 + (fuel.props().energy_density as u32)
    } else if let Some((fuel, _)) = heat_vessel {
        900 + (fuel.props().energy_density as u32)
    } else if let Some(pm) = pipe_mat {
        450 + (pm.props().pressure_seal as u32) / 2
    } else if let Some(em) = edge_mat {
        220 + (em.props().hardness as u32) / 3
    } else {
        180
    };

    // Compound synergy 1: RollingContact paired with prime mover or electric motor
    if rolling_mat.is_some() && has_prime_mover {
        power_watts = power_watts.saturating_add(power_watts / 10);
    } else if rolling_mat.is_some() && motor_coil.is_some() {
        power_watts = power_watts.saturating_add(600);
    }

    // Compound synergy 2: KilnSmelt + PressureToTorque (Forced-Draft Blast Furnace) or Motor
    let is_forced_draft_furnace =
        kiln.is_some() && has_prime_mover && dynamo.is_none() && motor_coil.is_none();
    if let Some((k_fuel, _)) = kiln {
        if has_prime_mover {
            let kiln_base = 1400 + (k_fuel.props().energy_density as u32);
            let combined_base = power_watts.max(kiln_base);
            power_watts = combined_base.saturating_add(prime_mover_watts / 3);
        } else if motor_coil.is_some() {
            power_watts =
                power_watts.saturating_add((k_fuel.props().energy_density as u32) / 2 + 300);
        }
    }

    // Compound synergy 3: Motor + DistillRefine (when no prime mover)
    if motor_coil.is_some() && !has_prime_mover {
        if let Some((r_fuel, _)) = refine {
            power_watts =
                power_watts.saturating_add((r_fuel.props().energy_density as u32) / 2 + 250);
        }
    }

    // Compound synergy 4: EdgeTool paired with mechanical/electrical drive or thermal unit
    if let Some(em) = edge_mat {
        if has_prime_mover || motor_coil.is_some() || rolling_mat.is_some() {
            power_watts = power_watts.saturating_add((em.props().hardness as u32) * 2);
        } else if kiln.is_some() || refine.is_some() || heat_vessel.is_some() {
            power_watts = power_watts.saturating_add(em.props().hardness as u32);
        }
    }

    // Compound synergy 5: Preservation paired with HeatVessel, PipeConduit, or active machinery
    let has_other_for_preservation = has_prime_mover
        || motor_coil.is_some()
        || rolling_mat.is_some()
        || kiln.is_some()
        || refine.is_some()
        || pipe_mat.is_some()
        || heat_vessel.is_some();
    if preservation.is_some() && has_other_for_preservation {
        if let Some((hv_fuel, _)) = heat_vessel {
            if !has_prime_mover && motor_coil.is_none() {
                let hv_base = 900 + (hv_fuel.props().energy_density as u32);
                power_watts = power_watts.max(hv_base).saturating_add(260);
            } else {
                power_watts = power_watts.saturating_add(220);
            }
        } else {
            power_watts = power_watts.saturating_add(220);
        }
    }

    // Compound synergy 6: Pressurized Conduit synergy (PipeConduit paired with any active stage)
    let has_pipe_partner = has_prime_mover
        || motor_coil.is_some()
        || refine.is_some()
        || kiln.is_some()
        || preservation.is_some()
        || heat_vessel.is_some()
        || rolling_mat.is_some()
        || edge_mat.is_some();
    let pipe_eff_bonus: u32 = if let Some(pm) = pipe_mat {
        if has_pipe_partner {
            power_watts = power_watts.saturating_add((pm.props().pressure_seal as u32) / 3);
            ((pm.props().pressure_seal as u32) / 120).clamp(2, 8)
        } else {
            0
        }
    } else {
        0
    };

    // Compound synergy 7: Hybrid motor + prime mover
    if let Some(mc) = motor_coil {
        if has_prime_mover {
            power_watts = power_watts.saturating_add(mc.props().conductivity as u32);
        }
    }

    let edge_eff_bonus: u32 = edge_mat
        .map(|em| ((em.props().hardness as u32) / 160).clamp(3, 6))
        .unwrap_or(0);
    let pres_eff_bonus: u32 = if preservation.is_some() { 5 } else { 0 };

    let grid_watts: u32 = if let Some((coil, core)) = dynamo {
        let base_gw = ((power_watts as u64) * (coil.props().conductivity as u64)) / 1100;
        let core_bonus =
            ((core.props().tensile.saturating_sub(760) as u64) * (power_watts as u64)) / 800;
        ((base_gw + core_bonus) as u32).max(120)
    } else {
        0
    };

    // 4. Classify domain, emergent name, minted craft skill, efficiency, and target workplaces
    if let Some((coil, core)) = dynamo {
        let mut name = if let Some(cc) = combustion_chamber {
            let mut parts = String::new();
            if let Some((fuel, _)) = refine {
                if fuel != MaterialKind::Coal {
                    parts.push_str(&format!("{}-Refined ", fuel.label()));
                }
            }
            parts.push_str("Combustion-Electric ");
            if cc != MaterialKind::Iron {
                parts.push_str(&format!("{}-Block ", cc.label()));
            }
            if core != MaterialKind::Iron {
                parts.push_str(&format!("{}-Core ", core.label()));
            }
            format!("{parts}{} Dynamo", coil.label())
        } else if let (Some((fuel, vessel)), Some(sc)) = (heat_vessel, steam_chamber) {
            let mut parts = String::new();
            if fuel != MaterialKind::Coal {
                parts.push_str(&format!("{}-Fired ", fuel.label()));
            }
            parts.push_str("Steam-Electric ");
            if sc != MaterialKind::Iron {
                parts.push_str(&format!("{}-Chamber ", sc.label()));
            } else if vessel != MaterialKind::Iron {
                parts.push_str(&format!("{}-Boiler ", vessel.label()));
            }
            if core != MaterialKind::Iron {
                parts.push_str(&format!("{}-Core ", core.label()));
            }
            format!("{parts}{} Dynamo", coil.label())
        } else if let Some(hc) = hydro_chamber {
            let mut parts = String::from("Hydro-Electric ");
            if hc != MaterialKind::Wood {
                parts.push_str(&format!("{}-Rotor ", hc.label()));
            }
            if core != MaterialKind::Iron {
                parts.push_str(&format!("{}-Core ", core.label()));
            }
            format!("{parts}{} Dynamo", coil.label())
        } else {
            let mut parts = String::from("Mechanical ");
            if let Some(rm) = rolling_mat {
                if rm != MaterialKind::Wood {
                    parts.push_str(&format!("{}-Wheel ", rm.label()));
                }
            }
            if core != MaterialKind::Iron {
                parts.push_str(&format!("{}-Core ", core.label()));
            }
            format!("{parts}{} Dynamo", coil.label())
        };

        if let Some(rm) = rolling_mat {
            if has_prime_mover {
                name = format!("{}-Mounted {name}", rm.label());
            }
        }
        if let Some(em) = edge_mat {
            name.push_str(&format!(" & {} Bore Rig", em.label()));
        }
        if let Some((_, ore)) = kiln {
            name.push_str(&format!(" & {} Co-Gen Smelter", ore.label()));
        }
        if let Some(pm) = pipe_mat {
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Retort", agent.label()));
        }

        let core_eff_bonus = (core.props().tensile.saturating_sub(760) as u32) / 30;
        let rolling_eff_bonus = if rolling_mat.is_some() && has_prime_mover {
            3
        } else {
            0
        };
        let kiln_eff_bonus = if kiln.is_some() { 4 } else { 0 };
        let eff = ((coil.props().conductivity as u32 * 55 + core.props().density as u32 * 30)
            / 1000
            + 20
            + core_eff_bonus
            + pipe_eff_bonus
            + edge_eff_bonus
            + rolling_eff_bonus
            + kiln_eff_bonus
            + pres_eff_bonus)
            .clamp(45, 98) as u8;
        let rel = ((core.props().tensile as u32 + coil.props().workability as u32) / 22 + 30)
            .clamp(55, 97) as u8;

        let mut target_workplaces = vec![
            WorkplaceKind::Workshop,
            WorkplaceKind::Foundry,
            WorkplaceKind::Sawmill,
            WorkplaceKind::WellPump,
        ];
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
        }
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::MineShaft);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
        }
        if rolling_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bazaar);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
        }
        if kiln.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Kiln);
        }
        if preservation.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::FarmPlot);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ElectricalGrid,
            emergent_name: name,
            skill_code: "dynamo_winding".to_string(),
            skill_name: "Dynamo-Winding".to_string(),
            skill_title_noun: "Electro-Wright".to_string(),
            primary_aptitude: APT_WIT,
            power_watts,
            grid_watts,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(coil) = motor_coil {
        let mut extra_eff: u32 = pipe_eff_bonus;
        let mut name: String;
        let mut target_workplaces: Vec<WorkplaceKind>;

        if let Some(em) = edge_mat {
            extra_eff = extra_eff.saturating_add(((em.props().hardness as u32) / 150).clamp(3, 7));
            name = if coil == em {
                format!("{} Electric Rotary Drill", coil.label())
            } else {
                format!("{}-Wound {} Electric Rotary Drill", coil.label(), em.label())
            };
            target_workplaces = vec![
                WorkplaceKind::MineShaft,
                WorkplaceKind::QuarryPit,
                WorkplaceKind::Sawmill,
                WorkplaceKind::Workshop,
            ];
            if rolling_mat.is_some() {
                extra_eff = extra_eff.saturating_add(3);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bazaar);
            }
            if let Some(pm) = pipe_mat {
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
                name.push_str(&format!(" with {} Conduit", pm.label()));
            }
        } else if let Some(rm) = rolling_mat {
            extra_eff = extra_eff.saturating_add(4);
            name = if coil == rm {
                format!("{} Electric Rail Cart", coil.label())
            } else {
                format!("{}-Driven {} Electric Rail Cart", coil.label(), rm.label())
            };
            target_workplaces = vec![
                WorkplaceKind::Bazaar,
                WorkplaceKind::QuarryPit,
                WorkplaceKind::MineShaft,
                WorkplaceKind::Sawmill,
            ];
            if let Some(pm) = pipe_mat {
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
                name.push_str(&format!(" with {} Conduit", pm.label()));
            }
        } else if let Some((fuel, ore)) = kiln {
            extra_eff = extra_eff.saturating_add(6);
            name = if coil == MaterialKind::Copper {
                format!("{}-Fired {} Electric-Draft Smelter", fuel.label(), ore.label())
            } else {
                format!(
                    "{}-Fired {} {}-Coil Electric-Draft Smelter",
                    fuel.label(),
                    ore.label(),
                    coil.label()
                )
            };
            target_workplaces = vec![WorkplaceKind::Foundry, WorkplaceKind::Kiln];
            if let Some(pm) = pipe_mat {
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
                name.push_str(&format!(" with {} Conduit", pm.label()));
            }
        } else if let Some(pm) = pipe_mat {
            name = if coil == pm {
                format!("{} Electric High-Head Pump", coil.label())
            } else {
                format!("{} Electric High-Head {} Pump", coil.label(), pm.label())
            };
            target_workplaces = vec![
                WorkplaceKind::WellPump,
                WorkplaceKind::FarmPlot,
                WorkplaceKind::MineShaft,
                WorkplaceKind::OilDerrick,
            ];
        } else if let Some((fuel, input)) = refine {
            extra_eff = extra_eff.saturating_add(6);
            name = if fuel == MaterialKind::Coal {
                format!("{} {}-Driven Electric Refinery", input.label(), coil.label())
            } else {
                format!(
                    "{}-Fired {} {}-Driven Electric Refinery",
                    fuel.label(),
                    input.label(),
                    coil.label()
                )
            };
            target_workplaces = vec![
                WorkplaceKind::OilDerrick,
                WorkplaceKind::Apothecary,
                WorkplaceKind::Kiln,
                WorkplaceKind::Workshop,
            ];
        } else if let Some(agent) = preservation {
            extra_eff = extra_eff.saturating_add(6);
            name = format!("{} Electric {} Curing Vault", coil.label(), agent.label());
            target_workplaces = vec![
                WorkplaceKind::Bakery,
                WorkplaceKind::Apothecary,
                WorkplaceKind::FarmPlot,
            ];
        } else {
            name = if has_prime_mover {
                format!("Hybrid {} Electric Drive", coil.label())
            } else {
                format!("{} Electric Motor", coil.label())
            };
            target_workplaces = vec![
                WorkplaceKind::WellPump,
                WorkplaceKind::Sawmill,
                WorkplaceKind::Workshop,
                WorkplaceKind::MineShaft,
            ];
        }

        if let Some(agent) = preservation {
            if edge_mat.is_some() || rolling_mat.is_some() || kiln.is_some() || pipe_mat.is_some() || refine.is_some() {
                extra_eff = extra_eff.saturating_add(4);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::FarmPlot);
                name.push_str(&format!(" & {} Retort", agent.label()));
            }
        }

        let eff = ((coil.props().conductivity as u32 * 70) / 1000 + 28 + extra_eff).clamp(48, 97)
            as u8;
        let rel = ((coil.props().workability as u32 + coil.props().tensile as u32) / 20 + 26)
            .clamp(55, 96) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ElectricalGrid,
            emergent_name: name,
            skill_code: "motor_tuning".to_string(),
            skill_name: "Motor-Tuning".to_string(),
            skill_title_noun: "Motorwright".to_string(),
            primary_aptitude: APT_DEXTERITY,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if is_forced_draft_furnace {
        let (fuel, ore) = kiln.expect("is_forced_draft_furnace implies kiln");
        let mut name = if let Some(cc) = combustion_chamber {
            if cc == MaterialKind::Iron {
                format!(
                    "{}-Fired {} Combustion-Draft Blast Furnace",
                    fuel.label(),
                    ore.label()
                )
            } else {
                format!(
                    "{}-Fired {} {} Combustion-Draft Blast Furnace",
                    fuel.label(),
                    ore.label(),
                    cc.label()
                )
            }
        } else if let Some(sc) = steam_chamber {
            if sc == MaterialKind::Iron {
                format!(
                    "{}-Fired {} Steam-Draft Blast Furnace",
                    fuel.label(),
                    ore.label()
                )
            } else {
                format!(
                    "{}-Fired {} {} Steam-Draft Blast Furnace",
                    fuel.label(),
                    ore.label(),
                    sc.label()
                )
            }
        } else {
            let hc = hydro_chamber.expect("forced-draft furnace has a prime mover");
            if hc == MaterialKind::Wood {
                format!(
                    "{}-Fired {} Hydro-Draft Blast Furnace",
                    fuel.label(),
                    ore.label()
                )
            } else {
                format!(
                    "{}-Fired {} {}-Bellows Blast Furnace",
                    fuel.label(),
                    ore.label(),
                    hc.label()
                )
            }
        };

        let mut target_workplaces = vec![WorkplaceKind::Foundry, WorkplaceKind::Kiln];
        if let Some(em) = edge_mat {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::MineShaft);
            name.push_str(&format!(" & {} Forge", em.label()));
        }
        if let Some(pm) = pipe_mat {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
            name.push_str(&format!(" & {} Retort", agent.label()));
        }

        let eff = ((fuel.props().energy_density as u32 * 55 + ore.props().density as u32 * 25)
            / 1000
            + 24
            + 8
            + pipe_eff_bonus
            + edge_eff_bonus
            + pres_eff_bonus)
            .clamp(50, 97) as u8;
        let rel = ((ore.props().melt_temp as u32) / 14 + 34).clamp(55, 95) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ThermalSmelting,
            emergent_name: name,
            skill_code: "blast_smelting".to_string(),
            skill_name: "Blast-Smelting".to_string(),
            skill_title_noun: "Furnacemaster".to_string(),
            primary_aptitude: APT_STRENGTH,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(cc) = combustion_chamber {
        let fuel_prefix = match refine {
            Some((MaterialKind::CrudeOil, _)) => "Oil-Cracked ".to_string(),
            Some((fuel, _)) if fuel != MaterialKind::Coal => {
                format!("{}-Refined ", fuel.label())
            }
            _ => String::new(),
        };
        let mut name = if let Some(em) = edge_mat {
            if cc == em {
                format!("{fuel_prefix}{} Combustion Bore Drill", cc.label())
            } else {
                format!(
                    "{fuel_prefix}{} Combustion {}-Bit Bore Drill",
                    cc.label(),
                    em.label()
                )
            }
        } else if let Some(rm) = rolling_mat {
            if rm == MaterialKind::Wood {
                format!("{fuel_prefix}{} Combustion Freight Tractor", cc.label())
            } else {
                format!(
                    "{fuel_prefix}{} Combustion {}-Wheel Freight Tractor",
                    cc.label(),
                    rm.label()
                )
            }
        } else {
            format!("{fuel_prefix}{} Internal Combustion Engine", cc.label())
        };
        if let Some(pm) = pipe_mat {
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Retort", agent.label()));
        }

        let rolling_eff_bonus = if rolling_mat.is_some() { 4 } else { 0 };
        let eff = ((cc.props().pressure_seal as u32 * 65) / 1000
            + 26
            + pipe_eff_bonus
            + edge_eff_bonus
            + rolling_eff_bonus
            + pres_eff_bonus)
            .clamp(55, 97) as u8;
        let rel = ((cc.props().tensile as u32 + cc.props().melt_temp as u32) / 24 + 18)
            .clamp(52, 95) as u8;

        let mut target_workplaces = vec![
            WorkplaceKind::OilDerrick,
            WorkplaceKind::MineShaft,
            WorkplaceKind::Sawmill,
            WorkplaceKind::Foundry,
        ];
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
        }
        if rolling_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bazaar);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
        }
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
        }
        if preservation.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::FarmPlot);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::InternalCombustion,
            emergent_name: name,
            skill_code: "combustion_tuning".to_string(),
            skill_name: "Combustion-Tuning".to_string(),
            skill_title_noun: "Enginewright".to_string(),
            primary_aptitude: APT_WIT,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let (Some((fuel, vessel)), Some(sc)) = (heat_vessel, steam_chamber) {
        let mut name = if let Some(em) = edge_mat {
            if sc == em {
                format!("{}-Fired {} Steam Bore Drill", fuel.label(), sc.label())
            } else {
                format!(
                    "{}-Fired {} Steam {}-Bit Bore Drill",
                    fuel.label(),
                    sc.label(),
                    em.label()
                )
            }
        } else if let Some(rm) = rolling_mat {
            if sc == MaterialKind::Iron && rm == MaterialKind::Wood {
                format!("{}-Fired Steam Tractor", fuel.label())
            } else {
                format!(
                    "{}-Fired {} Steam {}-Wheel Tractor",
                    fuel.label(),
                    sc.label(),
                    rm.label()
                )
            }
        } else if vessel != sc && vessel != MaterialKind::Iron {
            format!(
                "{}-Fired {}-Boiler {} Steam Piston",
                fuel.label(),
                vessel.label(),
                sc.label()
            )
        } else {
            format!("{}-Fired {} Steam Piston", fuel.label(), sc.label())
        };
        if let Some(pm) = pipe_mat {
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Retort", agent.label()));
        }

        let rolling_eff_bonus = if rolling_mat.is_some() { 4 } else { 0 };
        let eff = ((sc.props().pressure_seal as u32 * 50 + fuel.props().energy_density as u32 * 30)
            / 1000
            + 20
            + pipe_eff_bonus
            + edge_eff_bonus
            + rolling_eff_bonus
            + pres_eff_bonus)
            .clamp(50, 97) as u8;
        let rel = ((vessel.props().melt_temp as u32 + sc.props().tensile as u32) / 22 + 16)
            .clamp(52, 95) as u8;

        let mut target_workplaces = vec![
            WorkplaceKind::MineShaft,
            WorkplaceKind::Foundry,
            WorkplaceKind::WellPump,
            WorkplaceKind::Sawmill,
        ];
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
        }
        if rolling_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bazaar);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
        }
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
        }
        if preservation.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::FarmPlot);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::SteamPower,
            emergent_name: name,
            skill_code: "boiler_fitting".to_string(),
            skill_name: "Boiler-Fitting".to_string(),
            skill_title_noun: "Boilerwright".to_string(),
            primary_aptitude: APT_DEXTERITY,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(hc) = hydro_chamber {
        let mut name = if let Some(em) = edge_mat {
            if hc == em {
                format!("{} Hydro Rotary Mill", hc.label())
            } else {
                format!("{} Hydro {}-Bit Rotary Mill", hc.label(), em.label())
            }
        } else if let Some(rm) = rolling_mat {
            if hc == rm {
                format!("{} Hydro Haul Winch", hc.label())
            } else {
                format!("{} Hydro {} Haul Winch", hc.label(), rm.label())
            }
        } else {
            format!("{} River Watermill", hc.label())
        };
        if let Some(pm) = pipe_mat {
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Retort", agent.label()));
        }

        let rolling_eff_bonus = if rolling_mat.is_some() { 4 } else { 0 };
        let eff = ((hc.props().workability as u32 + hc.props().hardness as u32) / 22
            + 34
            + pipe_eff_bonus
            + edge_eff_bonus
            + rolling_eff_bonus
            + pres_eff_bonus)
            .clamp(52, 96) as u8;
        let rel = ((hc.props().tensile as u32 + hc.props().hardness as u32) / 18 + 38)
            .clamp(58, 96) as u8;

        let mut target_workplaces = vec![
            WorkplaceKind::Bakery,
            WorkplaceKind::Sawmill,
            WorkplaceKind::WellPump,
        ];
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::MineShaft);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
        }
        if rolling_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bazaar);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::QuarryPit);
        }
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
        }
        if preservation.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::FarmPlot);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::HydroMechanical,
            emergent_name: name,
            skill_code: "millwrighting".to_string(),
            skill_name: "Millwrighting".to_string(),
            skill_title_noun: "Millwright".to_string(),
            primary_aptitude: APT_DEXTERITY,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(rm) = rolling_mat {
        let p = rm.props();
        let is_rope_hoist = p.hardness < 180 && p.tensile >= 500;
        let mut name = if let Some(em) = edge_mat {
            if is_rope_hoist {
                format!("{} Rope-Hoist {} Rig", rm.label(), em.label())
            } else {
                format!("{} {}-Bladed Excavation Cart", rm.label(), em.label())
            }
        } else if let Some(pm) = pipe_mat {
            if is_rope_hoist {
                format!("{} Rope-Hoist {}-Piped Lift", rm.label(), pm.label())
            } else {
                format!("{} {}-Piped Tanker Cart", rm.label(), pm.label())
            }
        } else if is_rope_hoist {
            format!("{} Rope-and-Pulley Hoist", rm.label())
        } else {
            format!("{} Freight Cart", rm.label())
        };
        if edge_mat.is_some() {
            if let Some(pm) = pipe_mat {
                name.push_str(&format!(" with {} Conduit", pm.label()));
            }
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Vault", agent.label()));
        }

        let eff = ((p.hardness as u32 + p.workability as u32) / 20
            + 28
            + pipe_eff_bonus
            + edge_eff_bonus
            + pres_eff_bonus)
            .clamp(50, 96) as u8;
        let rel = ((p.tensile as u32 + p.hardness as u32) / 18 + 34).clamp(55, 96) as u8;

        let mut target_workplaces = vec![
            WorkplaceKind::Bazaar,
            WorkplaceKind::QuarryPit,
            WorkplaceKind::MineShaft,
            WorkplaceKind::Sawmill,
        ];
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
        }
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
        }
        if preservation.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Apothecary);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Hauling,
            emergent_name: name,
            skill_code: "cartwrighting".to_string(),
            skill_name: "Cartwrighting".to_string(),
            skill_title_noun: "Cartwright".to_string(),
            primary_aptitude: APT_DEXTERITY,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some((fuel, ore)) = kiln {
        let mut name = format!("{}-Fired {} Blast Furnace", fuel.label(), ore.label());
        if let Some(em) = edge_mat {
            name.push_str(&format!(" & {} Forge", em.label()));
        }
        if let Some(pm) = pipe_mat {
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Retort", agent.label()));
        }

        let eff = ((fuel.props().energy_density as u32 * 55 + ore.props().density as u32 * 25)
            / 1000
            + 24
            + pipe_eff_bonus
            + edge_eff_bonus
            + pres_eff_bonus)
            .clamp(50, 96) as u8;
        let rel = ((ore.props().melt_temp as u32) / 14 + 32).clamp(55, 92) as u8;

        let mut target_workplaces = vec![WorkplaceKind::Foundry, WorkplaceKind::Kiln];
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
        }
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::OilDerrick);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ThermalSmelting,
            emergent_name: name,
            skill_code: "blast_smelting".to_string(),
            skill_name: "Blast-Smelting".to_string(),
            skill_title_noun: "Furnacemaster".to_string(),
            primary_aptitude: APT_STRENGTH,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some((fuel, input)) = refine {
        let mut name = if fuel == MaterialKind::Coal {
            format!("{} Fractional Refinery", input.label())
        } else {
            format!("{}-Fired {} Fractional Refinery", fuel.label(), input.label())
        };
        if let Some(pm) = pipe_mat {
            name.push_str(&format!(" with {} Conduit", pm.label()));
        }
        if let Some(agent) = preservation {
            name.push_str(&format!(" & {} Curing Retort", agent.label()));
        }

        let eff = ((fuel.props().energy_density as u32 * 60) / 1000
            + 30
            + pipe_eff_bonus
            + edge_eff_bonus
            + pres_eff_bonus)
            .clamp(50, 96) as u8;
        let rel = 74;

        let mut target_workplaces = vec![
            WorkplaceKind::OilDerrick,
            WorkplaceKind::Apothecary,
            WorkplaceKind::Kiln,
        ];
        if pipe_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::WellPump);
        }
        if preservation.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Bakery);
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::FarmPlot);
        }

        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Refining,
            emergent_name: name,
            skill_code: "fractional_refining".to_string(),
            skill_name: "Fractional Refining".to_string(),
            skill_title_noun: "Refiner".to_string(),
            primary_aptitude: APT_WIT,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(agent) = preservation {
        let (name, eff, rel, mut target_workplaces) = match (heat_vessel, pipe_mat) {
            (Some((fuel, _vessel)), Some(pm)) => (
                format!(
                    "Pressurized {}-Heated {} Curing Retort with {} Conduit",
                    fuel.label(),
                    agent.label(),
                    pm.label()
                ),
                (78 + 8 + pipe_eff_bonus).clamp(50, 97) as u8,
                91u8,
                vec![
                    WorkplaceKind::Bakery,
                    WorkplaceKind::Apothecary,
                    WorkplaceKind::FarmPlot,
                    WorkplaceKind::WellPump,
                    WorkplaceKind::OilDerrick,
                ],
            ),
            (Some((fuel, vessel)), None) => (
                if vessel == MaterialKind::Iron {
                    format!("{}-Heated {} Curing Retort", fuel.label(), agent.label())
                } else {
                    format!(
                        "{}-Heated {} {} Curing Retort",
                        fuel.label(),
                        vessel.label(),
                        agent.label()
                    )
                },
                (78 + 8).min(97) as u8,
                90u8,
                vec![
                    WorkplaceKind::Bakery,
                    WorkplaceKind::Apothecary,
                    WorkplaceKind::FarmPlot,
                ],
            ),
            (None, Some(pm)) => (
                format!("Pressurized {}-Piped {} Curing Retort", pm.label(), agent.label()),
                (78 + 8 + pipe_eff_bonus).clamp(50, 97) as u8,
                90u8,
                vec![
                    WorkplaceKind::Bakery,
                    WorkplaceKind::Apothecary,
                    WorkplaceKind::FarmPlot,
                    WorkplaceKind::WellPump,
                    WorkplaceKind::OilDerrick,
                ],
            ),
            (None, None) => (
                if agent == MaterialKind::Fiber {
                    "Fiber Dry-Sacking Filtration Vault".to_string()
                } else {
                    format!("{} Curing Vault", agent.label())
                },
                if agent == MaterialKind::Fiber { 72u8 } else { 78u8 },
                if agent == MaterialKind::Fiber { 84u8 } else { 88u8 },
                vec![
                    WorkplaceKind::Bakery,
                    WorkplaceKind::Apothecary,
                    WorkplaceKind::FarmPlot,
                ],
            ),
        };
        if edge_mat.is_some() {
            push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
        }
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Preservation,
            emergent_name: name,
            skill_code: "preservation_craft".to_string(),
            skill_name: "Preservation Craft".to_string(),
            skill_title_noun: "Curer".to_string(),
            primary_aptitude: APT_ATTUNEMENT,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(pm) = pipe_mat {
        if let Some((fuel, vessel)) = heat_vessel {
            let eff = (68 + pipe_eff_bonus + edge_eff_bonus).clamp(50, 96) as u8;
            let mut target_workplaces = vec![
                WorkplaceKind::Kiln,
                WorkplaceKind::Foundry,
                WorkplaceKind::Bakery,
                WorkplaceKind::WellPump,
                WorkplaceKind::OilDerrick,
            ];
            let mut name = format!(
                "{}-Fired {} Thermal Boiler with {} Conduit",
                fuel.label(),
                vessel.label(),
                pm.label()
            );
            if let Some(em) = edge_mat {
                push_unique_workplace(&mut target_workplaces, WorkplaceKind::Workshop);
                name.push_str(&format!(" & {} Tooling", em.label()));
            }
            return TechPhysicsEval {
                viable: true,
                failure_reason: None,
                domain: TechDomain::ThermalSmelting,
                emergent_name: name,
                skill_code: "thermal_boilers".to_string(),
                skill_name: "Thermal Boilers".to_string(),
                skill_title_noun: "Stoker".to_string(),
                primary_aptitude: APT_STRENGTH,
                power_watts,
                grid_watts: 0,
                efficiency_pct: eff,
                reliability_pct: 78,
                rolling_factor_x10,
                required_materials,
                target_workplaces,
            };
        }
        let eff = ((pm.props().pressure_seal as u32 * 70) / 1000
            + 25
            + pipe_eff_bonus
            + edge_eff_bonus)
            .clamp(50, 96) as u8;
        let rel = ((pm.props().hardness as u32 + pm.props().pressure_seal as u32) / 22 + 24)
            .clamp(55, 96) as u8;
        let (name, target_workplaces) = if let Some(em) = edge_mat {
            (
                format!("Pressurized {}-Piped {} Edge Tools", pm.label(), em.label()),
                vec![
                    WorkplaceKind::WellPump,
                    WorkplaceKind::FarmPlot,
                    WorkplaceKind::OilDerrick,
                    WorkplaceKind::Workshop,
                    WorkplaceKind::QuarryPit,
                ],
            )
        } else {
            (
                format!("{} Pressure Conduit", pm.label()),
                vec![
                    WorkplaceKind::WellPump,
                    WorkplaceKind::FarmPlot,
                    WorkplaceKind::OilDerrick,
                ],
            )
        };
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::FluidConduit,
            emergent_name: name,
            skill_code: "pipefitting".to_string(),
            skill_name: "Pipefitting".to_string(),
            skill_title_noun: "Pipefitter".to_string(),
            primary_aptitude: APT_DEXTERITY,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces,
        };
    }

    if let Some(em) = edge_mat {
        if let Some((fuel, vessel)) = heat_vessel {
            let eff = (68 + edge_eff_bonus).clamp(50, 96) as u8;
            return TechPhysicsEval {
                viable: true,
                failure_reason: None,
                domain: TechDomain::ThermalSmelting,
                emergent_name: format!(
                    "{}-Fired {} Thermal Forge & {} Tooling",
                    fuel.label(),
                    vessel.label(),
                    em.label()
                ),
                skill_code: "thermal_boilers".to_string(),
                skill_name: "Thermal Boilers".to_string(),
                skill_title_noun: "Stoker".to_string(),
                primary_aptitude: APT_STRENGTH,
                power_watts,
                grid_watts: 0,
                efficiency_pct: eff,
                reliability_pct: 78,
                rolling_factor_x10,
                required_materials,
                target_workplaces: vec![
                    WorkplaceKind::Kiln,
                    WorkplaceKind::Foundry,
                    WorkplaceKind::Workshop,
                    WorkplaceKind::QuarryPit,
                ],
            };
        }
        let eff = ((em.props().hardness as u32 * 70) / 1000 + 26).clamp(50, 95) as u8;
        let rel = ((em.props().tensile as u32 + em.props().hardness as u32) / 20 + 22)
            .clamp(55, 96) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Toolcraft,
            emergent_name: format!("{} Precision Edge Tools", em.label()),
            skill_code: "toolsmithing".to_string(),
            skill_name: "Toolsmithing".to_string(),
            skill_title_noun: "Toolsmith".to_string(),
            primary_aptitude: APT_DEXTERITY,
            power_watts,
            grid_watts: 0,
            efficiency_pct: eff,
            reliability_pct: rel,
            rolling_factor_x10,
            required_materials,
            target_workplaces: vec![
                WorkplaceKind::Workshop,
                WorkplaceKind::Sawmill,
                WorkplaceKind::QuarryPit,
            ],
        };
    }

    // Standalone HeatVessel fallback
    let (fuel, vessel) = heat_vessel.expect("validated non-empty coupler graph");
    TechPhysicsEval {
        viable: true,
        failure_reason: None,
        domain: TechDomain::ThermalSmelting,
        emergent_name: format!("{}-Fired {} Thermal Boiler", fuel.label(), vessel.label()),
        skill_code: "thermal_boilers".to_string(),
        skill_name: "Thermal Boilers".to_string(),
        skill_title_noun: "Stoker".to_string(),
        primary_aptitude: APT_STRENGTH,
        power_watts,
        grid_watts: 0,
        efficiency_pct: 68,
        reliability_pct: 76,
        rolling_factor_x10,
        required_materials,
        target_workplaces: vec![
            WorkplaceKind::Kiln,
            WorkplaceKind::Foundry,
            WorkplaceKind::Bakery,
        ],
    }
}

/// Discovered physical technology blueprint stored in `WorldState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechBlueprint {
    pub id: u32,
    pub code: String,
    pub name: String,
    pub domain: TechDomain,
    pub couplers: Vec<Coupler>,
    pub inventor_person_id: Option<u32>,
    pub inventor_name: String,
    pub origin_region_id: RegionId,
    pub origin_actor_id: Option<ActorId>,
    pub discovered_tick: Tick,
    pub minted_skill_id: u32,
    pub minted_skill_name: String,
    pub power_watts: u32,
    pub grid_watts: u32,
    pub efficiency_pct: u8,
    pub reliability_pct: u8,
    pub rolling_factor_x10: u16,
    pub adopted_workplaces: u32,
    pub codex_archive_id: Option<u32>,
    #[serde(default)]
    pub known_by_actors: Vec<ActorId>,
}

/// Regional electrical distribution grid with conductive I^2R line losses and pole links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerGridState {
    pub region_id: RegionId,
    pub conductor_mat: MaterialKind,
    pub generated_watts: u32,
    pub consumed_watts: u32,
    pub line_loss_watts: u32,
    pub powered_workplaces: u32,
    #[serde(default)]
    pub pole_tiles: Vec<(u16, u16)>,
    #[serde(default)]
    pub links: Vec<(u16, u16, u16, u16)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_preset_names_remain_exact_and_unchanged() {
        let cases = [
            ("freight_cart", "Wood Freight Cart"),
            ("watermill", "Wood River Watermill"),
            ("hydro_dynamo", "Hydro-Electric Copper Dynamo"),
            ("steam_piston", "Coal-Fired Iron Steam Piston"),
            ("steam_dynamo", "Steam-Electric Copper Dynamo"),
            ("combustion_engine", "Iron Internal Combustion Engine"),
            ("electric_motor", "Copper Electric Motor"),
            ("blast_furnace", "Coal-Fired Iron Blast Furnace"),
            ("oil_refinery", "Crude Oil Fractional Refinery"),
            ("pressure_pipe", "Iron Pressure Conduit"),
        ];
        for (preset, expected_name) in cases {
            let couplers = parse_prototype_preset(preset)
                .unwrap_or_else(|| panic!("preset '{preset}' should exist"));
            let eval = evaluate_blueprint(&couplers);
            assert!(
                eval.viable,
                "preset '{preset}' should be viable: {:?}",
                eval.failure_reason
            );
            assert_eq!(
                eval.emergent_name, expected_name,
                "preset '{preset}' canonical emergent_name must remain unchanged"
            );
        }
    }

    #[test]
    fn material_upgrades_produce_distinct_names_and_physical_gains() {
        let base_hydro = evaluate_blueprint(&parse_prototype_preset("hydro_dynamo").unwrap());
        let alloy_core_hydro = evaluate_blueprint(&[
            Coupler::PressureToTorque {
                fluid: "water".to_string(),
                chamber_mat: MaterialKind::Wood,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Copper,
                core_mat: MaterialKind::SalvageAlloy,
            },
        ]);
        assert!(alloy_core_hydro.viable);
        assert_ne!(alloy_core_hydro.emergent_name, base_hydro.emergent_name);
        assert!(alloy_core_hydro.emergent_name.contains("Salvage Alloy"));
        assert!(alloy_core_hydro.grid_watts > base_hydro.grid_watts + 150);

        let iron_rotor_hydro = evaluate_blueprint(&[
            Coupler::PressureToTorque {
                fluid: "water".to_string(),
                chamber_mat: MaterialKind::Iron,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Copper,
                core_mat: MaterialKind::Iron,
            },
        ]);
        assert!(iron_rotor_hydro.viable);
        assert_ne!(iron_rotor_hydro.emergent_name, base_hydro.emergent_name);
        assert!(iron_rotor_hydro.power_watts > base_hydro.power_watts + 150);

        let base_steam = evaluate_blueprint(&parse_prototype_preset("steam_piston").unwrap());
        let oil_alloy_steam = evaluate_blueprint(&[
            Coupler::HeatVessel {
                fuel: MaterialKind::CrudeOil,
                vessel_mat: MaterialKind::SalvageAlloy,
            },
            Coupler::PressureToTorque {
                fluid: "steam".to_string(),
                chamber_mat: MaterialKind::SalvageAlloy,
            },
        ]);
        assert!(oil_alloy_steam.viable);
        assert_ne!(oil_alloy_steam.emergent_name, base_steam.emergent_name);
        assert!(oil_alloy_steam.emergent_name.contains("Crude Oil"));
        assert!(oil_alloy_steam.emergent_name.contains("Salvage Alloy"));
        assert!(oil_alloy_steam.power_watts > base_steam.power_watts + 400);
    }

    #[test]
    fn compound_three_and_four_coupler_chains_yield_cumulative_synergies() {
        // 1. 4-coupler Steam Dynamo + Copper Conduit -> higher power, grid watts, efficiency, and OilDerrick workplace
        let base_sd = evaluate_blueprint(&parse_prototype_preset("steam_dynamo").unwrap());
        let piped_sd = evaluate_blueprint(&[
            Coupler::HeatVessel {
                fuel: MaterialKind::Coal,
                vessel_mat: MaterialKind::Iron,
            },
            Coupler::PressureToTorque {
                fluid: "steam".to_string(),
                chamber_mat: MaterialKind::Iron,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Copper,
                core_mat: MaterialKind::Iron,
            },
            Coupler::PipeConduit {
                mat: MaterialKind::Copper,
            },
        ]);
        assert!(piped_sd.viable);
        assert!(piped_sd.power_watts >= base_sd.power_watts + 200);
        assert!(piped_sd.grid_watts > base_sd.grid_watts + 150);
        assert!(piped_sd.efficiency_pct > base_sd.efficiency_pct);
        assert!(piped_sd.target_workplaces.contains(&WorkplaceKind::OilDerrick));
        assert!(piped_sd.emergent_name.contains("Copper Conduit"));

        // 2. Motor + EdgeTool -> Electric Rotary Drill
        let base_motor = evaluate_blueprint(&parse_prototype_preset("electric_motor").unwrap());
        let drill = evaluate_blueprint(&[
            Coupler::CurrentToTorque {
                coil_mat: MaterialKind::Copper,
            },
            Coupler::EdgeTool {
                mat: MaterialKind::Iron,
            },
        ]);
        assert!(drill.viable);
        assert!(drill.power_watts >= base_motor.power_watts + 1400);
        assert!(drill.efficiency_pct > base_motor.efficiency_pct);
        assert!(drill.emergent_name.contains("Electric Rotary Drill"));
        assert!(drill.target_workplaces.contains(&WorkplaceKind::QuarryPit));

        // 3. Motor + RollingContact -> Electric Rail Cart (higher rolling_factor_x10 + 600W)
        let base_cart = evaluate_blueprint(&[Coupler::RollingContact {
            mat: MaterialKind::Iron,
        }]);
        let rail_cart = evaluate_blueprint(&[
            Coupler::CurrentToTorque {
                coil_mat: MaterialKind::Copper,
            },
            Coupler::RollingContact {
                mat: MaterialKind::Iron,
            },
        ]);
        assert!(rail_cart.viable);
        assert!(rail_cart.rolling_factor_x10 >= base_cart.rolling_factor_x10 + 6);
        assert!(rail_cart.power_watts >= base_motor.power_watts + 600);
        assert!(rail_cart.emergent_name.contains("Electric Rail Cart"));

        // 4. Motor + PipeConduit -> Electric High-Head Pump
        let pump = evaluate_blueprint(&[
            Coupler::CurrentToTorque {
                coil_mat: MaterialKind::Copper,
            },
            Coupler::PipeConduit {
                mat: MaterialKind::Iron,
            },
        ]);
        assert!(pump.viable);
        assert!(pump.power_watts >= base_motor.power_watts + 250);
        assert!(pump.emergent_name.contains("Electric High-Head"));
        assert!(pump.target_workplaces.contains(&WorkplaceKind::FarmPlot));

        // 5. Steam Piston + EdgeTool (3 couplers) -> Steam Bore Drill
        let base_steam = evaluate_blueprint(&parse_prototype_preset("steam_piston").unwrap());
        let steam_drill = evaluate_blueprint(&[
            Coupler::HeatVessel {
                fuel: MaterialKind::Coal,
                vessel_mat: MaterialKind::Iron,
            },
            Coupler::PressureToTorque {
                fluid: "steam".to_string(),
                chamber_mat: MaterialKind::Iron,
            },
            Coupler::EdgeTool {
                mat: MaterialKind::SalvageAlloy,
            },
        ]);
        assert!(steam_drill.viable);
        assert!(steam_drill.power_watts >= base_steam.power_watts + 1800);
        assert!(steam_drill.emergent_name.contains("Bore Drill"));
        assert!(steam_drill.target_workplaces.contains(&WorkplaceKind::QuarryPit));

        // 6. KilnSmelt + PressureToTorque (Hydro Bellows) -> Forced-Draft Blast Furnace (+8% eff)
        let base_kiln = evaluate_blueprint(&parse_prototype_preset("blast_furnace").unwrap());
        let forced_furnace = evaluate_blueprint(&[
            Coupler::KilnSmelt {
                fuel: MaterialKind::Coal,
                ore: MaterialKind::Iron,
            },
            Coupler::PressureToTorque {
                fluid: "water".to_string(),
                chamber_mat: MaterialKind::Wood,
            },
        ]);
        assert!(forced_furnace.viable);
        assert_eq!(forced_furnace.domain, TechDomain::ThermalSmelting);
        assert!(forced_furnace.power_watts >= base_kiln.power_watts + 350);
        assert!(forced_furnace.efficiency_pct >= base_kiln.efficiency_pct + 8);
        assert!(forced_furnace.emergent_name.contains("Draft Blast Furnace"));

        // 7. Preservation + PipeConduit -> Pressurized Curing Retort (+8% eff + conduit bonus)
        let base_pres = evaluate_blueprint(&[Coupler::Preservation {
            agent: MaterialKind::Salt,
        }]);
        let retort = evaluate_blueprint(&[
            Coupler::Preservation {
                agent: MaterialKind::Salt,
            },
            Coupler::PipeConduit {
                mat: MaterialKind::Iron,
            },
        ]);
        assert!(retort.viable);
        assert_eq!(retort.domain, TechDomain::Preservation);
        assert!(retort.power_watts > base_pres.power_watts + 900);
        assert!(retort.efficiency_pct >= base_pres.efficiency_pct + 8);
        assert!(retort.emergent_name.contains("Curing Retort"));
        assert!(retort.target_workplaces.contains(&WorkplaceKind::WellPump));
    }

    #[test]
    fn fiber_is_physically_viable_for_preservation_and_rope_hoist() {
        let pres = evaluate_blueprint(&[Coupler::Preservation {
            agent: MaterialKind::Fiber,
        }]);
        assert!(pres.viable, "Fiber Preservation should be viable: {:?}", pres.failure_reason);
        assert_eq!(pres.domain, TechDomain::Preservation);
        assert!(pres.emergent_name.contains("Fiber"));

        let hoist = evaluate_blueprint(&[Coupler::RollingContact {
            mat: MaterialKind::Fiber,
        }]);
        assert!(hoist.viable, "Fiber RollingContact rope-and-pulley hoist should be viable: {:?}", hoist.failure_reason);
        assert_eq!(hoist.domain, TechDomain::Hauling);
        assert!(hoist.emergent_name.contains("Rope-and-Pulley Hoist"));

        let oil_wheel = evaluate_blueprint(&[Coupler::RollingContact {
            mat: MaterialKind::CrudeOil,
        }]);
        assert!(!oil_wheel.viable, "CrudeOil must remain rejected for RollingContact");
    }
}
