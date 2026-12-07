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
                if mat.props().hardness < 180 {
                    return rejected_eval(
                        format!(
                            "Rolling contact material {} hardness ({}) too low for axle load",
                            mat.label(),
                            mat.props().hardness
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
                    MaterialKind::Salt | MaterialKind::SilicaGlass | MaterialKind::Clay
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

    // 3. Compute emergent rolling factor, mechanical wattage, and electrical grid wattage
    let rolling_factor_x10: u16 = if let Some(rm) = rolling_mat {
        let p = rm.props();
        10u16.saturating_add((p.hardness.saturating_add(p.workability)) / 60)
    } else {
        10
    };

    let mut power_watts: u32 = if let Some(cc) = combustion_chamber {
        let seal_bonus = (cc.props().pressure_seal.saturating_sub(700) as u32) * 6;
        (5200 + seal_bonus).min(6800)
    } else if let (Some((fuel, vessel)), Some(sc)) = (heat_vessel, steam_chamber) {
        let fuel_term = ((fuel.props().energy_density as u32) * 14) / 10;
        let seal_term = (sc.props().pressure_seal.saturating_sub(550) as u32) * 2;
        let vessel_term = (vessel.props().melt_temp.saturating_sub(500) as u32) / 2;
        (2400 + fuel_term + seal_term + vessel_term).clamp(2800, 4500)
    } else if let Some(hc) = hydro_chamber {
        1100 + (hc.props().hardness as u32) / 2
    } else if let Some(mc) = motor_coil {
        1600 + (mc.props().conductivity as u32) * 2
    } else if let Some(rm) = rolling_mat {
        let p = rm.props();
        (280 + (p.hardness as u32 + p.workability as u32) / 5).clamp(300, 620)
    } else if let Some((fuel, _)) = kiln {
        1400 + (fuel.props().energy_density as u32)
    } else if let Some((fuel, _)) = refine {
        1500 + (fuel.props().energy_density as u32)
    } else if let Some(pm) = pipe_mat {
        450 + (pm.props().pressure_seal as u32) / 2
    } else if let Some(em) = edge_mat {
        220 + (em.props().hardness as u32) / 3
    } else if let Some((fuel, _)) = heat_vessel {
        900 + (fuel.props().energy_density as u32)
    } else {
        180
    };

    if rolling_mat.is_some()
        && (combustion_chamber.is_some() || steam_chamber.is_some() || hydro_chamber.is_some())
    {
        power_watts = power_watts.saturating_add(power_watts / 10);
    }

    let grid_watts: u32 = if let Some((coil, _core)) = dynamo {
        let gw = ((power_watts as u64) * (coil.props().conductivity as u64)) / 1100;
        (gw as u32).max(120)
    } else {
        0
    };

    // 4. Classify domain, emergent name, minted craft skill, efficiency, and target workplaces
    if let Some((coil, core)) = dynamo {
        let prefix = if combustion_chamber.is_some() {
            "Combustion-Electric"
        } else if steam_chamber.is_some() {
            "Steam-Electric"
        } else if hydro_chamber.is_some() {
            "Hydro-Electric"
        } else {
            "Mechanical"
        };
        let eff = ((coil.props().conductivity as u32 * 55 + core.props().density as u32 * 30) / 1000
            + 20)
            .clamp(45, 96) as u8;
        let rel = ((core.props().tensile as u32 + coil.props().workability as u32) / 22 + 30)
            .clamp(55, 97) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ElectricalGrid,
            emergent_name: format!("{prefix} {} Dynamo", coil.label()),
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
            target_workplaces: vec![
                WorkplaceKind::Workshop,
                WorkplaceKind::Foundry,
                WorkplaceKind::Sawmill,
                WorkplaceKind::WellPump,
            ],
        };
    }

    if let Some(coil) = motor_coil {
        let eff = ((coil.props().conductivity as u32 * 70) / 1000 + 28).clamp(48, 95) as u8;
        let rel = ((coil.props().workability as u32 + coil.props().tensile as u32) / 20 + 26)
            .clamp(55, 96) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ElectricalGrid,
            emergent_name: format!("{} Electric Motor", coil.label()),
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
            target_workplaces: vec![
                WorkplaceKind::WellPump,
                WorkplaceKind::Sawmill,
                WorkplaceKind::Workshop,
                WorkplaceKind::MineShaft,
            ],
        };
    }

    if let Some(cc) = combustion_chamber {
        let name = if rolling_mat.is_some() {
            format!("{} Combustion Freight Tractor", cc.label())
        } else {
            format!("{} Internal Combustion Engine", cc.label())
        };
        let eff = ((cc.props().pressure_seal as u32 * 65) / 1000 + 26).clamp(55, 94) as u8;
        let rel = ((cc.props().tensile as u32 + cc.props().melt_temp as u32) / 24 + 18)
            .clamp(52, 95) as u8;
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
            target_workplaces: vec![
                WorkplaceKind::OilDerrick,
                WorkplaceKind::MineShaft,
                WorkplaceKind::Sawmill,
                WorkplaceKind::Foundry,
            ],
        };
    }

    if let (Some((fuel, vessel)), Some(sc)) = (heat_vessel, steam_chamber) {
        let name = if rolling_mat.is_some() {
            format!("{}-Fired Steam Tractor", fuel.label())
        } else {
            format!("{}-Fired {} Steam Piston", fuel.label(), sc.label())
        };
        let eff = ((sc.props().pressure_seal as u32 * 50 + fuel.props().energy_density as u32 * 30)
            / 1000
            + 20)
            .clamp(50, 92) as u8;
        let rel = ((vessel.props().melt_temp as u32 + sc.props().tensile as u32) / 22 + 16)
            .clamp(52, 95) as u8;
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
            target_workplaces: vec![
                WorkplaceKind::MineShaft,
                WorkplaceKind::Foundry,
                WorkplaceKind::WellPump,
                WorkplaceKind::Sawmill,
            ],
        };
    }

    if let Some(hc) = hydro_chamber {
        let eff = ((hc.props().workability as u32 + hc.props().hardness as u32) / 22 + 34)
            .clamp(52, 90) as u8;
        let rel = ((hc.props().tensile as u32 + hc.props().hardness as u32) / 18 + 38)
            .clamp(58, 96) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::HydroMechanical,
            emergent_name: format!("{} River Watermill", hc.label()),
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
            target_workplaces: vec![
                WorkplaceKind::Bakery,
                WorkplaceKind::Sawmill,
                WorkplaceKind::WellPump,
            ],
        };
    }

    if let Some(rm) = rolling_mat {
        let p = rm.props();
        let eff = ((p.hardness as u32 + p.workability as u32) / 20 + 28).clamp(50, 94) as u8;
        let rel = ((p.tensile as u32 + p.hardness as u32) / 18 + 34).clamp(55, 96) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Hauling,
            emergent_name: format!("{} Freight Cart", rm.label()),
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
            target_workplaces: vec![
                WorkplaceKind::Bazaar,
                WorkplaceKind::QuarryPit,
                WorkplaceKind::MineShaft,
                WorkplaceKind::Sawmill,
            ],
        };
    }

    if let Some((fuel, ore)) = kiln {
        let eff = ((fuel.props().energy_density as u32 * 55 + ore.props().density as u32 * 25)
            / 1000
            + 24)
            .clamp(50, 93) as u8;
        let rel = ((ore.props().melt_temp as u32) / 14 + 32).clamp(55, 92) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::ThermalSmelting,
            emergent_name: format!("{}-Fired {} Blast Furnace", fuel.label(), ore.label()),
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
            target_workplaces: vec![WorkplaceKind::Foundry, WorkplaceKind::Kiln],
        };
    }

    if let Some((fuel, input)) = refine {
        let eff = ((fuel.props().energy_density as u32 * 60) / 1000 + 30).clamp(50, 92) as u8;
        let rel = 74;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Refining,
            emergent_name: format!("{} Fractional Refinery", input.label()),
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
            target_workplaces: vec![
                WorkplaceKind::OilDerrick,
                WorkplaceKind::Apothecary,
                WorkplaceKind::Kiln,
            ],
        };
    }

    if let Some(pm) = pipe_mat {
        let eff = ((pm.props().pressure_seal as u32 * 70) / 1000 + 25).clamp(50, 95) as u8;
        let rel = ((pm.props().hardness as u32 + pm.props().pressure_seal as u32) / 22 + 24)
            .clamp(55, 96) as u8;
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::FluidConduit,
            emergent_name: format!("{} Pressure Conduit", pm.label()),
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
            target_workplaces: vec![
                WorkplaceKind::WellPump,
                WorkplaceKind::FarmPlot,
                WorkplaceKind::OilDerrick,
            ],
        };
    }

    if let Some(em) = edge_mat {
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

    if let Some(agent) = preservation {
        return TechPhysicsEval {
            viable: true,
            failure_reason: None,
            domain: TechDomain::Preservation,
            emergent_name: format!("{} Curing Vault", agent.label()),
            skill_code: "preservation_craft".to_string(),
            skill_name: "Preservation Craft".to_string(),
            skill_title_noun: "Curer".to_string(),
            primary_aptitude: APT_ATTUNEMENT,
            power_watts,
            grid_watts: 0,
            efficiency_pct: 78,
            reliability_pct: 88,
            rolling_factor_x10,
            required_materials,
            target_workplaces: vec![
                WorkplaceKind::Bakery,
                WorkplaceKind::Apothecary,
                WorkplaceKind::FarmPlot,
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
