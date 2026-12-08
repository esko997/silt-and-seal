use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn push_workplace_log(wp: &mut Workplace, entry: String) {
    wp.recent_log.push(entry);
    if wp.recent_log.len() > 4 {
        let excess = wp.recent_log.len() - 4;
        wp.recent_log.drain(0..excess);
    }
}

fn deposit_to_material(kind: u8) -> Option<MaterialKind> {
    match kind {
        DEPOSIT_LIMESTONE => Some(MaterialKind::Stone),
        DEPOSIT_CLAY => Some(MaterialKind::Clay),
        DEPOSIT_IRON_ORE => Some(MaterialKind::Iron),
        DEPOSIT_COPPER_ORE => Some(MaterialKind::Copper),
        DEPOSIT_COAL_SEAM => Some(MaterialKind::Coal),
        DEPOSIT_CRUDE_OIL_SEEP => Some(MaterialKind::CrudeOil),
        DEPOSIT_BRINE_SALT => Some(MaterialKind::Salt),
        DEPOSIT_SILICA_SAND => Some(MaterialKind::SilicaGlass),
        DEPOSIT_ANCIENT_SALVAGE => Some(MaterialKind::SalvageAlloy),
        _ => None,
    }
}

/// Inspect strictly local seams (within 44 tiles), nearby biomes/vegetation, herds, and workplaces
/// for a single settlement without cross-corridor trade.
fn raw_local_materials(world: &WorldState, rid: RegionId) -> BTreeSet<MaterialKind> {
    let mut mats = BTreeSet::new();

    if let Some(anchor) = world.worldmap.settlement_anchor(rid) {
        let ax = anchor.x as i32;
        let ay = anchor.y as i32;

        // 1. Geological resource seams strictly within 44 tiles (enforces corner scarcity!)
        for seam in &world.worldmap.seams {
            let dx = seam.x as i32 - ax;
            let dy = seam.y as i32 - ay;
            if dx * dx + dy * dy <= 44 * 44 {
                if let Some(m) = deposit_to_material(seam.kind) {
                    mats.insert(m);
                }
            }
        }

        // 2. Sample nearby biomes, vegetation, and tile deposits within radius 22 (step 2)
        if world.worldmap.is_initialized() {
            let max_x = world.worldmap.width.saturating_sub(1) as i32;
            let max_y = world.worldmap.height.saturating_sub(1) as i32;
            let x0 = (ax - 22).clamp(0, max_x);
            let x1 = (ax + 22).clamp(0, max_x);
            let y0 = (ay - 22).clamp(0, max_y);
            let y1 = (ay + 22).clamp(0, max_y);

            let mut ty = y0;
            while ty <= y1 {
                let mut tx = x0;
                while tx <= x1 {
                    let ux = tx as u16;
                    let uy = ty as u16;
                    match world.worldmap.get_biome(ux, uy) {
                        BIOME_HARDWOOD_FOREST => {
                            mats.insert(MaterialKind::Wood);
                        }
                        BIOME_HIGHLAND_STONE => {
                            mats.insert(MaterialKind::Stone);
                        }
                        BIOME_ALLUVIAL_PLAIN | BIOME_COASTAL_MARSH => {
                            mats.insert(MaterialKind::Clay);
                            mats.insert(MaterialKind::Fiber);
                        }
                        BIOME_ARID_OIL_BASIN => {
                            mats.insert(MaterialKind::Salt);
                            mats.insert(MaterialKind::SilicaGlass);
                        }
                        BIOME_ANCIENT_RUIN_FIELD => {
                            mats.insert(MaterialKind::SalvageAlloy);
                        }
                        _ => {}
                    }
                    match world.worldmap.get_vegetation(ux, uy) {
                        VEG_HARDWOOD_TIMBER => {
                            mats.insert(MaterialKind::Wood);
                        }
                        VEG_SALT_REED => {
                            mats.insert(MaterialKind::Salt);
                            mats.insert(MaterialKind::Fiber);
                        }
                        VEG_FIBER_HEMP => {
                            mats.insert(MaterialKind::Fiber);
                        }
                        _ => {}
                    }
                    if let Some(m) = deposit_to_material(world.worldmap.get_deposit_kind(ux, uy)) {
                        mats.insert(m);
                    }
                    tx += 2;
                }
                ty += 2;
            }
        }

        // 3. Nearby livestock herds provide Leather
        for hd in &world.worldmap.herds {
            let dx = hd.x as i32 - ax;
            let dy = hd.y as i32 - ay;
            if dx * dx + dy * dy <= 36 * 36 {
                mats.insert(MaterialKind::Leather);
                break;
            }
        }
    }

    // 4. Local non-ore workplaces provide access to renewable/quarried local materials.
    //    Strategic ores (Iron, Copper, Coal) MUST come from real seams within 44 tiles or trade!
    for wp in &world.workplaces {
        if wp.region_id != rid {
            continue;
        }
        match wp.kind {
            WorkplaceKind::Sawmill | WorkplaceKind::Workshop => {
                mats.insert(MaterialKind::Wood);
            }
            WorkplaceKind::QuarryPit => {
                mats.insert(MaterialKind::Stone);
            }
            WorkplaceKind::Kiln => {
                mats.insert(MaterialKind::Clay);
            }
            WorkplaceKind::OilDerrick => {
                mats.insert(MaterialKind::CrudeOil);
            }
            WorkplaceKind::PasturePen => {
                mats.insert(MaterialKind::Leather);
            }
            WorkplaceKind::FarmPlot => {
                mats.insert(MaterialKind::Fiber);
            }
            _ => {}
        }
    }

    mats
}

/// Physical warehouse units available in `inv` for a given `MaterialKind`.
pub fn material_physical_stock(inv: &RegionInventory, m: MaterialKind) -> u32 {
    match m {
        MaterialKind::Wood => inv.get(CommodityKind::Timber),
        MaterialKind::Stone => inv.get(CommodityKind::Stone),
        MaterialKind::Clay => inv
            .get(CommodityKind::Clay)
            .saturating_add(inv.get(CommodityKind::ClayBrick)),
        MaterialKind::Fiber => inv.get(CommodityKind::Grain),
        MaterialKind::Leather => inv.get(CommodityKind::Livestock),
        MaterialKind::Salt => inv.get(CommodityKind::Salt),
        MaterialKind::SilicaGlass => inv.get(CommodityKind::Stone),
        MaterialKind::Copper => inv
            .get(CommodityKind::CopperOre)
            .saturating_add(inv.get(CommodityKind::CopperWire)),
        MaterialKind::Iron => inv
            .get(CommodityKind::IronOre)
            .saturating_add(inv.get(CommodityKind::IronIngot)),
        MaterialKind::Coal => inv.get(CommodityKind::Coal),
        MaterialKind::CrudeOil => inv
            .get(CommodityKind::CrudeOil)
            .saturating_add(inv.get(CommodityKind::RefinedFuel)),
        MaterialKind::SalvageAlloy => inv.get(CommodityKind::SalvageAlloy),
    }
}

/// Physically deduct up to `4` units of each required material from `world.region_inventories[rid]`,
/// recording the real physical sink in both `inv.consumed_total` and `world.global_conservation.sunk_consumed`.
fn consume_blueprint_materials(
    world: &mut WorldState,
    rid: RegionId,
    required: &[MaterialKind],
) {
    if world.region_inventories.is_empty() {
        return;
    }
    let inv = world.region_inventories.entry(rid).or_default();
    let mut total_sunk: u64 = 0;
    for &m in required {
        let sources: &[CommodityKind] = match m {
            MaterialKind::Wood => &[CommodityKind::Timber],
            MaterialKind::Stone | MaterialKind::SilicaGlass => &[CommodityKind::Stone],
            MaterialKind::Clay => &[CommodityKind::ClayBrick, CommodityKind::Clay],
            MaterialKind::Fiber => &[CommodityKind::Grain],
            MaterialKind::Leather => &[CommodityKind::Livestock],
            MaterialKind::Salt => &[CommodityKind::Salt],
            MaterialKind::Copper => &[CommodityKind::CopperWire, CommodityKind::CopperOre],
            MaterialKind::Iron => &[CommodityKind::IronIngot, CommodityKind::IronOre],
            MaterialKind::Coal => &[CommodityKind::Coal],
            MaterialKind::CrudeOil => &[CommodityKind::RefinedFuel, CommodityKind::CrudeOil],
            MaterialKind::SalvageAlloy => &[CommodityKind::SalvageAlloy],
        };
        let mut rem = 4u32;
        for &c in sources {
            if rem == 0 {
                break;
            }
            let taken = inv.take_up_to(c, rem);
            rem -= taken;
            total_sunk = total_sunk.saturating_add(taken as u64);
        }
    }
    if total_sunk > 0 {
        inv.consumed_total = inv.consumed_total.saturating_add(total_sunk);
        world.global_conservation.sunk_consumed = world
            .global_conservation
            .sunk_consumed
            .saturating_add(total_sunk);
    }
}

/// Inspect ACTUAL physical stock in `world.region_inventories[rid]` (`>= 3` units per material).
/// Falls back to seam/corridor proximity ONLY when `world.region_inventories` is empty
/// (backwards compatibility for legacy snapshots).
pub fn local_available_materials(world: &WorldState, rid: RegionId) -> BTreeSet<MaterialKind> {
    if !world.region_inventories.is_empty() {
        let mut mats = BTreeSet::new();
        if let Some(inv) = world.region_inventories.get(&rid) {
            for &m in MaterialKind::all() {
                if material_physical_stock(inv, m) >= 3 {
                    mats.insert(m);
                }
            }
        }
        return mats;
    }

    let mut mats = raw_local_materials(world, rid);
    let my_owner = world.graph.region_controller.get(&rid).copied().flatten();

    // BFS across built_corridors through owned or contacted-actor regions
    if !world.built_corridors.is_empty() {
        let mut visited: BTreeSet<RegionId> = BTreeSet::new();
        let mut queue: VecDeque<RegionId> = VecDeque::new();
        visited.insert(rid);
        queue.push_back(rid);

        while let Some(cur) = queue.pop_front() {
            for &(a, b) in &world.built_corridors {
                if a != cur || visited.contains(&b) {
                    continue;
                }
                let other_owner = world.graph.region_controller.get(&b).copied().flatten();
                let allowed = match (my_owner, other_owner) {
                    (Some(me), Some(other)) => me == other || world.actor_knows_actor(me, other),
                    (Some(me), None) => world.actor_knows_region(me, b),
                    (None, _) => false,
                };
                if allowed {
                    visited.insert(b);
                    for m in raw_local_materials(world, b) {
                        mats.insert(m);
                    }
                    queue.push_back(b);
                }
            }
        }
    }

    // Active trade caravans belonging to this realm or a contacted partner also share destination materials
    if let Some(me) = my_owner {
        for car in world.graph.caravans.values() {
            if !car.active {
                continue;
            }
            let dest_rid = world.graph.sites.get(&car.dest_site_id).map(|s| s.region_id);
            let cur_rid = car.location.current_region();
            let touches_me = cur_rid == rid || dest_rid == Some(rid);
            if !touches_me {
                continue;
            }
            if car.owner_actor_id == me || world.actor_knows_actor(me, car.owner_actor_id) {
                for partner_rid in [Some(cur_rid), dest_rid].into_iter().flatten() {
                    if partner_rid != rid {
                        let p_owner = world.graph.region_controller.get(&partner_rid).copied().flatten();
                        let ok = p_owner
                            .map(|po| po == me || world.actor_knows_actor(me, po))
                            .unwrap_or(false);
                        if ok {
                            for m in raw_local_materials(world, partner_rid) {
                                mats.insert(m);
                            }
                        }
                    }
                }
            }
        }
    }

    mats
}

/// Highest practiced level of `skill_code` among alive citizens currently living in `rid`.
pub fn max_local_skill(world: &WorldState, rid: RegionId, skill_code: &str) -> u8 {
    let Some(def) = world.skill_registry.find_by_code(skill_code) else {
        return 0;
    };
    let sid = def.id;
    world
        .people
        .iter()
        .filter(|p| p.alive && p.region_id == rid)
        .map(|p| p.skill_level(sid))
        .max()
        .unwrap_or(0)
}

/// Enforce real material access (local + corridor-traded) and practiced citizen craft mastery
/// prerequisites before a blueprint can be prototyped or organically invented.
pub fn check_mastery_prerequisites(
    world: &WorldState,
    rid: RegionId,
    eval: &TechPhysicsEval,
) -> Result<(), String> {
    check_mastery_prerequisites_with_bonus(world, rid, eval, 0)
}

/// Same as `check_mastery_prerequisites`, raising each required local craft mastery threshold
/// by `extra_mastery` (clamped to `<= 90`) for high-tier monopoly friction.
pub fn check_mastery_prerequisites_with_bonus(
    world: &WorldState,
    rid: RegionId,
    eval: &TechPhysicsEval,
    extra_mastery: u8,
) -> Result<(), String> {
    let mats = local_available_materials(world, rid);
    let rname = world
        .graph
        .regions
        .get(&rid)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| rid.to_string());

    // 1. Every material referenced by the coupler graph must have physical stock in warehouse
    for &m in &eval.required_materials {
        if !mats.contains(&m) {
            return Err(format!(
                "Requires physical {} stock in warehouse for {rname} (mine locally or import via trade corridor)",
                m.label()
            ));
        }
    }

    // 2. Domain-specific strategic resources & practiced citizen skill mastery gates
    match eval.domain {
        TechDomain::Hauling
        | TechDomain::Toolcraft
        | TechDomain::Preservation
        | TechDomain::HydroMechanical => {
            let req = 30u8.saturating_add(extra_mastery).min(90);
            let carp = max_local_skill(world, rid, "wood_carpentry");
            let quar = max_local_skill(world, rid, "stone_quarrying");
            let farm = max_local_skill(world, rid, "grain_farming");
            let best = carp.max(quar).max(farm);
            if best < req {
                return Err(format!(
                    "Requires base craft mastery (Wood Carpentry, Stone Quarrying, or Grain Farming) >= {req} in {rname} (current max: {best})"
                ));
            }
        }
        TechDomain::ThermalSmelting | TechDomain::FluidConduit | TechDomain::SteamPower => {
            if eval.domain == TechDomain::SteamPower {
                if !mats.contains(&MaterialKind::Iron) {
                    return Err(format!(
                        "Requires physical Iron stock in warehouse for {rname} (mine locally or import via trade corridor)"
                    ));
                }
                if !mats.contains(&MaterialKind::Coal) {
                    return Err(format!(
                        "Requires physical Coal stock in warehouse for {rname} (mine locally or import via trade corridor)"
                    ));
                }
            }
            let req_smelt = 52u8.saturating_add(extra_mastery).min(90);
            let req_kiln = 45u8.saturating_add(extra_mastery).min(90);
            let smelt = max_local_skill(world, rid, "metal_smelting");
            let kiln = max_local_skill(world, rid, "kiln_firing");
            if smelt < req_smelt {
                return Err(format!(
                    "Requires Metal Smelting mastery >= {req_smelt} in {rname} (current max: {smelt})"
                ));
            }
            if kiln < req_kiln {
                return Err(format!(
                    "Requires Kiln Firing mastery >= {req_kiln} in {rname} (current max: {kiln})"
                ));
            }
        }
        TechDomain::ElectricalGrid => {
            if !mats.contains(&MaterialKind::Copper) {
                return Err(format!(
                    "Requires physical Copper stock in warehouse for {rname} (mine locally or import via trade corridor)"
                ));
            }
            let req_mill = 45u8.saturating_add(extra_mastery).min(90);
            let req_boil = 50u8.saturating_add(extra_mastery).min(90);
            let req_smelt = 58u8.saturating_add(extra_mastery).min(90);
            let mill = max_local_skill(world, rid, "millwrighting");
            let boil = max_local_skill(world, rid, "boiler_fitting");
            let smelt = max_local_skill(world, rid, "metal_smelting");
            if mill < req_mill && boil < req_boil && smelt < req_smelt {
                return Err(format!(
                    "Requires Millwrighting >= {req_mill}, Boiler-Fitting >= {req_boil}, or Metal Smelting >= {req_smelt} in {rname} (current: mill={mill}, boiler={boil}, smelt={smelt})"
                ));
            }
        }
        TechDomain::Refining => {
            if !mats.contains(&MaterialKind::CrudeOil) {
                return Err(format!(
                    "Requires physical Crude Oil stock in warehouse for {rname} (mine locally or import via trade corridor)"
                ));
            }
            let req_oil = 48u8.saturating_add(extra_mastery).min(90);
            let oil = max_local_skill(world, rid, "oil_extraction");
            if oil < req_oil {
                return Err(format!(
                    "Requires Oil Extraction mastery >= {req_oil} in {rname} (current max: {oil})"
                ));
            }
        }
        TechDomain::InternalCombustion => {
            if !mats.contains(&MaterialKind::CrudeOil) {
                return Err(format!(
                    "Requires physical Crude Oil stock in warehouse for {rname} (mine locally or import via trade corridor)"
                ));
            }
            if !mats.contains(&MaterialKind::Iron) && !mats.contains(&MaterialKind::SalvageAlloy) {
                return Err(format!(
                    "Requires physical Iron or Salvage Alloy stock in warehouse for {rname} (mine locally or import via trade corridor)"
                ));
            }
            let req_refn = 50u8.saturating_add(extra_mastery).min(90);
            let req_smelt = 62u8.saturating_add(extra_mastery).min(90);
            let refn = max_local_skill(world, rid, "fractional_refining");
            let smelt = max_local_skill(world, rid, "metal_smelting");
            if refn < req_refn {
                return Err(format!(
                    "Requires Fractional Refining mastery >= {req_refn} in {rname} (current max: {refn})"
                ));
            }
            if smelt < req_smelt {
                return Err(format!(
                    "Requires Metal Smelting mastery >= {req_smelt} in {rname} (current max: {smelt})"
                ));
            }
        }
    }

    Ok(())
}

fn is_high_tier_domain(domain: TechDomain) -> bool {
    matches!(
        domain,
        TechDomain::SteamPower
            | TechDomain::ElectricalGrid
            | TechDomain::InternalCombustion
            | TechDomain::Refining
    )
}

/// True when any `BIOME_RIVER_WATER` tile lies within 18 tiles of the settlement anchor.
pub fn has_river_access(world: &WorldState, rid: RegionId) -> bool {
    if !world.worldmap.is_initialized() {
        return false;
    }
    let Some(anchor) = world.worldmap.settlement_anchor(rid) else {
        return false;
    };
    let ax = anchor.x as i32;
    let ay = anchor.y as i32;
    let max_x = world.worldmap.width.saturating_sub(1) as i32;
    let max_y = world.worldmap.height.saturating_sub(1) as i32;
    let x0 = (ax - 18).clamp(0, max_x);
    let x1 = (ax + 18).clamp(0, max_x);
    let y0 = (ay - 18).clamp(0, max_y);
    let y1 = (ay + 18).clamp(0, max_y);

    for ty in y0..=y1 {
        for tx in x0..=x1 {
            if world.worldmap.get_biome(tx as u16, ty as u16) == BIOME_RIVER_WATER {
                return true;
            }
        }
    }
    false
}

/// Real topographic hydro head multiplier derived from elevation drop within radius 18 (step 2)
/// around `rid`'s settlement anchor (`0.85x` flat deltas up to `1.40x` steep highland river gorges).
pub fn local_hydro_head_multiplier(world: &WorldState, rid: RegionId) -> f64 {
    if !world.worldmap.is_initialized() {
        return 1.0;
    }
    let Some(anchor) = world.worldmap.settlement_anchor(rid) else {
        return 1.0;
    };
    let ax = anchor.x as i32;
    let ay = anchor.y as i32;
    let max_x = world.worldmap.width.saturating_sub(1) as i32;
    let max_y = world.worldmap.height.saturating_sub(1) as i32;
    let x0 = (ax - 18).clamp(0, max_x);
    let x1 = (ax + 18).clamp(0, max_x);
    let y0 = (ay - 18).clamp(0, max_y);
    let y1 = (ay + 18).clamp(0, max_y);

    let mut max_elev: u8 = 0;
    let mut min_elev: u8 = u8::MAX;
    let mut min_river_elev: Option<u8> = None;

    let mut ty = y0;
    while ty <= y1 {
        let mut tx = x0;
        while tx <= x1 {
            let ux = tx as u16;
            let uy = ty as u16;
            let e = world.worldmap.get_elevation(ux, uy);
            if e > max_elev {
                max_elev = e;
            }
            if e < min_elev {
                min_elev = e;
            }
            if world.worldmap.get_biome(ux, uy) == BIOME_RIVER_WATER {
                min_river_elev = Some(min_river_elev.map_or(e, |prev| prev.min(e)));
            }
            tx += 2;
        }
        ty += 2;
    }

    if min_elev == u8::MAX {
        return 1.0;
    }
    let min_river_or_low_elev = min_river_elev.unwrap_or(min_elev);
    let drop = max_elev.saturating_sub(min_river_or_low_elev);
    (0.85 + (drop as f64 / 150.0) * 0.55).clamp(0.85, 1.40)
}

fn is_hydro_driven_blueprint(domain: TechDomain, couplers: &[Coupler]) -> bool {
    if domain == TechDomain::HydroMechanical {
        return true;
    }
    if domain != TechDomain::ElectricalGrid {
        return false;
    }
    let mut has_water_torque = false;
    let mut has_dynamo = false;
    let mut has_thermal_or_fuel = false;
    for c in couplers {
        match c {
            Coupler::PressureToTorque { fluid, .. } => {
                let fl = fluid.trim().to_ascii_lowercase();
                if matches!(fl.as_str(), "water" | "river" | "hydro") {
                    has_water_torque = true;
                } else {
                    has_thermal_or_fuel = true;
                }
            }
            Coupler::TorqueToCurrent { .. } => {
                has_dynamo = true;
            }
            Coupler::HeatVessel { .. } | Coupler::DistillRefine { .. } => {
                has_thermal_or_fuel = true;
            }
            _ => {}
        }
    }
    has_water_torque && has_dynamo && !has_thermal_or_fuel
}

fn scale_hydro_watts(
    world: &WorldState,
    rid: RegionId,
    domain: TechDomain,
    couplers: &[Coupler],
    power_watts: u32,
    grid_watts: u32,
) -> (u32, u32) {
    if !is_hydro_driven_blueprint(domain, couplers) {
        return (power_watts, grid_watts);
    }
    let mult = local_hydro_head_multiplier(world, rid);
    let scaled_power = if power_watts > 0 {
        ((power_watts as f64) * mult).round().max(1.0) as u32
    } else {
        0
    };
    let scaled_grid = if grid_watts > 0 {
        ((grid_watts as f64) * mult).round().max(1.0) as u32
    } else {
        0
    };
    (scaled_power, scaled_grid)
}

fn is_stampable_tile(map: &ContiguousWorldMap, x: u16, y: u16) -> bool {
    if x < 2 || y < 2 || x + 2 >= map.width || y + 2 >= map.height {
        return false;
    }
    if map.get_biome(x, y) == BIOME_RIVER_WATER {
        return false;
    }
    matches!(map.get_structure(x, y), STRUCT_NONE | STRUCT_DIRT_PATH)
}

fn adjacent_to_river(map: &ContiguousWorldMap, x: u16, y: u16) -> bool {
    for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        if nx >= 0 && ny >= 0 && (nx as u16) < map.width && (ny as u16) < map.height {
            if map.get_biome(nx as u16, ny as u16) == BIOME_RIVER_WATER {
                return true;
            }
        }
    }
    false
}

fn find_clear_stamp_tile(
    map: &ContiguousWorldMap,
    ax: u16,
    ay: u16,
    prefer_river: bool,
) -> Option<(u16, u16)> {
    if !map.is_initialized() {
        return None;
    }
    if prefer_river {
        for radius in 2..=14i32 {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs() != radius && dy.abs() != radius {
                        continue;
                    }
                    let tx = ax as i32 + dx;
                    let ty = ay as i32 + dy;
                    if tx >= 2 && ty >= 2 && (tx as u16) + 2 < map.width && (ty as u16) + 2 < map.height {
                        let ux = tx as u16;
                        let uy = ty as u16;
                        if is_stampable_tile(map, ux, uy) && adjacent_to_river(map, ux, uy) {
                            return Some((ux, uy));
                        }
                    }
                }
            }
        }
    }
    for radius in 2..=12i32 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs() != radius && dy.abs() != radius {
                    continue;
                }
                let tx = ax as i32 + dx;
                let ty = ay as i32 + dy;
                if tx >= 2 && ty >= 2 && (tx as u16) + 2 < map.width && (ty as u16) + 2 < map.height {
                    let ux = tx as u16;
                    let uy = ty as u16;
                    if is_stampable_tile(map, ux, uy) {
                        return Some((ux, uy));
                    }
                }
            }
        }
    }
    None
}

fn stamp_domain_structure(
    world: &mut WorldState,
    rid: RegionId,
    actor_id: Option<ActorId>,
    domain: TechDomain,
    grid_watts: u32,
) -> (u16, u16) {
    let (ax, ay) = world
        .worldmap
        .settlement_anchor(rid)
        .map(|a| (a.x, a.y))
        .unwrap_or((128, 128));

    let struct_code = if grid_watts > 0 {
        Some(STRUCT_DYNAMO)
    } else {
        match domain {
            TechDomain::Hauling => Some(STRUCT_CARTWRIGHT),
            TechDomain::SteamPower
            | TechDomain::InternalCombustion
            | TechDomain::ThermalSmelting
            | TechDomain::Refining => Some(STRUCT_BOILER_HOUSE),
            TechDomain::ElectricalGrid => Some(STRUCT_DYNAMO),
            _ => None,
        }
    };

    let Some(st) = struct_code else {
        return (ax, ay);
    };

    let prefer_river = matches!(domain, TechDomain::HydroMechanical | TechDomain::ElectricalGrid);
    if let Some((sx, sy)) = find_clear_stamp_tile(&world.worldmap, ax, ay, prefer_river) {
        world.worldmap.set_structure(sx, sy, st);
        world.worldmap.set_controller_region(sx, sy, rid.0 as u16);
        if let Some(aid) = actor_id {
            world.worldmap.set_owner_actor(sx, sy, aid.0 as u16);
        }
        (sx, sy)
    } else {
        (ax, ay)
    }
}

fn conductor_from_couplers(couplers: &[Coupler]) -> MaterialKind {
    for c in couplers {
        match *c {
            Coupler::TorqueToCurrent { coil_mat, .. } | Coupler::CurrentToTorque { coil_mat } => {
                return coil_mat;
            }
            _ => {}
        }
    }
    MaterialKind::Copper
}

fn recompute_grid_losses(grid: &mut PowerGridState) {
    let cond = grid.conductor_mat.props().conductivity as u64;
    let avg_dist: u64 = if grid.links.is_empty() {
        6
    } else {
        let sum: u64 = grid
            .links
            .iter()
            .map(|&(x0, y0, x1, y1)| {
                ((x0 as i32 - x1 as i32).abs() + (y0 as i32 - y1 as i32).abs()).max(4) as u64
            })
            .sum();
        (sum / (grid.links.len() as u64)).max(4)
    };
    let raw_loss = (grid.generated_watts as u64)
        .saturating_mul(avg_dist)
        .saturating_mul(1050u64.saturating_sub(cond))
        / 12000;
    let max_loss = (grid.generated_watts * 85) / 100;
    grid.line_loss_watts = if grid.generated_watts == 0 {
        0
    } else {
        (raw_loss as u32).max(1).min(max_loss)
    };
    let net_watts = grid.generated_watts.saturating_sub(grid.line_loss_watts);
    grid.powered_workplaces = grid.links.len() as u32;
    grid.consumed_watts = grid.powered_workplaces.saturating_mul(260).min(net_watts);
}

fn build_or_update_power_grid(
    world: &mut WorldState,
    rid: RegionId,
    actor_id: Option<ActorId>,
    conductor_mat: MaterialKind,
    added_watts: u32,
    dynamo_pos: (u16, u16),
) {
    // Select up to 4 local workplaces sorted deterministically by Manhattan distance from dynamo
    let mut local_wps: Vec<(u32, u32, u16, u16)> = world
        .workplaces
        .iter()
        .filter(|wp| wp.region_id == rid)
        .map(|wp| {
            let dist = ((wp.x as i32 - dynamo_pos.0 as i32).abs()
                + (wp.y as i32 - dynamo_pos.1 as i32).abs()) as u32;
            let prio: u32 = match wp.kind {
                WorkplaceKind::Workshop
                | WorkplaceKind::Foundry
                | WorkplaceKind::Sawmill
                | WorkplaceKind::WellPump => 0,
                WorkplaceKind::MineShaft | WorkplaceKind::Bakery | WorkplaceKind::Kiln => 1,
                _ => 2,
            };
            (prio, dist, wp.x, wp.y)
        })
        .collect();
    local_wps.sort();
    local_wps.truncate(4);

    let mut new_poles: Vec<(u16, u16)> = Vec::new();
    let mut new_links: Vec<(u16, u16, u16, u16)> = Vec::new();

    for &(_, _, wx, wy) in &local_wps {
        let link = (dynamo_pos.0, dynamo_pos.1, wx, wy);
        new_links.push(link);

        // Stamp power poles along the line from dynamo to workplace on clear dry tiles
        let dx = wx as i32 - dynamo_pos.0 as i32;
        let dy = wy as i32 - dynamo_pos.1 as i32;
        let steps = dx.abs().max(dy.abs()).max(1);
        let stride = if steps >= 6 { 3 } else { 2 };
        let mut s = 1;
        while s < steps {
            if s % stride == 0 || steps <= 3 {
                let px = (dynamo_pos.0 as i32 + (dx * s) / steps) as u16;
                let py = (dynamo_pos.1 as i32 + (dy * s) / steps) as u16;
                if is_stampable_tile(&world.worldmap, px, py) {
                    world.worldmap.set_structure(px, py, STRUCT_POWER_POLE);
                    world.worldmap.set_controller_region(px, py, rid.0 as u16);
                    if let Some(aid) = actor_id {
                        world.worldmap.set_owner_actor(px, py, aid.0 as u16);
                    }
                    new_poles.push((px, py));
                }
            }
            s += 1;
        }
    }

    // Ensure at least one pole is stamped near the dynamo if the line ran over paved streets
    if new_poles.is_empty() {
        if let Some((px, py)) = find_clear_stamp_tile(&world.worldmap, dynamo_pos.0, dynamo_pos.1, false) {
            world.worldmap.set_structure(px, py, STRUCT_POWER_POLE);
            world.worldmap.set_controller_region(px, py, rid.0 as u16);
            if let Some(aid) = actor_id {
                world.worldmap.set_owner_actor(px, py, aid.0 as u16);
            }
            new_poles.push((px, py));
        }
    }

    let grid = world.power_grids.entry(rid).or_insert_with(|| PowerGridState {
        region_id: rid,
        conductor_mat,
        generated_watts: 0,
        consumed_watts: 0,
        line_loss_watts: 0,
        powered_workplaces: 0,
        pole_tiles: Vec::new(),
        links: Vec::new(),
    });

    if conductor_mat.props().conductivity > grid.conductor_mat.props().conductivity {
        grid.conductor_mat = conductor_mat;
    }
    grid.generated_watts = grid.generated_watts.saturating_add(added_watts);
    for p in new_poles {
        if !grid.pole_tiles.contains(&p) {
            grid.pole_tiles.push(p);
        }
    }
    for l in new_links {
        if !grid.links.contains(&l) {
            grid.links.push(l);
        }
    }
    recompute_grid_losses(grid);
}

fn inscribe_blueprint_codex(
    world: &mut WorldState,
    bus: &mut EventBus,
    tick: u64,
    rid: RegionId,
    actor_id: Option<ActorId>,
    bp: &TechBlueprint,
) -> Option<u32> {
    let entry_id = format!("codex_tech_{}", bp.code);

    // Prefer an archive in this region, then any archive controlled by actor_id, then any archive
    let own_sites: BTreeSet<SiteId> = actor_id
        .map(|aid| world.graph.actor_sites(aid).into_iter().collect())
        .unwrap_or_default();

    let chosen_aid = world
        .graph
        .archives
        .values()
        .find(|a| {
            a.region_id == rid
                && (a.entries.contains_key(&entry_id)
                    || a.entries.len() < a.capacity_slots as usize)
        })
        .map(|a| a.id)
        .or_else(|| {
            world
                .graph
                .archives
                .values()
                .find(|a| {
                    own_sites.contains(&a.site_id)
                        && (a.entries.contains_key(&entry_id)
                            || a.entries.len() < a.capacity_slots as usize)
                })
                .map(|a| a.id)
        })
        .or_else(|| {
            world
                .graph
                .archives
                .values()
                .find(|a| {
                    a.entries.contains_key(&entry_id)
                        || a.entries.len() < a.capacity_slots as usize
                })
                .map(|a| a.id)
        })?;

    let coupler_desc: Vec<String> = bp.couplers.iter().map(|c| c.label()).collect();
    let body = format!(
        "BLUEPRINT #{id} [{code}]\nname: {name}\ndomain: {domain}\ninventor: {inv}\nskill: {skill}\npower_watts: {pw}\ngrid_watts: {gw}\nefficiency_pct: {eff}\nreliability_pct: {rel}\ncouplers: {couplers}",
        id = bp.id,
        code = bp.code,
        name = bp.name,
        domain = bp.domain.code(),
        inv = bp.inventor_name,
        skill = bp.minted_skill_name,
        pw = bp.power_watts,
        gw = bp.grid_watts,
        eff = bp.efficiency_pct,
        rel = bp.reliability_pct,
        couplers = coupler_desc.join(" -> "),
    );

    if let Some(arc) = world.graph.archives.get_mut(&chosen_aid) {
        let mut entry = ArchiveEntry {
            entry_id: entry_id.clone(),
            kind: EntryKind::CodexChip,
            tags: vec![
                "codex".to_string(),
                "tech".to_string(),
                bp.domain.code().to_string(),
            ],
            title: format!("Tech Blueprint: {}", bp.name),
            body,
            authored_tick: tick,
            last_recopied_tick: tick,
            clarity: 1.0,
            provenance: EntryProvenance::Authored,
            biography: Vec::new(),
        };
        entry.record_event(
            tick,
            actor_id,
            "inscribed",
            format!(
                "Tech blueprint #{} ({}) etched onto stealable Codex-Chip by {}",
                bp.id, bp.name, bp.inventor_name
            ),
        );
        arc.entries.insert(entry_id.clone(), entry);
    }

    bus.emit(
        tick,
        "tech_v2",
        EventKind::CodexInscribed,
        chosen_aid,
        vec![rid],
        serde_json::json!({
            "entry_id": entry_id,
            "blueprint_id": bp.id,
            "blueprint_name": bp.name,
            "domain": bp.domain.code(),
        }),
        ChronicleTier::Minor,
    );

    Some(chosen_aid.0 as u32)
}

fn inscribe_licensed_blueprint_codex(
    world: &mut WorldState,
    bus: &mut EventBus,
    tick: u64,
    dest_rid: RegionId,
    licensor: ActorId,
    licensee: ActorId,
    bp: &TechBlueprint,
) -> Option<u32> {
    let entry_id = format!("codex_tech_{}", bp.code);
    let own_sites: BTreeSet<SiteId> = world.graph.actor_sites(licensee).into_iter().collect();

    let chosen_aid = world
        .graph
        .archives
        .values()
        .find(|a| {
            a.region_id == dest_rid
                && own_sites.contains(&a.site_id)
                && (a.entries.contains_key(&entry_id)
                    || a.entries.len() < a.capacity_slots as usize)
        })
        .map(|a| a.id)
        .or_else(|| {
            world
                .graph
                .archives
                .values()
                .find(|a| {
                    own_sites.contains(&a.site_id)
                        && (a.entries.contains_key(&entry_id)
                            || a.entries.len() < a.capacity_slots as usize)
                })
                .map(|a| a.id)
        })?;

    let coupler_desc: Vec<String> = bp.couplers.iter().map(|c| c.label()).collect();
    let body = format!(
        "LICENSED BLUEPRINT #{id} [{code}]\nname: {name}\ndomain: {domain}\ninventor: {inv}\nlicensor: {licensor}\nskill: {skill}\npower_watts: {pw}\ngrid_watts: {gw}\nefficiency_pct: {eff}\nreliability_pct: {rel}\ncouplers: {couplers}",
        id = bp.id,
        code = bp.code,
        name = bp.name,
        domain = bp.domain.code(),
        inv = bp.inventor_name,
        skill = bp.minted_skill_name,
        pw = bp.power_watts,
        gw = bp.grid_watts,
        eff = bp.efficiency_pct,
        rel = bp.reliability_pct,
        couplers = coupler_desc.join(" -> "),
    );

    if let Some(arc) = world.graph.archives.get_mut(&chosen_aid) {
        let mut entry = ArchiveEntry {
            entry_id: entry_id.clone(),
            kind: EntryKind::CodexChip,
            tags: vec![
                "codex".to_string(),
                "tech".to_string(),
                "licensed".to_string(),
                bp.domain.code().to_string(),
            ],
            title: format!("Licensed Blueprint: {}", bp.name),
            body,
            authored_tick: tick,
            last_recopied_tick: tick,
            clarity: 1.0,
            provenance: EntryProvenance::ReceivedFrom(licensor),
            biography: Vec::new(),
        };
        entry.record_event(
            tick,
            Some(licensee),
            "licensed",
            format!(
                "Licensed blueprint #{} ({}) from {} onto Codex-Chip",
                bp.id, bp.name, licensor
            ),
        );
        arc.entries.insert(entry_id.clone(), entry);
    }

    bus.emit(
        tick,
        "tech_v2",
        EventKind::CodexInscribed,
        chosen_aid,
        vec![dest_rid, licensor, licensee],
        serde_json::json!({
            "entry_id": entry_id,
            "blueprint_id": bp.id,
            "blueprint_name": bp.name,
            "domain": bp.domain.code(),
            "licensed_from": licensor,
        }),
        ChronicleTier::Minor,
    );

    Some(chosen_aid.0 as u32)
}

fn upgrade_region_workplaces(
    world: &mut WorldState,
    tick: u64,
    rid: RegionId,
    bp_name: &str,
    power_watts: u32,
    target_kinds: &[WorkplaceKind],
    max_workplaces: usize,
) -> (u32, Vec<u32>) {
    let cap = max_workplaces.max(1);
    // Prefer matching kinds without active_tech_name yet, then any matching kind, then any workplace in rid
    let mut matched_indices: Vec<usize> = world
        .workplaces
        .iter()
        .enumerate()
        .filter(|(_, wp)| {
            wp.region_id == rid
                && target_kinds.contains(&wp.kind)
                && wp.active_tech_name.is_none()
        })
        .map(|(i, _)| i)
        .collect();

    if matched_indices.len() < cap {
        for (i, wp) in world.workplaces.iter().enumerate() {
            if wp.region_id == rid
                && target_kinds.contains(&wp.kind)
                && !matched_indices.contains(&i)
            {
                matched_indices.push(i);
                if matched_indices.len() >= cap {
                    break;
                }
            }
        }
    }
    if matched_indices.is_empty() {
        if let Some((i, _)) = world
            .workplaces
            .iter()
            .enumerate()
            .find(|(_, wp)| wp.region_id == rid)
        {
            matched_indices.push(i);
        }
    }
    matched_indices.truncate(cap);

    let mut worker_ids: Vec<u32> = Vec::new();
    let legacy_no_inv = world.region_inventories.is_empty();
    for &idx in &matched_indices {
        let wp = &mut world.workplaces[idx];
        wp.active_tech_name = Some(bp_name.to_string());
        if legacy_no_inv {
            wp.output_stock = wp.output_stock.saturating_add(4).min(200);
        }
        wp.wage_offer = wp.wage_offer.saturating_add(4).min(45);
        push_workplace_log(
            wp,
            format!("t{tick}: Installed {bp_name} ({power_watts}W)"),
        );
        for &wid in &wp.worker_ids {
            if !worker_ids.contains(&wid) {
                worker_ids.push(wid);
            }
        }
    }
    (matched_indices.len() as u32, worker_ids)
}

fn train_local_technicians(
    world: &mut WorldState,
    tick: u64,
    rid: RegionId,
    skill_id: u32,
    skill_name: &str,
    title_noun: &str,
    bp_name: &str,
    inventor_pid: Option<u32>,
    preferred_workers: &[u32],
) {
    let mut trainee_pids: Vec<u32> = Vec::new();
    if let Some(ipid) = inventor_pid {
        trainee_pids.push(ipid);
    }
    for &wid in preferred_workers {
        if trainee_pids.len() >= 3 {
            break;
        }
        if !trainee_pids.contains(&wid) {
            trainee_pids.push(wid);
        }
    }
    if trainee_pids.len() < 3 {
        let mut extras: Vec<(u16, u32)> = world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid && !trainee_pids.contains(&p.id))
            .map(|p| (p.aptitudes.wit as u16 + p.aptitudes.dexterity as u16, p.id))
            .collect();
        extras.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, pid) in extras {
            if trainee_pids.len() >= 3 {
                break;
            }
            trainee_pids.push(pid);
        }
    }

    for p in &mut world.people {
        if !p.alive || !trainee_pids.contains(&p.id) {
            continue;
        }
        let new_lvl = p.bump_skill(skill_id, 12);
        p.emergent_title = emergent_rank_title(new_lvl, title_noun);
        p.log_event(
            tick,
            format!("Trained in {skill_name} for {bp_name} (now {})", p.emergent_title),
        );
    }
    recompute_skill_practitioners(world);
}

/// Adopt an existing `TechBlueprint` into `rid`: upgrades workplaces, builds/expands power grid,
/// trains local workers in its minted skill, and registers `actor_id` in `known_by_actors`.
pub fn adopt_blueprint_in_region(
    world: &mut WorldState,
    bus: &mut EventBus,
    tick: u64,
    blueprint_id: u32,
    rid: RegionId,
    actor_id: Option<ActorId>,
) -> Option<TechBlueprint> {
    let bp_idx = world
        .tech_blueprints
        .iter()
        .position(|b| b.id == blueprint_id)?;

    let (bp_name, bp_domain, bp_couplers, bp_power, bp_grid, bp_skill_id, bp_skill_name) = {
        let bp = &world.tech_blueprints[bp_idx];
        (
            bp.name.clone(),
            bp.domain,
            bp.couplers.clone(),
            bp.power_watts,
            bp.grid_watts,
            bp.minted_skill_id,
            bp.minted_skill_name.clone(),
        )
    };

    let eval = evaluate_blueprint(&bp_couplers);
    let (local_power, local_grid) = if is_hydro_driven_blueprint(bp_domain, &bp_couplers) {
        scale_hydro_watts(
            world,
            rid,
            bp_domain,
            &bp_couplers,
            eval.power_watts,
            eval.grid_watts,
        )
    } else {
        (bp_power, bp_grid)
    };
    consume_blueprint_materials(world, rid, &eval.required_materials);
    let title_noun = world
        .skill_registry
        .get(bp_skill_id)
        .map(|s| s.title_noun.clone())
        .unwrap_or_else(|| eval.skill_title_noun.clone());

    let (upgraded_cnt, workers) = upgrade_region_workplaces(
        world,
        tick,
        rid,
        &bp_name,
        local_power,
        &eval.target_workplaces,
        2,
    );

    let stamped_pos = stamp_domain_structure(world, rid, actor_id, bp_domain, local_grid);
    if local_grid > 0 {
        let conductor = conductor_from_couplers(&bp_couplers);
        build_or_update_power_grid(world, rid, actor_id, conductor, local_grid, stamped_pos);
    }

    train_local_technicians(
        world,
        tick,
        rid,
        bp_skill_id,
        &bp_skill_name,
        &title_noun,
        &bp_name,
        None,
        &workers,
    );

    let bp_out = {
        let bp = &mut world.tech_blueprints[bp_idx];
        bp.adopted_workplaces = bp.adopted_workplaces.saturating_add(upgraded_cnt.max(1));
        if let Some(aid) = actor_id {
            if !bp.known_by_actors.contains(&aid) {
                bp.known_by_actors.push(aid);
            }
        }
        bp.clone()
    };

    let region_name = world
        .graph
        .regions
        .get(&rid)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| format!("{rid}"));

    bus.emit(
        tick,
        "tech_v2",
        EventKind::CitizenMilestone,
        rid,
        actor_id.into_iter().collect(),
        serde_json::json!({
            "summary": format!("Adopted blueprint '{}' ({}W) in {}", bp_out.name, bp_out.power_watts, region_name),
            "blueprint_id": bp_out.id,
            "blueprint_name": bp_out.name,
            "domain": bp_out.domain.code(),
            "skill_id": bp_out.minted_skill_id,
            "skill_name": bp_out.minted_skill_name,
            "adopted_workplaces": bp_out.adopted_workplaces,
        }),
        ChronicleTier::Notable,
    );

    Some(bp_out)
}

/// Install a physically validated blueprint in `rid` (deduplicating by canonical coupler code):
/// mints a new skill, upgrades workplaces, stamps landmark structures and power poles, inscribes
/// a stealable Codex-Chip in archives, trains local artisans, and emits a Historic milestone.
#[allow(clippy::too_many_arguments)]
pub fn install_blueprint_in_region(
    world: &mut WorldState,
    bus: &mut EventBus,
    tick: u64,
    eval: &TechPhysicsEval,
    couplers: &[Coupler],
    rid: RegionId,
    actor_id: Option<ActorId>,
    inventor_pid: Option<u32>,
    inventor_name: &str,
) -> TechBlueprint {
    let code = blueprint_code(couplers);
    if let Some(existing_id) = world
        .tech_blueprints
        .iter()
        .find(|b| b.code == code)
        .map(|b| b.id)
    {
        if let Some(adopted) = adopt_blueprint_in_region(world, bus, tick, existing_id, rid, actor_id) {
            return adopted;
        }
    }

    let bp_id = world
        .tech_blueprints
        .iter()
        .map(|b| b.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    consume_blueprint_materials(world, rid, &eval.required_materials);

    let minted_skill_id = world.skill_registry.register_or_get(
        &eval.skill_code,
        &eval.skill_name,
        &eval.skill_title_noun,
        eval.primary_aptitude,
        SkillOrigin::TechBlueprint { blueprint_id: bp_id },
        tick,
    );

    let (eff_power_watts, eff_grid_watts) = scale_hydro_watts(
        world,
        rid,
        eval.domain,
        couplers,
        eval.power_watts,
        eval.grid_watts,
    );

    let (_upgraded_cnt, workers) = upgrade_region_workplaces(
        world,
        tick,
        rid,
        &eval.emergent_name,
        eff_power_watts,
        &eval.target_workplaces,
        1,
    );

    let stamped_pos = stamp_domain_structure(world, rid, actor_id, eval.domain, eff_grid_watts);
    if eff_grid_watts > 0 {
        let conductor = conductor_from_couplers(couplers);
        build_or_update_power_grid(world, rid, actor_id, conductor, eff_grid_watts, stamped_pos);
    }

    train_local_technicians(
        world,
        tick,
        rid,
        minted_skill_id,
        &eval.skill_name,
        &eval.skill_title_noun,
        &eval.emergent_name,
        inventor_pid,
        &workers,
    );

    let mut bp = TechBlueprint {
        id: bp_id,
        code,
        name: eval.emergent_name.clone(),
        domain: eval.domain,
        couplers: couplers.to_vec(),
        inventor_person_id: inventor_pid,
        inventor_name: inventor_name.to_string(),
        origin_region_id: rid,
        origin_actor_id: actor_id,
        discovered_tick: tick,
        minted_skill_id,
        minted_skill_name: eval.skill_name.clone(),
        power_watts: eff_power_watts,
        grid_watts: eff_grid_watts,
        efficiency_pct: eval.efficiency_pct,
        reliability_pct: eval.reliability_pct,
        rolling_factor_x10: eval.rolling_factor_x10,
        adopted_workplaces: 1,
        codex_archive_id: None,
        known_by_actors: actor_id.into_iter().collect(),
    };

    bp.codex_archive_id = inscribe_blueprint_codex(world, bus, tick, rid, actor_id, &bp);
    world.tech_blueprints.push(bp.clone());

    let region_name = world
        .graph
        .regions
        .get(&rid)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| format!("{rid}"));

    let summary = format!(
        "{} in {} invented {} ({}, {}W{}; minted skill '{}')",
        bp.inventor_name,
        region_name,
        bp.name,
        bp.domain.label(),
        bp.power_watts,
        if bp.grid_watts > 0 {
            format!(", {}W grid", bp.grid_watts)
        } else {
            String::new()
        },
        bp.minted_skill_name,
    );

    bus.emit(
        tick,
        "tech_v2",
        EventKind::CitizenMilestone,
        rid,
        actor_id.into_iter().collect(),
        serde_json::json!({
            "summary": summary,
            "blueprint_id": bp.id,
            "blueprint_name": bp.name,
            "domain": bp.domain.code(),
            "inventor": bp.inventor_name,
            "inventor_person_id": bp.inventor_person_id,
            "skill_id": bp.minted_skill_id,
            "skill_name": bp.minted_skill_name,
            "power_watts": bp.power_watts,
            "grid_watts": bp.grid_watts,
            "codex_archive_id": bp.codex_archive_id,
        }),
        ChronicleTier::Historic,
    );

    bp
}

fn pick_lead_artisan(world: &WorldState, rid: RegionId) -> (Option<u32>, String) {
    world
        .people
        .iter()
        .filter(|p| p.alive && p.region_id == rid)
        .max_by(|a, b| {
            let sa = a.aptitudes.wit as u16 + a.aptitudes.dexterity as u16;
            let sb = b.aptitudes.wit as u16 + b.aptitudes.dexterity as u16;
            sa.cmp(&sb).then_with(|| b.id.cmp(&a.id))
        })
        .map(|p| (Some(p.id), p.name.clone()))
        .unwrap_or_else(|| (None, "Town Artisans".to_string()))
}

fn propose_local_candidate_graphs(
    world: &WorldState,
    rid: RegionId,
    mats: &BTreeSet<MaterialKind>,
    has_river: bool,
) -> Vec<Vec<Coupler>> {
    let mut out: Vec<Vec<Coupler>> = Vec::new();
    let has_grid = world.power_grids.contains_key(&rid);
    let has_corridors = world
        .worldmap
        .corridors
        .iter()
        .any(|c| c.from_region == rid || c.to_region == rid);

    let has = |m: MaterialKind| mats.contains(&m);

    // 1. River + Copper + Iron -> Hydro-Electric Dynamo (zero coal!)
    if has_river && has(MaterialKind::Copper) && (has(MaterialKind::Iron) || has(MaterialKind::SalvageAlloy)) {
        let core = if has(MaterialKind::Iron) {
            MaterialKind::Iron
        } else {
            MaterialKind::SalvageAlloy
        };
        let rotor = if has(MaterialKind::Wood) {
            MaterialKind::Wood
        } else {
            core
        };
        out.push(vec![
            Coupler::PressureToTorque {
                fluid: "water".to_string(),
                chamber_mat: rotor,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Copper,
                core_mat: core,
            },
        ]);
    }

    // 2. Coal + Iron -> Steam Piston (and Steam-Electric Dynamo if Copper available)
    if has(MaterialKind::Coal) && (has(MaterialKind::Iron) || has(MaterialKind::SalvageAlloy)) {
        let metal = if has(MaterialKind::Iron) {
            MaterialKind::Iron
        } else {
            MaterialKind::SalvageAlloy
        };
        out.push(vec![
            Coupler::HeatVessel {
                fuel: MaterialKind::Coal,
                vessel_mat: metal,
            },
            Coupler::PressureToTorque {
                fluid: "steam".to_string(),
                chamber_mat: metal,
            },
        ]);
        if has(MaterialKind::Copper) {
            out.push(vec![
                Coupler::HeatVessel {
                    fuel: MaterialKind::Coal,
                    vessel_mat: metal,
                },
                Coupler::PressureToTorque {
                    fluid: "steam".to_string(),
                    chamber_mat: metal,
                },
                Coupler::TorqueToCurrent {
                    coil_mat: MaterialKind::Copper,
                    core_mat: metal,
                },
            ]);
        }
    }

    // 3. CrudeOil + Iron + fuel -> Internal Combustion Engine
    if has(MaterialKind::CrudeOil) && (has(MaterialKind::Iron) || has(MaterialKind::SalvageAlloy)) {
        let fuel = if has(MaterialKind::Coal) {
            MaterialKind::Coal
        } else if has(MaterialKind::Wood) {
            MaterialKind::Wood
        } else {
            MaterialKind::CrudeOil
        };
        let chamber = if has(MaterialKind::SalvageAlloy) {
            MaterialKind::SalvageAlloy
        } else {
            MaterialKind::Iron
        };
        out.push(vec![
            Coupler::DistillRefine {
                fuel,
                input: MaterialKind::CrudeOil,
            },
            Coupler::PressureToTorque {
                fluid: "combusted_gas".to_string(),
                chamber_mat: chamber,
            },
        ]);
    }

    // 4. Active PowerGrid + Copper/Iron -> Electric Motor
    if has_grid && (has(MaterialKind::Copper) || has(MaterialKind::SalvageAlloy)) {
        let coil = if has(MaterialKind::Copper) {
            MaterialKind::Copper
        } else {
            MaterialKind::SalvageAlloy
        };
        out.push(vec![Coupler::CurrentToTorque { coil_mat: coil }]);
    }

    // 5. Timber / Iron + corridors -> Freight Cart (RollingContact)
    if has_corridors || has(MaterialKind::Wood) {
        if has(MaterialKind::Wood) {
            out.push(vec![Coupler::RollingContact {
                mat: MaterialKind::Wood,
            }]);
        }
        if has(MaterialKind::Iron) {
            out.push(vec![Coupler::RollingContact {
                mat: MaterialKind::Iron,
            }]);
        }
        if has(MaterialKind::SalvageAlloy) {
            out.push(vec![Coupler::RollingContact {
                mat: MaterialKind::SalvageAlloy,
            }]);
        }
    }

    // 6. River without Copper -> Watermill
    if has_river && has(MaterialKind::Wood) {
        out.push(vec![Coupler::PressureToTorque {
            fluid: "water".to_string(),
            chamber_mat: MaterialKind::Wood,
        }]);
    }

    // 7. Coal/Wood + Iron -> Blast Furnace
    if (has(MaterialKind::Coal) || has(MaterialKind::Wood)) && has(MaterialKind::Iron) {
        let fuel = if has(MaterialKind::Coal) {
            MaterialKind::Coal
        } else {
            MaterialKind::Wood
        };
        out.push(vec![Coupler::KilnSmelt {
            fuel,
            ore: MaterialKind::Iron,
        }]);
    }

    // 8. Pipe Conduit, Edge Tools, Oil Refinery, Preservation fallbacks
    if has(MaterialKind::Iron) {
        out.push(vec![Coupler::PipeConduit {
            mat: MaterialKind::Iron,
        }]);
        out.push(vec![Coupler::EdgeTool {
            mat: MaterialKind::Iron,
        }]);
    } else if has(MaterialKind::Clay) {
        out.push(vec![Coupler::PipeConduit {
            mat: MaterialKind::Clay,
        }]);
    }
    if has(MaterialKind::CrudeOil) && (has(MaterialKind::Coal) || has(MaterialKind::Wood)) {
        let fuel = if has(MaterialKind::Coal) {
            MaterialKind::Coal
        } else {
            MaterialKind::Wood
        };
        out.push(vec![Coupler::DistillRefine {
            fuel,
            input: MaterialKind::CrudeOil,
        }]);
    }
    if has(MaterialKind::Salt) {
        out.push(vec![Coupler::Preservation {
            agent: MaterialKind::Salt,
        }]);
    } else if has(MaterialKind::Stone) {
        out.push(vec![Coupler::EdgeTool {
            mat: MaterialKind::Stone,
        }]);
    }

    out
}

/// Composable 6-Domain Physical Tech Substrate module:
/// bottom-up citizen tinkering, steward `prototype` & `adopt_blueprint` orders,
/// regional electrical power grids with conductive I^2R losses, and blueprint Codex-Chips.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct TechV2Module {
    #[serde(default)]
    pub last_organic_invention_tick: u64,
}

impl TechV2Module {
    pub fn new() -> Self {
        Self {
            last_organic_invention_tick: 0,
        }
    }
}

impl SimModule for TechV2Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "tech_v2".to_string(),
            slot: Some("tech".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec!["workplaces_v2".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "tech.count".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "blueprints".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "power.watts".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "watts".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "prototype".into(),
                    summary: "Compose and physically test a coupler blueprint in a settlement"
                        .into(),
                },
                OrderVerbSpec {
                    verb: "adopt_blueprint".into(),
                    summary:
                        "Adopt an invented tech blueprint into local workplaces and power grid"
                            .into(),
                },
                OrderVerbSpec {
                    verb: "license_blueprint".into(),
                    summary:
                        "License an owned tech blueprint to a contacted actor for conserved coin"
                            .into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;
        if !ctx.world.worldmap.is_initialized() {
            return;
        }

        // 1. Every 12 ticks: refresh power grids (and apply legacy workplace tech bonuses only if
        //    closed-loop region_inventories are absent; otherwise workplaces_v2 handles conserved bonuses).
        if tick > 0 && tick % 12 == 0 {
            if !ctx.world.tech_blueprints.is_empty() || !ctx.world.power_grids.is_empty() {
                if ctx.world.region_inventories.is_empty() {
                    let bp_by_name: BTreeMap<String, (TechDomain, u32, u16)> = ctx
                        .world
                        .tech_blueprints
                        .iter()
                        .map(|b| (b.name.clone(), (b.domain, b.power_watts, b.rolling_factor_x10)))
                        .collect();

                    let powered_regions: BTreeSet<RegionId> = ctx
                        .world
                        .power_grids
                        .iter()
                        .filter(|(_, g)| g.generated_watts > g.line_loss_watts)
                        .map(|(&rid, _)| rid)
                        .collect();

                    for wp in &mut ctx.world.workplaces {
                        if wp.worker_ids.is_empty() {
                            continue;
                        }
                        let mut bonus: u32 = 0;
                        if let Some(tech_name) = &wp.active_tech_name {
                            if let Some(&(domain, power_watts, rolling_x10)) =
                                bp_by_name.get(tech_name)
                            {
                                bonus += match domain {
                                    TechDomain::Hauling => (rolling_x10 as u32 / 15).clamp(1, 3),
                                    TechDomain::SteamPower | TechDomain::InternalCombustion => {
                                        (power_watts / 1800).clamp(1, 4)
                                    }
                                    TechDomain::ElectricalGrid => 2,
                                    _ => 1,
                                };
                            }
                        }
                        if powered_regions.contains(&wp.region_id) {
                            bonus = bonus.saturating_add(1);
                        }
                        if bonus > 0 {
                            wp.output_stock = wp.output_stock.saturating_add(bonus).min(200);
                            wp.total_produced = wp.total_produced.saturating_add(bonus as u64);
                        }
                    }
                }

                let has_closed_loop = !ctx.world.region_inventories.is_empty();
                let grid_rids: Vec<RegionId> = ctx.world.power_grids.keys().copied().collect();
                for rid in grid_rids {
                    let copper_starved = has_closed_loop
                        && ctx
                            .world
                            .region_inventories
                            .get(&rid)
                            .map(|inv| {
                                inv.get(CommodityKind::CopperWire) == 0
                                    && inv.get(CommodityKind::CopperOre) < 2
                            })
                            .unwrap_or(true);
                    if let Some(grid) = ctx.world.power_grids.get_mut(&rid) {
                        recompute_grid_losses(grid);
                        if copper_starved && grid.generated_watts > 0 {
                            let penalty = (grid.generated_watts / 4).max(50);
                            let max_loss = (grid.generated_watts * 90) / 100;
                            grid.line_loss_watts =
                                grid.line_loss_watts.saturating_add(penalty).min(max_loss);
                            let net = grid.generated_watts.saturating_sub(grid.line_loss_watts);
                            grid.consumed_watts = grid.consumed_watts.min(net);
                        }
                    }
                }
            }
        }

        // 2. Every 90 ticks (starting at tick 90): paced bottom-up citizen tinkering
        //    At most 1 organic invention globally per 180 ticks and at most 3 per settlement,
        //    subject to the exact same local/traded material access & real craft mastery gates.
        if tick >= 90 && tick % 90 == 0 {
            let cooldown_clear = self.last_organic_invention_tick == 0
                || tick.saturating_sub(self.last_organic_invention_tick) >= 180;
            if !cooldown_clear {
                return;
            }

            let region_ids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
            if region_ids.is_empty() {
                return;
            }

            let existing_codes: BTreeSet<String> = ctx
                .world
                .tech_blueprints
                .iter()
                .map(|b| b.code.clone())
                .collect();

            let mut origin_counts: BTreeMap<RegionId, usize> = BTreeMap::new();
            for bp in &ctx.world.tech_blueprints {
                *origin_counts.entry(bp.origin_region_id).or_insert(0) += 1;
            }

            let start = ((tick / 90) as usize) % region_ids.len();
            for offset in 0..region_ids.len() {
                let rid = region_ids[(start + offset) % region_ids.len()];
                if origin_counts.get(&rid).copied().unwrap_or(0) >= 3 {
                    continue;
                }
                let (inv_pid, inv_name) = pick_lead_artisan(ctx.world, rid);
                if inv_pid.is_none() {
                    continue;
                }

                let mats = local_available_materials(ctx.world, rid);
                let river = has_river_access(ctx.world, rid);
                let candidates = propose_local_candidate_graphs(ctx.world, rid, &mats, river);
                let actor_id = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten();

                let mut chosen: Option<(Vec<Coupler>, TechPhysicsEval)> = None;
                for couplers in candidates {
                    let code = blueprint_code(&couplers);
                    if existing_codes.contains(&code) {
                        continue;
                    }
                    let eval = evaluate_blueprint(&couplers);
                    let monopoly_penalty: u8 = if is_high_tier_domain(eval.domain)
                        && ctx.world.tech_blueprints.iter().any(|bp| {
                            (bp.domain == eval.domain || bp.name == eval.emergent_name)
                                && match (bp.origin_actor_id, actor_id) {
                                    (Some(other), Some(me)) => other != me,
                                    (Some(_), None) => true,
                                    (None, _) => bp.origin_region_id != rid,
                                }
                        }) {
                        12
                    } else {
                        0
                    };
                    if eval.viable
                        && check_mastery_prerequisites_with_bonus(
                            ctx.world,
                            rid,
                            &eval,
                            monopoly_penalty,
                        )
                        .is_ok()
                    {
                        chosen = Some((couplers, eval));
                        break;
                    }
                }

                if let Some((couplers, eval)) = chosen {
                    install_blueprint_in_region(
                        ctx.world,
                        ctx.bus,
                        tick,
                        &eval,
                        &couplers,
                        rid,
                        actor_id,
                        inv_pid,
                        &inv_name,
                    );
                    self.last_organic_invention_tick = tick;
                    break;
                }
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "prototype" => {
                let target_region = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next())
                    .or_else(|| ctx.world.graph.regions.keys().next().copied());

                let Some(rid) = target_region else {
                    return Some(OrderOutcome::Rejected {
                        reason: "prototype requires a valid target region".into(),
                    });
                };

                let couplers: Vec<Coupler> = if let Some(val) = order.params.get("couplers") {
                    let raw_specs: Vec<String> = match val {
                        FieldValue::List(items) => items.clone(),
                        FieldValue::Text(s) => s
                            .split([',', ';'])
                            .map(|part| part.trim().to_string())
                            .filter(|part| !part.is_empty())
                            .collect(),
                        _ => Vec::new(),
                    };
                    if raw_specs.is_empty() {
                        return Some(OrderOutcome::Rejected {
                            reason: "prototype 'couplers' list cannot be empty".into(),
                        });
                    }
                    let mut parsed = Vec::with_capacity(raw_specs.len());
                    for spec in &raw_specs {
                        match parse_coupler_spec(spec) {
                            Some(c) => parsed.push(c),
                            None => {
                                return Some(OrderOutcome::Rejected {
                                    reason: format!("invalid coupler spec '{spec}'"),
                                });
                            }
                        }
                    }
                    parsed
                } else if let Some(preset) = order.params.get("preset").and_then(|v| v.as_str()) {
                    match parse_prototype_preset(preset) {
                        Some(list) => list,
                        None => {
                            return Some(OrderOutcome::Rejected {
                                reason: format!("unknown prototype preset '{preset}'"),
                            });
                        }
                    }
                } else {
                    return Some(OrderOutcome::Rejected {
                        reason: "prototype requires either 'preset' or 'couplers'".into(),
                    });
                };

                let eval = evaluate_blueprint(&couplers);
                if !eval.viable {
                    return Some(OrderOutcome::Rejected {
                        reason: eval
                            .failure_reason
                            .unwrap_or_else(|| "prototype failed physical evaluation".into()),
                    });
                }

                if let Err(reason) = check_mastery_prerequisites(ctx.world, rid, &eval) {
                    return Some(OrderOutcome::Rejected { reason });
                }

                // Legacy stock drain when closed-loop region_inventories are absent;
                // otherwise `install_blueprint_in_region` deducts 4 units per required material from warehouse.
                if ctx.world.region_inventories.is_empty() {
                    let mut to_consume = 6u32;
                    for kind in [
                        WorkplaceKind::Workshop,
                        WorkplaceKind::Foundry,
                        WorkplaceKind::Sawmill,
                    ] {
                        for wp in &mut ctx.world.workplaces {
                            if to_consume == 0 {
                                break;
                            }
                            if wp.region_id == rid && wp.kind == kind && wp.output_stock > 0 {
                                let take = wp.output_stock.min(to_consume);
                                wp.output_stock -= take;
                                to_consume -= take;
                                push_workplace_log(
                                    wp,
                                    format!(
                                        "t{}: Supplied {take} {} to prototype {}",
                                        ctx.tick, wp.output_item, eval.emergent_name
                                    ),
                                );
                            }
                        }
                    }
                }

                let (inv_pid, inv_name) = pick_lead_artisan(ctx.world, rid);
                let bp = install_blueprint_in_region(
                    ctx.world,
                    ctx.bus,
                    ctx.tick,
                    &eval,
                    &couplers,
                    rid,
                    Some(order.actor_id),
                    inv_pid,
                    &inv_name,
                );

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Prototyped blueprint #{} '{}' ({}, {}W, grid {}W, skill '{}')",
                        bp.id,
                        bp.name,
                        bp.domain.label(),
                        bp.power_watts,
                        bp.grid_watts,
                        bp.minted_skill_name
                    ),
                })
            }
            "adopt_blueprint" => {
                let bp_id = order
                    .params
                    .get("blueprint_id")
                    .and_then(|v| v.as_i64())
                    .and_then(|n| u32::try_from(n).ok());

                let Some(bp_id) = bp_id else {
                    return Some(OrderOutcome::Rejected {
                        reason: "adopt_blueprint requires integer 'blueprint_id'".into(),
                    });
                };

                let target_region = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());

                let Some(rid) = target_region else {
                    return Some(OrderOutcome::Rejected {
                        reason: "adopt_blueprint requires a valid target 'region'".into(),
                    });
                };

                let Some(bp) = adopt_blueprint_in_region(
                    ctx.world,
                    ctx.bus,
                    ctx.tick,
                    bp_id,
                    rid,
                    Some(order.actor_id),
                ) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("blueprint #{bp_id} not found"),
                    });
                };

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Adopted blueprint #{} '{}' in {} (adopted_workplaces={})",
                        bp.id, bp.name, rid, bp.adopted_workplaces
                    ),
                })
            }
            "license_blueprint" => {
                let bp_id = order
                    .params
                    .get("blueprint_id")
                    .or_else(|| order.params.get("bp_id"))
                    .or_else(|| order.params.get("id"))
                    .and_then(|v| v.as_i64())
                    .and_then(|n| u32::try_from(n).ok());

                let Some(bp_id) = bp_id else {
                    return Some(OrderOutcome::Rejected {
                        reason: "license_blueprint requires integer 'blueprint_id'".into(),
                    });
                };

                let to_actor = order
                    .params
                    .get("to_actor")
                    .or_else(|| order.params.get("to"))
                    .or_else(|| order.params.get("target"))
                    .and_then(|v| v.as_entity());

                let Some(to_actor) = to_actor else {
                    return Some(OrderOutcome::Rejected {
                        reason: "license_blueprint requires entity 'to_actor'".into(),
                    });
                };

                if to_actor == order.actor_id {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot license a blueprint to self".into(),
                    });
                }

                if !ctx.world.graph.actors.contains_key(&to_actor) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown target actor {to_actor}"),
                    });
                }

                if !ctx.world.actor_knows_actor(order.actor_id, to_actor) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "cannot license blueprint before first contact with {to_actor}"
                        ),
                    });
                }

                let raw_price = order
                    .params
                    .get("price")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(150.0);
                let price = (raw_price.clamp(0.0, 5000.0) * 100.0).round() / 100.0;

                let Some(bp_idx) = ctx.world.tech_blueprints.iter().position(|b| b.id == bp_id)
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("blueprint #{bp_id} not found"),
                    });
                };

                let own_regions: BTreeSet<RegionId> = ctx
                    .world
                    .graph
                    .actor_regions(order.actor_id)
                    .into_iter()
                    .collect();
                let licensor_holds = {
                    let bp = &ctx.world.tech_blueprints[bp_idx];
                    own_regions.contains(&bp.origin_region_id)
                        || bp.origin_actor_id == Some(order.actor_id)
                        || bp.known_by_actors.contains(&order.actor_id)
                        || ctx.world.workplaces.iter().any(|wp| {
                            own_regions.contains(&wp.region_id)
                                && wp.active_tech_name.as_deref() == Some(bp.name.as_str())
                        })
                };
                if !licensor_holds {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "actor {} does not control or hold blueprint #{bp_id}",
                            order.actor_id
                        ),
                    });
                }

                let Some(dest_rid) = ctx
                    .world
                    .graph
                    .actor_capital_region(to_actor)
                    .or_else(|| ctx.world.graph.actor_regions(to_actor).into_iter().next())
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "target actor {to_actor} has no controlled region for blueprint licensing"
                        ),
                    });
                };

                // Strict coin conservation: verify licensee treasury covers full license price
                let buyer_coin = ctx
                    .world
                    .currencies
                    .get(&to_actor)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if buyer_coin + 1e-6 < price {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "licensee {to_actor} has insufficient treasury coin ({buyer_coin:.2} < {price:.2})"
                        ),
                    });
                }

                if price > 0.0 {
                    {
                        let buyer_curr = ctx
                            .world
                            .currencies
                            .entry(to_actor)
                            .or_insert_with(|| {
                                CurrencyState::new(to_actor, format!("C{}", to_actor.0))
                            });
                        buyer_curr.treasury_coin =
                            ((buyer_curr.treasury_coin - price).max(0.0) * 100.0).round() / 100.0;
                    }
                    {
                        let seller_curr = ctx
                            .world
                            .currencies
                            .entry(order.actor_id)
                            .or_insert_with(|| {
                                CurrencyState::new(order.actor_id, format!("C{}", order.actor_id.0))
                            });
                        seller_curr.treasury_coin =
                            ((seller_curr.treasury_coin + price) * 100.0).round() / 100.0;
                    }
                }

                let (bp_name, bp_domain, bp_couplers, bp_power, bp_grid, bp_skill_id, bp_skill_name) = {
                    let bp = &ctx.world.tech_blueprints[bp_idx];
                    (
                        bp.name.clone(),
                        bp.domain,
                        bp.couplers.clone(),
                        bp.power_watts,
                        bp.grid_watts,
                        bp.minted_skill_id,
                        bp.minted_skill_name.clone(),
                    )
                };

                let eval = evaluate_blueprint(&bp_couplers);
                let (local_power, local_grid) = if is_hydro_driven_blueprint(bp_domain, &bp_couplers) {
                    scale_hydro_watts(
                        ctx.world,
                        dest_rid,
                        bp_domain,
                        &bp_couplers,
                        eval.power_watts,
                        eval.grid_watts,
                    )
                } else {
                    (bp_power, bp_grid)
                };
                let title_noun = ctx
                    .world
                    .skill_registry
                    .get(bp_skill_id)
                    .map(|s| s.title_noun.clone())
                    .unwrap_or_else(|| eval.skill_title_noun.clone());

                let (upgraded_cnt, workers) = upgrade_region_workplaces(
                    ctx.world,
                    ctx.tick,
                    dest_rid,
                    &bp_name,
                    local_power,
                    &eval.target_workplaces,
                    1,
                );

                let stamped_pos = stamp_domain_structure(
                    ctx.world,
                    dest_rid,
                    Some(to_actor),
                    bp_domain,
                    local_grid,
                );
                if local_grid > 0 {
                    let conductor = conductor_from_couplers(&bp_couplers);
                    build_or_update_power_grid(
                        ctx.world,
                        dest_rid,
                        Some(to_actor),
                        conductor,
                        local_grid,
                        stamped_pos,
                    );
                }

                train_local_technicians(
                    ctx.world,
                    ctx.tick,
                    dest_rid,
                    bp_skill_id,
                    &bp_skill_name,
                    &title_noun,
                    &bp_name,
                    None,
                    &workers,
                );

                let bp_out = {
                    let bp = &mut ctx.world.tech_blueprints[bp_idx];
                    bp.adopted_workplaces =
                        bp.adopted_workplaces.saturating_add(upgraded_cnt.max(1));
                    if !bp.known_by_actors.contains(&to_actor) {
                        bp.known_by_actors.push(to_actor);
                    }
                    bp.clone()
                };

                let licensed_archive_id = inscribe_licensed_blueprint_codex(
                    ctx.world,
                    ctx.bus,
                    ctx.tick,
                    dest_rid,
                    order.actor_id,
                    to_actor,
                    &bp_out,
                );

                let licensor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&order.actor_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| order.actor_id.to_string());
                let licensee_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&to_actor)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| to_actor.to_string());
                let dest_region_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&dest_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| dest_rid.to_string());

                ctx.bus.emit(
                    ctx.tick,
                    "tech_v2",
                    EventKind::CitizenMilestone,
                    dest_rid,
                    vec![order.actor_id, to_actor],
                    serde_json::json!({
                        "kind": "blueprint_licensed",
                        "summary": format!(
                            "{} licensed blueprint '{}' to {} in {} for {:.2} coin",
                            licensor_name, bp_out.name, licensee_name, dest_region_name, price
                        ),
                        "blueprint_id": bp_out.id,
                        "blueprint_name": bp_out.name,
                        "domain": bp_out.domain.code(),
                        "licensor_actor_id": order.actor_id,
                        "licensee_actor_id": to_actor,
                        "dest_region_id": dest_rid,
                        "price": price,
                        "codex_archive_id": licensed_archive_id,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Licensed blueprint #{} '{}' to {} in {} for {:.2} coin",
                        bp_out.id, bp_out.name, to_actor, dest_rid, price
                    ),
                })
            }
            _ => None,
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in region_ids {
            let active_names: BTreeSet<&str> = world
                .workplaces
                .iter()
                .filter(|wp| wp.region_id == rid)
                .filter_map(|wp| wp.active_tech_name.as_deref())
                .collect();

            let mut tech_cnt: i64 = 0;
            let mut mech_watts: i64 = 0;
            for bp in &world.tech_blueprints {
                if bp.origin_region_id == rid || active_names.contains(bp.name.as_str()) {
                    tech_cnt += 1;
                    if bp.grid_watts == 0 {
                        mech_watts += bp.power_watts as i64;
                    }
                }
            }
            let grid_watts = world
                .power_grids
                .get(&rid)
                .map(|g| g.generated_watts as i64)
                .unwrap_or(0);
            let total_watts = grid_watts + mech_watts;

            world
                .truth
                .set_measured(rid, "tech.count", FieldValue::Int(tech_cnt));
            world
                .truth
                .set_measured(rid, "power.watts", FieldValue::Int(total_watts));
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        if value.is_null() || value.as_object().map(|o| o.is_empty()).unwrap_or(false) {
            return Ok(());
        }
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}
