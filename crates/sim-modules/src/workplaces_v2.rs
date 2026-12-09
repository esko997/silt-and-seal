use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[inline]
fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn repair_zero_aptitude_citizens(world: &mut WorldState) {
    let seed = world.seed;
    for p in &mut world.people {
        if !p.alive {
            continue;
        }
        if p.aptitudes.strength == 0 && p.aptitudes.dexterity == 0 && p.aptitudes.wit == 0 {
            let h = splitmix64(
                seed ^ (p.id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA971_70DE,
            );
            p.aptitudes = Aptitudes {
                strength: 30 + ((h & 0xFF) as u8 % 56),
                dexterity: 30 + (((h >> 8) & 0xFF) as u8 % 56),
                wit: 30 + (((h >> 16) & 0xFF) as u8 % 56),
                attunement: 30 + (((h >> 24) & 0xFF) as u8 % 56),
                presence: 30 + (((h >> 32) & 0xFF) as u8 % 56),
            };
        }
    }
}

/// Strictly conserved coin distributor into alive citizens' `coin_savings` (capped at 500.0).
/// Works in exact integer cents so zero coin is created or lost to rounding, and returns
/// the exact amount of coin actually absorbed into citizen pockets (always `<= pool`).
fn distribute_coin_to_people(
    people: &mut [Person],
    recipients: &[(usize, u32)],
    pool: f64,
) -> f64 {
    let mut remaining_cents = (pool.max(0.0) * 100.0).round() as i64;
    if remaining_cents <= 0 || recipients.is_empty() {
        return 0.0;
    }

    const CAP_CENTS: i64 = 50_000;
    let mut total_weight: u64 = 0;
    for &(pi, w) in recipients {
        if let Some(p) = people.get(pi) {
            if p.alive {
                let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                if cur_cents < CAP_CENTS {
                    total_weight = total_weight.saturating_add(w.max(1) as u64);
                }
            }
        }
    }
    if total_weight == 0 {
        return 0.0;
    }

    let initial_cents = remaining_cents;
    let mut absorbed_cents: i64 = 0;

    // Pass 1: proportional weighted shares (floor division prevents overspending)
    for &(pi, w) in recipients {
        if remaining_cents <= 0 {
            break;
        }
        let Some(p) = people.get_mut(pi) else {
            continue;
        };
        if !p.alive {
            continue;
        }
        let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
        let room_cents = (CAP_CENTS - cur_cents).max(0);
        if room_cents == 0 {
            continue;
        }
        let share = ((initial_cents as i128 * w.max(1) as i128) / total_weight as i128) as i64;
        let pay = share.min(remaining_cents).min(room_cents);
        if pay > 0 {
            p.coin_savings = round2(((cur_cents + pay) as f64) / 100.0);
            remaining_cents -= pay;
            absorbed_cents += pay;
        }
    }

    // Pass 2: absorb rounding remainder / capped-worker overflow into uncapped recipients
    if remaining_cents > 0 {
        for &(pi, _) in recipients {
            if remaining_cents <= 0 {
                break;
            }
            let Some(p) = people.get_mut(pi) else {
                continue;
            };
            if !p.alive {
                continue;
            }
            let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
            let room_cents = (CAP_CENTS - cur_cents).max(0);
            if room_cents == 0 {
                continue;
            }
            let pay = remaining_cents.min(room_cents);
            if pay > 0 {
                p.coin_savings = round2(((cur_cents + pay) as f64) / 100.0);
                remaining_cents -= pay;
                absorbed_cents += pay;
            }
        }
    }

    round2((absorbed_cents as f64) / 100.0)
}

fn carry_kind_for_item(item: &str) -> CarryKind {
    match item {
        "grain" | "livestock" => CarryKind::Grain,
        "bread" | "trade_goods" => CarryKind::Bread,
        "clean_water" | "crude_oil" | "refined_fuel" => CarryKind::WaterJar,
        "herbal_tonic" | "herbs" => CarryKind::Herbs,
        "scrolls" => CarryKind::Spores,
        _ => CarryKind::Stone,
    }
}

fn is_industrial_workplace(kind: WorkplaceKind) -> bool {
    matches!(
        kind,
        WorkplaceKind::MineShaft
            | WorkplaceKind::OilDerrick
            | WorkplaceKind::QuarryPit
            | WorkplaceKind::Sawmill
            | WorkplaceKind::Foundry
            | WorkplaceKind::Workshop
            | WorkplaceKind::Kiln
    )
}

fn is_processor_workplace(kind: WorkplaceKind) -> bool {
    matches!(
        kind,
        WorkplaceKind::Foundry
            | WorkplaceKind::Workshop
            | WorkplaceKind::Bakery
            | WorkplaceKind::Kiln
            | WorkplaceKind::Apothecary
    )
}

fn workplace_output_commodity(wp: &Workplace) -> Option<CommodityKind> {
    if let Some(c) = CommodityKind::parse(&wp.output_item) {
        return Some(c);
    }
    match wp.kind {
        WorkplaceKind::MineShaft => Some(CommodityKind::IronOre),
        WorkplaceKind::OilDerrick => Some(CommodityKind::CrudeOil),
        WorkplaceKind::QuarryPit => Some(CommodityKind::Stone),
        WorkplaceKind::FarmPlot => Some(CommodityKind::Grain),
        WorkplaceKind::Sawmill => Some(CommodityKind::Timber),
        WorkplaceKind::PasturePen => Some(CommodityKind::Livestock),
        WorkplaceKind::Foundry => Some(CommodityKind::IronIngot),
        WorkplaceKind::Workshop => Some(CommodityKind::Tools),
        WorkplaceKind::Bakery => Some(CommodityKind::Bread),
        WorkplaceKind::Kiln => Some(CommodityKind::ClayBrick),
        WorkplaceKind::Apothecary => Some(CommodityKind::HerbalTonic),
        WorkplaceKind::ScribeHall | WorkplaceKind::WellPump | WorkplaceKind::Bazaar => None,
    }
}

fn record_stall(inv: &mut RegionInventory, note: String) {
    if inv.stalled_workplaces.len() < 16 && !inv.stalled_workplaces.contains(&note) {
        inv.stalled_workplaces.push(note);
    }
}

fn avg_local_soil_env(map: &ContiguousWorldMap, ax: u16, ay: u16) -> (u32, u32, u32) {
    if !map.is_initialized() {
        return (0, 0, 0);
    }
    let max_x = map.width.saturating_sub(1) as i32;
    let max_y = map.height.saturating_sub(1) as i32;
    let x0 = (ax as i32 - 10).clamp(0, max_x);
    let x1 = (ax as i32 + 10).clamp(0, max_x);
    let y0 = (ay as i32 - 10).clamp(0, max_y);
    let y1 = (ay as i32 + 10).clamp(0, max_y);

    let mut farm_tiles: Vec<(u32, u32, u32)> = Vec::new();
    let mut land_tiles: Vec<(u32, u32, u32)> = Vec::new();
    for ty in y0..=y1 {
        let uy = ty as u16;
        let on_stride_y = (ty - y0) % 2 == 0;
        for tx in x0..=x1 {
            let ux = tx as u16;
            if map.get_biome(ux, uy) == BIOME_RIVER_WATER {
                continue;
            }
            let is_farm = map.get_structure(ux, uy) == STRUCT_FARM_PLOT;
            let on_stride = on_stride_y && (tx - x0) % 2 == 0;
            if !is_farm && !on_stride {
                continue;
            }
            let sample = (
                map.get_fertility(ux, uy) as u32,
                map.get_salinity(ux, uy) as u32,
                map.get_water(ux, uy) as u32,
            );
            if is_farm {
                farm_tiles.push(sample);
            }
            if on_stride {
                land_tiles.push(sample);
            }
        }
    }

    if land_tiles.is_empty() && farm_tiles.is_empty() {
        return (0, 0, 0);
    }

    // Weight cultivated STRUCT_FARM_PLOT tiles (6x) and the highest-fertility local arable
    // quartile (3x) above ambient surrounding tiles (1x) so arid/highland capitals farming
    // river terraces or oasis pockets yield realistic crops instead of starving at 1/12t.
    land_tiles.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.1.cmp(&b.1))
    });
    let top_k = if land_tiles.is_empty() {
        0
    } else {
        (land_tiles.len() / 4).clamp(1, 24)
    };

    let mut fert_sum = 0u64;
    let mut sal_sum = 0u64;
    let mut wat_sum = 0u64;
    let mut weight_sum = 0u64;

    for &(f, s, w) in &farm_tiles {
        fert_sum += (f as u64) * 6;
        sal_sum += (s as u64) * 6;
        wat_sum += (w as u64) * 6;
        weight_sum += 6;
    }
    for (idx, &(f, s, w)) in land_tiles.iter().enumerate() {
        let wt: u64 = if idx < top_k { 4 } else { 1 };
        fert_sum += (f as u64) * wt;
        sal_sum += (s as u64) * wt;
        wat_sum += (w as u64) * wt;
        weight_sum += wt;
    }

    if weight_sum == 0 {
        (0, 0, 0)
    } else {
        (
            (fert_sum / weight_sum) as u32,
            (sal_sum / weight_sum) as u32,
            (wat_sum / weight_sum) as u32,
        )
    }
}

fn count_nearby_timber_tiles(map: &ContiguousWorldMap, ax: u16, ay: u16) -> u32 {
    if !map.is_initialized() {
        return 0;
    }
    let max_x = map.width.saturating_sub(1) as i32;
    let max_y = map.height.saturating_sub(1) as i32;
    let x0 = (ax as i32 - 24).clamp(0, max_x);
    let x1 = (ax as i32 + 24).clamp(0, max_x);
    let y0 = (ay as i32 - 24).clamp(0, max_y);
    let y1 = (ay as i32 + 24).clamp(0, max_y);
    let mut cnt = 0u32;
    let mut ty = y0;
    while ty <= y1 {
        let mut tx = x0;
        while tx <= x1 {
            let ux = tx as u16;
            let uy = ty as u16;
            if map.get_vegetation(ux, uy) == VEG_HARDWOOD_TIMBER {
                cnt += 1;
            }
            tx += 2;
        }
        ty += 2;
    }
    cnt
}

fn sum_nearby_herd_heads(map: &ContiguousWorldMap, ax: u16, ay: u16) -> u32 {
    let axi = ax as i32;
    let ayi = ay as i32;
    map.herds
        .iter()
        .filter(|h| {
            if h.count == 0 {
                return false;
            }
            let dx = h.x as i32 - axi;
            let dy = h.y as i32 - ayi;
            dx * dx + dy * dy <= 36 * 36
        })
        .map(|h| h.count as u32)
        .sum()
}

#[derive(Debug, Clone)]
struct BpRuntimeInfo {
    domain: TechDomain,
    power_watts: u32,
    efficiency_pct: u8,
    reliability_pct: u8,
    rolling_factor_x10: u16,
    minted_skill_id: u32,
    fuel_kind: Option<MaterialKind>,
    has_refining: bool,
    has_electric_motor: bool,
}

fn extract_bp_runtime_info(bp: &TechBlueprint) -> BpRuntimeInfo {
    let mut has_combustion = false;
    let mut has_refining = bp.domain == TechDomain::Refining;
    let mut has_electric_motor = false;
    let mut thermal_fuel: Option<MaterialKind> = None;
    let mut refine_fuel: Option<MaterialKind> = None;

    for c in &bp.couplers {
        match c {
            Coupler::PressureToTorque { fluid, .. } => {
                let fl = fluid.trim().to_ascii_lowercase().replace(['-', ' '], "_");
                if matches!(fl.as_str(), "combusted_gas" | "combustion" | "gas" | "fuel_gas") {
                    has_combustion = true;
                }
            }
            Coupler::HeatVessel { fuel, .. } | Coupler::KilnSmelt { fuel, .. } => {
                if thermal_fuel.is_none() {
                    thermal_fuel = Some(*fuel);
                }
            }
            Coupler::DistillRefine { fuel, input } => {
                if *input == MaterialKind::CrudeOil {
                    has_refining = true;
                }
                if refine_fuel.is_none() {
                    refine_fuel = Some(*fuel);
                }
            }
            Coupler::CurrentToTorque { .. } => {
                has_electric_motor = true;
            }
            _ => {}
        }
    }

    let fuel_kind = if has_combustion {
        Some(MaterialKind::CrudeOil)
    } else {
        thermal_fuel.or(refine_fuel)
    };

    BpRuntimeInfo {
        domain: bp.domain,
        power_watts: bp.power_watts,
        efficiency_pct: bp.efficiency_pct,
        reliability_pct: bp.reliability_pct,
        rolling_factor_x10: bp.rolling_factor_x10,
        minted_skill_id: bp.minted_skill_id,
        fuel_kind,
        has_refining,
        has_electric_motor,
    }
}

fn find_clear_workplace_tile(
    map: &ContiguousWorldMap,
    existing: &BTreeSet<(u16, u16)>,
    ax: u16,
    ay: u16,
) -> Option<(u16, u16)> {
    if !map.is_initialized() {
        return None;
    }
    for radius in 3..=12i32 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs() != radius && dy.abs() != radius {
                    continue;
                }
                let tx = ax as i32 + dx;
                let ty = ay as i32 + dy;
                if tx < 2 || ty < 2 || (tx as u16) + 2 >= map.width || (ty as u16) + 2 >= map.height {
                    continue;
                }
                let ux = tx as u16;
                let uy = ty as u16;
                if existing.contains(&(ux, uy)) {
                    continue;
                }
                if map.get_biome(ux, uy) == BIOME_RIVER_WATER {
                    continue;
                }
                if matches!(map.get_structure(ux, uy), STRUCT_NONE | STRUCT_DIRT_PATH) {
                    return Some((ux, uy));
                }
            }
        }
    }
    None
}

fn find_nearest_active_seam(
    seams: &[ResourceSeam],
    out_comm: CommodityKind,
    wx: u16,
    wy: u16,
    ax: u16,
    ay: u16,
) -> Option<usize> {
    let mut best: Option<(i32, u32, usize)> = None;
    for (idx, s) in seams.iter().enumerate() {
        if s.richness_total == 0 || CommodityKind::from_deposit_kind(s.kind) != Some(out_comm) {
            continue;
        }
        let dwx = s.x as i32 - wx as i32;
        let dwy = s.y as i32 - wy as i32;
        let d2_wp = dwx * dwx + dwy * dwy;
        let dax = s.x as i32 - ax as i32;
        let day = s.y as i32 - ay as i32;
        let d2_anc = dax * dax + day * day;
        let min_d2 = d2_wp.min(d2_anc);
        if min_d2 <= 48 * 48 {
            let cand = (min_d2, s.id, idx);
            if best.map(|b| (cand.0, cand.1) < (b.0, b.1)).unwrap_or(true) {
                best = Some(cand);
            }
        }
    }
    best.map(|(_, _, idx)| idx)
}

fn slugify_code(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn title_case_from_slug(slug: &str) -> String {
    slug.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn default_title_noun(display_name: &str) -> String {
    display_name
        .split_whitespace()
        .last()
        .map(|w| format!("{w} Adept"))
        .unwrap_or_else(|| "Guild Adept".to_string())
}

fn push_workplace_log(wp: &mut Workplace, entry: String) {
    wp.recent_log.push(entry);
    if wp.recent_log.len() > 4 {
        let excess = wp.recent_log.len() - 4;
        wp.recent_log.drain(0..excess);
    }
}

fn refresh_person_emergent_title(
    p: &mut Person,
    active_skill_id: Option<u32>,
    registry: &SkillRegistry,
) {
    // Identify citizen's highest practiced skill overall and highest specialized (TechBlueprint/GuildDoctrine) skill
    let top_overall = p.top_skill();
    let top_specialized = p
        .skills
        .iter()
        .copied()
        .filter(|&(sid, lvl)| {
            lvl > 0
                && registry
                    .get(sid)
                    .map(|d| !matches!(d.origin, SkillOrigin::BaseCraft))
                    .unwrap_or(false)
        })
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)));

    let chosen_sid: Option<(u32, u8)> = match active_skill_id {
        Some(act_sid) => {
            let act_lvl = p.skill_level(act_sid);
            let act_is_specialized = registry
                .get(act_sid)
                .map(|d| !matches!(d.origin, SkillOrigin::BaseCraft))
                .unwrap_or(false);

            if act_is_specialized {
                // Keep specialized title unless an even higher-ranked Master or higher specialized skill dominates
                match (top_specialized, top_overall) {
                    (Some((sp_sid, sp_lvl)), _) if sp_lvl > act_lvl => Some((sp_sid, sp_lvl)),
                    (_, Some((ov_sid, ov_lvl))) if ov_lvl >= 70 && ov_lvl > act_lvl => {
                        Some((ov_sid, ov_lvl))
                    }
                    _ => Some((act_sid, act_lvl)),
                }
            } else {
                // BaseCraft active shift: NEVER overwrite a Master (>= 70) or specialized Tech/Guild title back to a base craft!
                match (top_specialized, top_overall) {
                    (Some((sp_sid, sp_lvl)), Some((ov_sid, ov_lvl))) => {
                        if ov_lvl >= 70 && ov_lvl > sp_lvl && sp_lvl < 70 {
                            Some((ov_sid, ov_lvl))
                        } else if sp_lvl >= 12 {
                            Some((sp_sid, sp_lvl))
                        } else if ov_lvl >= 70 {
                            Some((ov_sid, ov_lvl))
                        } else {
                            Some((act_sid, act_lvl))
                        }
                    }
                    (Some((sp_sid, sp_lvl)), None) if sp_lvl >= 12 => Some((sp_sid, sp_lvl)),
                    (_, Some((ov_sid, ov_lvl))) if ov_lvl >= 70 => Some((ov_sid, ov_lvl)),
                    _ => Some((act_sid, act_lvl)),
                }
            }
        }
        None => top_specialized
            .filter(|&(_, sp_lvl)| {
                top_overall
                    .map(|(_, ov_lvl)| sp_lvl >= ov_lvl || (sp_lvl >= 12 && ov_lvl < 70))
                    .unwrap_or(true)
            })
            .or(top_overall),
    };

    if let Some((sid, lvl)) = chosen_sid {
        if let Some(def) = registry.get(sid) {
            p.emergent_title = emergent_rank_title(lvl, &def.title_noun);
        }
    }
}

/// Open-ended skills, living workplaces, local supply chains, visible citizen commutes,
/// dynamic wage-driven emergent specialization, and custom guild doctrines.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct WorkplacesV2Module;

impl SimModule for WorkplacesV2Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "workplaces_v2".to_string(),
            slot: Some("workplaces".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec!["people.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "workplaces.count".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "workplaces".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "workplaces.output".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "units".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "skills.registered".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "skills".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![OrderVerbSpec {
                verb: "found_guild".into(),
                summary: "Mint a custom GuildDoctrine skill in SkillRegistry and train local apprentices"
                    .into(),
            }],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        if ctx.world.skill_registry.skills.is_empty() {
            ctx.world.skill_registry.seed_base_crafts();
        }
        if ctx.world.worldmap.is_initialized()
            && ctx
                .world
                .people
                .iter()
                .any(|p| p.alive && p.home_wx == 0 && p.home_wy == 0)
        {
            seed_uninitialized_citizens(ctx.world);
        }
        if ctx.world.people.iter().any(|p| {
            p.alive
                && p.aptitudes.strength == 0
                && p.aptitudes.dexterity == 0
                && p.aptitudes.wit == 0
        }) {
            repair_zero_aptitude_citizens(ctx.world);
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        if !ctx.world.worldmap.is_initialized() || ctx.world.workplaces.is_empty() {
            return;
        }

        let tick = ctx.tick;

        // Ensure any newly spawned citizens (e.g. come-of-age apprentices) get world coords & aptitudes
        if ctx
            .world
            .people
            .iter()
            .any(|p| p.alive && p.home_wx == 0 && p.home_wy == 0)
        {
            seed_uninitialized_citizens(ctx.world);
        }
        if ctx.world.people.iter().any(|p| {
            p.alive
                && p.aptitudes.strength == 0
                && p.aptitudes.dexterity == 0
                && p.aptitudes.wit == 0
        }) {
            repair_zero_aptitude_citizens(ctx.world);
        }

        // Fast O(1) lookup of workplace slice index by workplace.id
        let max_wp_id = ctx
            .world
            .workplaces
            .iter()
            .map(|w| w.id as usize)
            .max()
            .unwrap_or(0);
        let mut wp_idx_by_id: Vec<Option<usize>> = vec![None; max_wp_id + 1];
        let mut bazaar_by_region: BTreeMap<RegionId, (u16, u16)> = BTreeMap::new();
        for anchor in &ctx.world.worldmap.settlements {
            bazaar_by_region.insert(anchor.region_id, (anchor.x, anchor.y));
        }
        for (idx, wp) in ctx.world.workplaces.iter().enumerate() {
            wp_idx_by_id[wp.id as usize] = Some(idx);
            if wp.kind == WorkplaceKind::Bazaar {
                bazaar_by_region.insert(wp.region_id, (wp.x, wp.y));
            }
        }

        let max_x = ctx.world.worldmap.width.saturating_sub(1) as f32;
        let max_y = ctx.world.worldmap.height.saturating_sub(1) as f32;

        // 1. Visible Commutes & Carried Goods (every tick, O(N), minimal allocations)
        {
            let workplaces = &ctx.world.workplaces;
            for p in &mut ctx.world.people {
                if !p.alive {
                    continue;
                }
                let phase = (tick + (p.id as u64)) % 12;
                let wp_opt = p
                    .workplace_id
                    .and_then(|wid| wp_idx_by_id.get(wid as usize).copied().flatten())
                    .map(|idx| &workplaces[idx]);

                let (tx, ty) = if let Some(wp) = wp_opt {
                    if phase <= 6 {
                        if matches!(p.carrying, Some((_, 1))) {
                            p.carrying = None;
                        }
                        if phase == 0
                            || p.activity_label.is_empty()
                            || p.activity_label.starts_with("Resting")
                            || p.activity_label.starts_with("Hauling")
                        {
                            p.activity_label = format!("{} at {}", wp.kind.work_verb(), wp.name);
                        }
                        (wp.x as f32, wp.y as f32)
                    } else if phase <= 8 {
                        if p.carrying.is_none() {
                            p.carrying = Some((carry_kind_for_item(&wp.output_item), 1));
                        }
                        if phase == 7 || !p.activity_label.starts_with("Hauling") {
                            p.activity_label = format!("Hauling {} to market", wp.output_item);
                        }
                        bazaar_by_region
                            .get(&p.region_id)
                            .map(|&(bx, by)| (bx as f32, by as f32))
                            .unwrap_or((wp.x as f32, wp.y as f32))
                    } else {
                        if matches!(p.carrying, Some((_, 1))) {
                            p.carrying = None;
                        }
                        if phase == 9 || p.activity_label != "Resting at household" {
                            p.activity_label.clear();
                            p.activity_label.push_str("Resting at household");
                        }
                        (p.home_wx as f32, p.home_wy as f32)
                    }
                } else {
                    if matches!(p.carrying, Some((_, 1))) {
                        p.carrying = None;
                    }
                    if p.activity_label.is_empty() {
                        p.activity_label.push_str("Resting at household");
                    }
                    (p.home_wx as f32, p.home_wy as f32)
                };

                let dx = tx - p.world_x;
                let dy = ty - p.world_y;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq > 0.0001 {
                    let dist = dist_sq.sqrt();
                    let step = 0.7_f32.min(dist);
                    let nx = p.world_x + (dx / dist) * step;
                    let ny = p.world_y + (dy / dist) * step;
                    let qx = (nx * 16.0).round() / 16.0;
                    let qy = (ny * 16.0).round() / 16.0;
                    p.world_x = if qx == 0.0 { 0.0 } else { qx.clamp(0.0, max_x) };
                    p.world_y = if qy == 0.0 { 0.0 } else { qy.clamp(0.0, max_y) };
                }
            }
        }

        // 2. Closed-Loop Conserved Production, Depleting Extraction, Multi-Input Processing & Real Physical Sinks (every 12 ticks)
        if tick > 0 && tick % 12 == 0 {
            let max_pid = ctx
                .world
                .people
                .iter()
                .map(|p| p.id as usize)
                .max()
                .unwrap_or(0);
            let mut person_idx_by_id: Vec<Option<usize>> = vec![None; max_pid + 1];
            for (idx, p) in ctx.world.people.iter().enumerate() {
                if p.alive {
                    person_idx_by_id[p.id as usize] = Some(idx);
                }
            }

            // Prune dead or detached workers from workplace rosters
            for wp in &mut ctx.world.workplaces {
                let wp_id = wp.id;
                wp.worker_ids.retain(|&wid| {
                    person_idx_by_id
                        .get(wid as usize)
                        .copied()
                        .flatten()
                        .map(|pi| ctx.world.people[pi].workplace_id == Some(wp_id))
                        .unwrap_or(false)
                });
            }

            let mut anchor_by_region: BTreeMap<RegionId, (u16, u16)> = BTreeMap::new();
            for anchor in &ctx.world.worldmap.settlements {
                anchor_by_region.insert(anchor.region_id, (anchor.x, anchor.y));
                ctx.world
                    .region_inventories
                    .entry(anchor.region_id)
                    .or_default()
                    .stalled_workplaces
                    .clear();
            }
            for inv in ctx.world.region_inventories.values_mut() {
                inv.stalled_workplaces.clear();
            }

            // Precompute living population, storage districts, bread spot prices, blueprints, and power grids
            let mut pop_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            for p in &ctx.world.people {
                if p.alive {
                    *pop_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }
            let mut storage_districts_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            for (&rid, grid) in &ctx.world.districts {
                let cnt = grid.count_completed(DistrictTileKind::Granary)
                    + grid.count_completed(DistrictTileKind::Vault);
                storage_districts_by_region.insert(rid, cnt as u32);
            }
            let mut bread_spot_by_region: BTreeMap<RegionId, f64> = BTreeMap::new();
            for &rid in ctx.world.graph.regions.keys() {
                let spot = ctx
                    .world
                    .commodity_markets
                    .get(&rid)
                    .and_then(|m| m.get(&CommodityKind::Bread))
                    .map(|q| q.spot_price)
                    .unwrap_or_else(|| CommodityKind::Bread.base_price());
                bread_spot_by_region.insert(rid, spot);
            }
            let is_winter = ctx.world.season() == Season::StaticCold;
            let total_power_grids = ctx.world.power_grids.len() as u32;

            // Index tech blueprints & active power grids with real physics & watt-budget ratios
            let bp_by_name: BTreeMap<String, BpRuntimeInfo> = ctx
                .world
                .tech_blueprints
                .iter()
                .map(|b| (b.name.clone(), extract_bp_runtime_info(b)))
                .collect();
            let mut grid_by_region: BTreeMap<RegionId, (f64, BTreeSet<(u16, u16)>, bool)> =
                BTreeMap::new();
            for (&rid, g) in &ctx.world.power_grids {
                let net_watts = g.generated_watts.saturating_sub(g.line_loss_watts);
                let linked_count = (g.links.len() as u32).max(g.powered_workplaces).max(1);
                let demand_watts = linked_count.saturating_mul(260).max(1);
                let grid_ratio = ((net_watts as f64) / (demand_watts as f64)).clamp(0.0, 1.0);
                let linked_tiles: BTreeSet<(u16, u16)> =
                    g.links.iter().map(|&(_, _, tx, ty)| (tx, ty)).collect();
                let fallback_all = linked_tiles.is_empty() && g.powered_workplaces > 0;
                grid_by_region.insert(rid, (grid_ratio, linked_tiles, fallback_all));
            }

            // Tool Wear Sink: consume 1 Tools per 2 active industrial workplaces (low reliability < 65% doubles wear);
            // 0 Tools -> -35% penalty!
            let mut active_industrial_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            let mut weighted_industrial_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            for wp in &ctx.world.workplaces {
                if !wp.worker_ids.is_empty() && is_industrial_workplace(wp.kind) {
                    *active_industrial_by_region.entry(wp.region_id).or_insert(0) += 1;
                    let low_rel = wp
                        .active_tech_name
                        .as_deref()
                        .and_then(|n| bp_by_name.get(n))
                        .map(|info| info.reliability_pct < 65)
                        .unwrap_or(false);
                    let wear_w = if low_rel { 2u32 } else { 1u32 };
                    *weighted_industrial_by_region
                        .entry(wp.region_id)
                        .or_insert(0) += wear_w;
                }
            }
            let mut tool_starved_regions: BTreeSet<RegionId> = BTreeSet::new();
            let mut tools_worn_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            for (&rid, &wear_units) in &weighted_industrial_by_region {
                let tools_needed = wear_units.div_ceil(2);
                let inv = ctx.world.region_inventories.entry(rid).or_default();
                if inv.get(CommodityKind::Tools) == 0 {
                    tool_starved_regions.insert(rid);
                    record_stall(
                        inv,
                        "Regional industry: 0 tools (-35% output penalty)".to_string(),
                    );
                } else {
                    let used = inv.take_up_to(CommodityKind::Tools, tools_needed);
                    inv.consumed_total = inv.consumed_total.saturating_add(used as u64);
                    ctx.world.global_conservation.sunk_consumed = ctx
                        .world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(used as u64);
                    tools_worn_by_region.insert(rid, used);
                }
            }

            // Two passes: pass 0 = depleting/renewable extractors & services, pass 1 = multi-input processors
            let mut striking_count_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            let mut striking_wp_ids: BTreeSet<u32> = BTreeSet::new();
            let mut scrap_reclaimed_regions: BTreeSet<RegionId> = BTreeSet::new();
            let wp_count = ctx.world.workplaces.len();
            for pass in 0..2u8 {
                for widx in 0..wp_count {
                    let wp_kind = ctx.world.workplaces[widx].kind;
                    let is_proc = is_processor_workplace(wp_kind);
                    if (pass == 0 && is_proc) || (pass == 1 && !is_proc) {
                        continue;
                    }

                    let wp_id = ctx.world.workplaces[widx].id;
                    let wp_region = ctx.world.workplaces[widx].region_id;
                    let wp_skill_id = ctx.world.workplaces[widx].primary_skill_id;
                    let wp_x = ctx.world.workplaces[widx].x;
                    let wp_y = ctx.world.workplaces[widx].y;
                    let wp_wage = ctx.world.workplaces[widx].wage_offer;
                    let wp_name = ctx.world.workplaces[widx].name.clone();
                    let active_tech = ctx.world.workplaces[widx].active_tech_name.clone();
                    let bp_info = active_tech
                        .as_deref()
                        .and_then(|name| bp_by_name.get(name));
                    let primary_apt = ctx
                        .world
                        .skill_registry
                        .get(wp_skill_id)
                        .map(|s| s.primary_aptitude)
                        .unwrap_or(APT_WIT);

                    let mut active_workers: u32 = 0;
                    let mut eff_sum: u32 = 0;
                    let mut mood_sum: i32 = 0;
                    let mut savings_sum: f64 = 0.0;
                    let mut has_master = false;
                    let mut bp_has_master = false;
                    for &wid in &ctx.world.workplaces[widx].worker_ids {
                        if let Some(pi) = person_idx_by_id.get(wid as usize).copied().flatten() {
                            let p = &ctx.world.people[pi];
                            let apt_val = p.aptitudes.get(primary_apt) as u32;
                            let sk_val = p.skill_level(wp_skill_id) as u32;
                            eff_sum += (apt_val + sk_val).max(20);
                            mood_sum += p.mood as i32;
                            savings_sum += p.coin_savings;
                            if sk_val >= 70 {
                                has_master = true;
                            }
                            if let Some(info) = bp_info {
                                if p.skill_level(info.minted_skill_id) >= 70 {
                                    bp_has_master = true;
                                }
                            }
                            active_workers += 1;
                        }
                    }

                    if active_workers == 0 {
                        ctx.world.workplaces[widx].output_per_shift = 0;
                        continue;
                    }

                    // Targeted Workplace Strikes: check ongoing strike or trigger new 24-tick strike
                    if ctx.world.workplaces[widx].striking_until_tick > tick {
                        ctx.world.workplaces[widx].output_per_shift = 0;
                        *striking_count_by_region.entry(wp_region).or_insert(0) += 1;
                        striking_wp_ids.insert(wp_id);
                        let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                        record_stall(inv, format!("{wp_name}: ON STRIKE — workers halted shifts"));
                        push_workplace_log(
                            &mut ctx.world.workplaces[widx],
                            format!("t{tick}: ON STRIKE — workers halted shifts"),
                        );
                        continue;
                    }

                    let tenure = ctx
                        .world
                        .region_tenure
                        .get(&wp_region)
                        .copied()
                        .unwrap_or_default();
                    let tool_starved = tool_starved_regions.contains(&wp_region);

                    if (is_industrial_workplace(wp_kind) || is_processor_workplace(wp_kind))
                        && active_workers >= 2
                    {
                        let avg_mood = mood_sum / (active_workers as i32);
                        let avg_worker_savings = savings_sum / (active_workers as f64);
                        let bread_spot = bread_spot_by_region
                            .get(&wp_region)
                            .copied()
                            .unwrap_or_else(|| CommodityKind::Bread.base_price());
                        let ration = ctx
                            .world
                            .region_rations
                            .get(&wp_region)
                            .copied()
                            .unwrap_or(1.0);
                        let winter_unheated = is_winter
                            && ctx
                                .world
                                .region_inventories
                                .get(&wp_region)
                                .map(|inv| {
                                    inv.get(CommodityKind::Coal) == 0
                                        && inv.get(CommodityKind::Timber) == 0
                                })
                                .unwrap_or(false);
                        let regional_bread = ctx
                            .world
                            .region_inventories
                            .get(&wp_region)
                            .map(|inv| inv.get(CommodityKind::Bread))
                            .unwrap_or(0);
                        // Exempt Bakery from real_wage_eroded strikes when regional Bread < 20
                        // to prevent Bakery self-sabotage starvation loops.
                        let real_wage_eroded = (wp_wage as f64) < (bread_spot * 2.5)
                            && !(wp_kind == WorkplaceKind::Bakery && regional_bread < 20);
                        let unpaid_distress = avg_worker_savings < 2.0
                            && ctx
                                .world
                                .household_economies
                                .get(&wp_region)
                                .map(|h| h.total_wages_paid <= 0.01)
                                .unwrap_or(false);
                        let should_strike = avg_mood < -28
                            || (tenure == LandTenure::GuildCharter
                                && tool_starved
                                && avg_mood < -15)
                            || (tenure == LandTenure::CrownLease
                                && ration < 0.75
                                && avg_mood < -12)
                            || (real_wage_eroded && avg_mood < 5)
                            || (winter_unheated && avg_mood < -4)
                            || (unpaid_distress && avg_mood < -6);
                        if should_strike {
                            let until = tick.saturating_add(24);
                            ctx.world.workplaces[widx].striking_until_tick = until;
                            ctx.world.workplaces[widx].output_per_shift = 0;
                            *striking_count_by_region.entry(wp_region).or_insert(0) += 1;
                            striking_wp_ids.insert(wp_id);
                            ctx.world.strikes_total = ctx.world.strikes_total.saturating_add(1);
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            record_stall(
                                inv,
                                format!("{wp_name}: ON STRIKE — workers halted shifts"),
                            );
                            push_workplace_log(
                                &mut ctx.world.workplaces[widx],
                                format!(
                                    "t{tick}: ON STRIKE — workers halted shifts (until t{until})"
                                ),
                            );
                            let owner_vec = ctx
                                .world
                                .graph
                                .region_controller
                                .get(&wp_region)
                                .copied()
                                .flatten()
                                .map(|a| vec![a])
                                .unwrap_or_default();
                            ctx.bus.emit(
                                tick,
                                "workplaces_v2",
                                EventKind::CitizenMilestone,
                                wp_region,
                                owner_vec,
                                serde_json::json!({
                                    "kind": "workplace_strike",
                                    "workplace_id": wp_id,
                                    "workplace_name": wp_name,
                                    "avg_mood": avg_mood,
                                    "tenure": tenure.code(),
                                    "real_wage_eroded": real_wage_eroded,
                                    "striking_until_tick": until,
                                    "summary": format!(
                                        "{} in {} went ON STRIKE until t{} (avg mood {})",
                                        wp_name, wp_region, until, avg_mood
                                    ),
                                }),
                                ChronicleTier::Notable,
                            );
                            continue;
                        }
                    }

                    let mut desired = (eff_sum / 45).clamp(1, 24);

                    // Tech Fuel Burn sink (derived from bp.couplers, modulated by efficiency_pct)
                    // & smooth diminishing-returns power_watts throughput scaling up to 48
                    let mut fuel_starved = false;
                    if let Some(info) = bp_info {
                        if let Some(fuel_mat) = info.fuel_kind {
                            let eff_save_cycle = info.efficiency_pct >= 80 && (tick / 12) % 2 == 0;
                            let extra_burn: u32 = if info.efficiency_pct < 60 { 1 } else { 0 };
                            let primary_amt = 1u32.saturating_add(extra_burn);
                            let fallback_amt = 2u32.saturating_add(extra_burn);
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            let (primary_comm, fallback_comm) = match fuel_mat {
                                MaterialKind::CrudeOil => {
                                    (CommodityKind::RefinedFuel, CommodityKind::CrudeOil)
                                }
                                MaterialKind::Wood => (CommodityKind::Timber, CommodityKind::Coal),
                                _ => (CommodityKind::Coal, CommodityKind::Timber),
                            };
                            let has_any_fuel = inv.get(primary_comm) > 0 || inv.get(fallback_comm) > 0;
                            if !has_any_fuel {
                                fuel_starved = true;
                                record_stall(inv, format!("{wp_name}: stalled — fuel starved"));
                                push_workplace_log(
                                    &mut ctx.world.workplaces[widx],
                                    format!("t{tick}: stalled — fuel starved"),
                                );
                            } else if !eff_save_cycle {
                                let burned = if inv.try_take(primary_comm, primary_amt) {
                                    primary_amt
                                } else if inv.try_take(fallback_comm, fallback_amt) {
                                    fallback_amt
                                } else {
                                    0
                                };
                                if burned > 0 {
                                    inv.consumed_total =
                                        inv.consumed_total.saturating_add(burned as u64);
                                    ctx.world.global_conservation.sunk_consumed = ctx
                                        .world
                                        .global_conservation
                                        .sunk_consumed
                                        .saturating_add(burned as u64);
                                } else {
                                    fuel_starved = true;
                                    record_stall(inv, format!("{wp_name}: stalled — fuel starved"));
                                    push_workplace_log(
                                        &mut ctx.world.workplaces[widx],
                                        format!("t{tick}: stalled — fuel starved"),
                                    );
                                }
                            } else if inv.get(primary_comm) == 0 {
                                // High-efficiency save cycle on fallback fuel: burns 1 instead of 2
                                let reduced_fb = fallback_amt.saturating_sub(1);
                                if reduced_fb > 0 && inv.try_take(fallback_comm, reduced_fb) {
                                    inv.consumed_total =
                                        inv.consumed_total.saturating_add(reduced_fb as u64);
                                    ctx.world.global_conservation.sunk_consumed = ctx
                                        .world
                                        .global_conservation
                                        .sunk_consumed
                                        .saturating_add(reduced_fb as u64);
                                }
                            }
                        }

                        if !fuel_starved {
                            let bonus: u32 = match info.domain {
                                TechDomain::Hauling => {
                                    ((info.rolling_factor_x10 as u32) / 12).clamp(1, 6)
                                }
                                TechDomain::SteamPower
                                | TechDomain::InternalCombustion
                                | TechDomain::ElectricalGrid
                                | TechDomain::ThermalSmelting
                                | TechDomain::Refining
                                | TechDomain::HydroMechanical => {
                                    let w = info.power_watts as f64;
                                    let raw = (w / 120.0).sqrt() * 1.45;
                                    let eff_scale = 0.80 + (info.efficiency_pct as f64) / 250.0;
                                    (raw * eff_scale).round().clamp(1.0, 14.0) as u32
                                }
                                _ => (1 + (info.power_watts / 1000)).min(4),
                            };
                            desired = desired.saturating_add(bonus).min(48);
                        }
                    }

                    // Real PowerGridState watt-budget scaling & copper-starved brownout throttling
                    if !fuel_starved {
                        let uses_motor = bp_info.map(|i| i.has_electric_motor).unwrap_or(false);
                        if let Some((grid_ratio, linked_tiles, fallback_all)) =
                            grid_by_region.get(&wp_region)
                        {
                            let is_linked = linked_tiles.contains(&(wp_x, wp_y))
                                || uses_motor
                                || (*fallback_all
                                    && (is_industrial_workplace(wp_kind)
                                        || is_processor_workplace(wp_kind)));
                            if is_linked {
                                if *grid_ratio >= 0.85 {
                                    let boost = ((*grid_ratio) * 3.0).round().clamp(1.0, 3.0) as u32;
                                    desired = desired.saturating_add(boost).min(48);
                                } else {
                                    // During brownout (< 85% power), ONLY throttle electric-motor-driven
                                    // workplaces below 1.0x baseline; non-electric MineShafts/Foundries
                                    // simply lose their grid bonus down to 1.0x unpowered output so
                                    // copper mines never enter a permanent brownout trap.
                                    if uses_motor {
                                        let scale = 0.45 + 0.55 * (*grid_ratio);
                                        desired = ((desired as f64) * scale).round().max(1.0) as u32;
                                    }
                                    if *grid_ratio < 0.65 {
                                        let inv = ctx
                                            .world
                                            .region_inventories
                                            .entry(wp_region)
                                            .or_default();
                                        record_stall(
                                            inv,
                                            format!(
                                                "{wp_name}: grid brownout ({:.0}% power)",
                                                grid_ratio * 100.0
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }

                    if is_industrial_workplace(wp_kind) && tool_starved {
                        desired = ((desired * 65) / 100).max(1);
                    }

                    // LandTenure grounded throughput bonuses (still strictly bounded by seam richness / fertility / inputs)
                    match tenure {
                        LandTenure::GuildCharter if is_processor_workplace(wp_kind) => {
                            desired = desired.saturating_add(1).min(48);
                        }
                        LandTenure::CrownLease
                            if matches!(
                                wp_kind,
                                WorkplaceKind::MineShaft
                                    | WorkplaceKind::OilDerrick
                                    | WorkplaceKind::QuarryPit
                            ) =>
                        {
                            desired = desired.saturating_add(1).min(48);
                        }
                        LandTenure::Commons if wp_kind == WorkplaceKind::FarmPlot => {
                            desired = desired.saturating_add(1).min(48);
                        }
                        _ => {}
                    }

                    let (ax, ay) = anchor_by_region
                        .get(&wp_region)
                        .copied()
                        .unwrap_or((wp_x, wp_y));
                    let region_pop = pop_by_region.get(&wp_region).copied().unwrap_or(0);
                    let extra_storage = storage_districts_by_region
                        .get(&wp_region)
                        .copied()
                        .unwrap_or(0)
                        .saturating_sub(2);
                    let active_ind_cnt = active_industrial_by_region
                        .get(&wp_region)
                        .copied()
                        .unwrap_or(1);

                    let mut produced: u32 = 0;
                    let mut custom_log: Option<String> = None;
                    let mut stall_msg: Option<String> = None;

                    match wp_kind {
                        // Primary Geological Extractors: strictly deduct from real ResourceSeam.richness_total!
                        WorkplaceKind::MineShaft
                        | WorkplaceKind::OilDerrick
                        | WorkplaceKind::QuarryPit => {
                            let out_comm = workplace_output_commodity(&ctx.world.workplaces[widx])
                                .unwrap_or(CommodityKind::Stone);
                            if let Some(seam_idx) = find_nearest_active_seam(
                                &ctx.world.worldmap.seams,
                                out_comm,
                                wp_x,
                                wp_y,
                                ax,
                                ay,
                            ) {
                                let extracted =
                                    desired.min(ctx.world.worldmap.seams[seam_idx].richness_total);
                                ctx.world.worldmap.seams[seam_idx].richness_total -= extracted;
                                let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                                inv.add(out_comm, extracted);
                                inv.extracted_total =
                                    inv.extracted_total.saturating_add(extracted as u64);
                                ctx.world.global_conservation.extracted = ctx
                                    .world
                                    .global_conservation
                                    .extracted
                                    .saturating_add(extracted as u64);
                                produced = extracted;

                                // If OilDerrick has active Fractional Refining tech, refine CrudeOil -> RefinedFuel
                                if wp_kind == WorkplaceKind::OilDerrick && !fuel_starved {
                                    let has_refining =
                                        bp_info.map(|i| i.has_refining).unwrap_or(false);
                                    if has_refining {
                                        let ref_amt = (desired / 2)
                                            .max(1)
                                            .min(inv.get(CommodityKind::CrudeOil));
                                        if ref_amt > 0 {
                                            inv.take_up_to(CommodityKind::CrudeOil, ref_amt);
                                            inv.add(CommodityKind::RefinedFuel, ref_amt);
                                            inv.processed_total =
                                                inv.processed_total.saturating_add(ref_amt as u64);
                                            ctx.world.global_conservation.processed_in = ctx
                                                .world
                                                .global_conservation
                                                .processed_in
                                                .saturating_add(ref_amt as u64);
                                            ctx.world.global_conservation.processed_out = ctx
                                                .world
                                                .global_conservation
                                                .processed_out
                                                .saturating_add(ref_amt as u64);
                                            custom_log = Some(format!(
                                                "t{tick}: {active_workers} workers pumped {extracted} crude_oil & refined {ref_amt} refined_fuel"
                                            ));
                                        }
                                    }
                                }
                            } else {
                                stall_msg = Some("seam depleted / unavailable".to_string());
                            }
                        }

                        // Renewable Extractors: coupled to real BiosphereGrid crops, salinity, water, river hydrology, timber density & herds!
                        WorkplaceKind::FarmPlot => {
                            let (fert, avg_sal, avg_wat) =
                                avg_local_soil_env(&ctx.world.worldmap, ax, ay);
                            let mut cap_f = (fert as f64) / 20.0;
                            let anchor_elev = ctx.world.worldmap.get_elevation(ax, ay);
                            if anchor_elev >= 175 && cap_f > 0.0 {
                                cap_f *= 0.85;
                            }
                            if avg_sal > 90 {
                                let excess = (avg_sal - 90) as f64;
                                cap_f *= (1.0 - (excess / 140.0)).clamp(0.25, 1.0);
                            }
                            if avg_wat < 55 {
                                cap_f *= ((avg_wat as f64) / 55.0).clamp(0.30, 1.0);
                            }
                            if let Some(bio) = ctx.world.biospheres.get(&wp_region) {
                                let mut any_crops = 0u32;
                                let mut ripe_crops = 0u32;
                                let mut bio_sum = 0u32;
                                for c in &bio.cells {
                                    if c.organism == OrganismKind::GrainCrop && c.biomass > 0 {
                                        any_crops += 1;
                                        bio_sum += c.biomass as u32;
                                        if c.biomass >= 60 {
                                            ripe_crops += 1;
                                        }
                                    }
                                }
                                if any_crops == 0 {
                                    cap_f *= 0.35;
                                } else {
                                    let avg_bio = (bio_sum as f64) / (any_crops as f64);
                                    let health_mult =
                                        (0.55 + (avg_bio / 180.0) * 0.45).clamp(0.45, 1.0);
                                    let cov_mult =
                                        ((ripe_crops as f64) / 16.0).clamp(0.50, 1.0);
                                    cap_f *= health_mult * 0.60 + cov_mult * 0.40;
                                }
                            }
                            if let Some(rm) = ctx.world.region_river_metrics.get(&wp_region) {
                                if rm.water_flow < 0.65 {
                                    cap_f *= (rm.water_flow / 0.65).clamp(0.35, 1.0);
                                }
                                if rm.effluent > 0.35 {
                                    let eff_pen =
                                        ((rm.effluent - 0.35) / 0.65).clamp(0.0, 1.0) * 0.40;
                                    cap_f *= 1.0 - eff_pen;
                                }
                            }
                            let cap = cap_f.round() as u32;
                            let extracted = desired.min(cap);
                            if extracted > 0 {
                                let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                                inv.add(CommodityKind::Grain, extracted);
                                inv.extracted_total =
                                    inv.extracted_total.saturating_add(extracted as u64);
                                ctx.world.global_conservation.extracted = ctx
                                    .world
                                    .global_conservation
                                    .extracted
                                    .saturating_add(extracted as u64);
                                produced = extracted;
                            } else {
                                stall_msg =
                                    Some("soil fertility / ecology / river too degraded".to_string());
                            }
                        }
                        WorkplaceKind::Sawmill => {
                            let timber_tiles =
                                count_nearby_timber_tiles(&ctx.world.worldmap, ax, ay);
                            if timber_tiles == 0 {
                                stall_msg =
                                    Some("no hardwood timber within 24 tiles".to_string());
                            } else {
                                let cap = (timber_tiles / 3).max(1);
                                let extracted = desired.min(cap);
                                let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                                inv.add(CommodityKind::Timber, extracted);
                                inv.extracted_total =
                                    inv.extracted_total.saturating_add(extracted as u64);
                                ctx.world.global_conservation.extracted = ctx
                                    .world
                                    .global_conservation
                                    .extracted
                                    .saturating_add(extracted as u64);
                                produced = extracted;
                            }
                        }
                        WorkplaceKind::PasturePen => {
                            let herd_heads =
                                sum_nearby_herd_heads(&ctx.world.worldmap, ax, ay);
                            if herd_heads == 0 {
                                stall_msg = Some("no livestock herds within 36 tiles".to_string());
                            } else {
                                let cap = (herd_heads / 10).max(1);
                                let extracted = desired.min(cap);
                                let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                                inv.add(CommodityKind::Livestock, extracted);
                                inv.extracted_total =
                                    inv.extracted_total.saturating_add(extracted as u64);
                                ctx.world.global_conservation.extracted = ctx
                                    .world
                                    .global_conservation
                                    .extracted
                                    .saturating_add(extracted as u64);
                                produced = extracted;
                            }
                        }

                        // Service Buildings: civic services, zero thin-air commodities
                        WorkplaceKind::ScribeHall
                        | WorkplaceKind::WellPump
                        | WorkplaceKind::Bazaar => {
                            produced = desired.min(4);
                        }

                        // Multi-Input Processors: strictly consume from region_inventories[rid] — NEVER thin air!
                        WorkplaceKind::Foundry => {
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            let avail_ore = inv.get(CommodityKind::IronOre);
                            let avail_ingot = inv.get(CommodityKind::IronIngot);
                            let avail_coal = inv.get(CommodityKind::Coal);
                            let avail_timber = inv.get(CommodityKind::Timber);
                            let tools_worn = tools_worn_by_region
                                .get(&wp_region)
                                .copied()
                                .unwrap_or(0);
                            if avail_ore == 0 {
                                // Late-game Urban Scrap Reclamation: strictly recycles metallic scrap
                                // from real worn-out Tools in mature late-era cities after seams deplete
                                if tick >= 1200
                                    && region_pop >= 40
                                    && avail_ingot < 8
                                    && !scrap_reclaimed_regions.contains(&wp_region)
                                    && tools_worn >= 2
                                {
                                    let needs_cu = grid_by_region.contains_key(&wp_region)
                                        && inv.get(CommodityKind::CopperOre) == 0
                                        && inv.get(CommodityKind::CopperWire) < 4
                                        && (tick / 12) % 2 == 1;
                                    let reclaimed_comm = if needs_cu {
                                        CommodityKind::CopperOre
                                    } else {
                                        CommodityKind::IronIngot
                                    };
                                    inv.add(reclaimed_comm, 1);
                                    inv.processed_total = inv.processed_total.saturating_add(1);
                                    ctx.world.global_conservation.processed_out = ctx
                                        .world
                                        .global_conservation
                                        .processed_out
                                        .saturating_add(1);
                                    scrap_reclaimed_regions.insert(wp_region);
                                    produced = 1;
                                    custom_log = Some(format!(
                                        "t{tick}: urban scrap reclamation recovered 1 {} from worn tools",
                                        reclaimed_comm.code()
                                    ));
                                } else {
                                    stall_msg = Some("missing iron_ore".to_string());
                                }
                            } else if avail_coal > 0 {
                                let made = desired.min(avail_ore).min(avail_coal.saturating_mul(2));
                                let fuel_need = made.div_ceil(2);
                                inv.take_up_to(CommodityKind::IronOre, made);
                                inv.take_up_to(CommodityKind::Coal, fuel_need);
                                inv.add(CommodityKind::IronIngot, made);
                                inv.processed_total =
                                    inv.processed_total.saturating_add(made as u64);
                                ctx.world.global_conservation.processed_in = ctx
                                    .world
                                    .global_conservation
                                    .processed_in
                                    .saturating_add((made + fuel_need) as u64);
                                ctx.world.global_conservation.processed_out = ctx
                                    .world
                                    .global_conservation
                                    .processed_out
                                    .saturating_add(made as u64);
                                produced = made;
                            } else if avail_timber > 0 {
                                let half_desired = (desired / 2).max(1);
                                let made = half_desired
                                    .min(avail_ore)
                                    .min(avail_timber.saturating_mul(2));
                                let fuel_need = made.div_ceil(2);
                                inv.take_up_to(CommodityKind::IronOre, made);
                                inv.take_up_to(CommodityKind::Timber, fuel_need);
                                inv.add(CommodityKind::IronIngot, made);
                                inv.processed_total =
                                    inv.processed_total.saturating_add(made as u64);
                                ctx.world.global_conservation.processed_in = ctx
                                    .world
                                    .global_conservation
                                    .processed_in
                                    .saturating_add((made + fuel_need) as u64);
                                ctx.world.global_conservation.processed_out = ctx
                                    .world
                                    .global_conservation
                                    .processed_out
                                    .saturating_add(made as u64);
                                produced = made;
                            } else {
                                stall_msg = Some("missing fuel (coal/timber)".to_string());
                            }
                        }
                        WorkplaceKind::Workshop => {
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            let avail_cu = inv.get(CommodityKind::CopperOre);
                            let cur_wire = inv.get(CommodityKind::CopperWire);
                            let avail_ingot = inv.get(CommodityKind::IronIngot);
                            let avail_ore = inv.get(CommodityKind::IronOre);
                            let avail_timber = inv.get(CommodityKind::Timber);
                            let cur_tools = inv.get(CommodityKind::Tools);
                            let avail_salvage = inv.get(CommodityKind::SalvageAlloy);
                            let tools_worn = tools_worn_by_region
                                .get(&wp_region)
                                .copied()
                                .unwrap_or(0);

                            let tools_cap = (100u32
                                + active_ind_cnt.saturating_mul(20)
                                + extra_storage.saturating_mul(40))
                            .max(120);
                            let wire_cap = (60u32
                                + total_power_grids.saturating_mul(40)
                                + extra_storage.saturating_mul(20))
                            .max(80);
                            let tools_urgent = cur_tools < active_ind_cnt.saturating_mul(3);
                            let fuel_comm = if inv.get(CommodityKind::Coal) > 0 {
                                Some(CommodityKind::Coal)
                            } else if avail_timber > 0 {
                                Some(CommodityKind::Timber)
                            } else {
                                None
                            };
                            let salvage_reclaim_urgent = tools_urgent
                                && avail_ingot == 0
                                && avail_ore == 0
                                && avail_salvage >= 2
                                && fuel_comm.is_some();

                            if tools_urgent && avail_ingot > 0 && avail_timber > 0 {
                                // Priority 1: forge Tools before CopperWire when regional tools run thin
                                let tool_room = tools_cap.saturating_sub(cur_tools).max(1);
                                let made =
                                    desired.min(avail_ingot).min(avail_timber).min(tool_room);
                                if made > 0 {
                                    inv.take_up_to(CommodityKind::IronIngot, made);
                                    inv.take_up_to(CommodityKind::Timber, made);
                                    inv.add(CommodityKind::Tools, made);
                                    inv.processed_total =
                                        inv.processed_total.saturating_add(made as u64);
                                    ctx.world.global_conservation.processed_in = ctx
                                        .world
                                        .global_conservation
                                        .processed_in
                                        .saturating_add((made * 2) as u64);
                                    ctx.world.global_conservation.processed_out = ctx
                                        .world
                                        .global_conservation
                                        .processed_out
                                        .saturating_add(made as u64);
                                    produced = made;
                                }
                            } else if salvage_reclaim_urgent {
                                // Priority 1b: when tools are urgently short and no iron exists,
                                // reclaim SalvageAlloy -> IronIngot BEFORE drawing CopperWire.
                                if let Some(fc) = fuel_comm {
                                    let fuel_avail = inv.get(fc);
                                    let max_by_salvage = (avail_salvage / 2).max(1);
                                    let made = desired
                                        .min(max_by_salvage)
                                        .min(fuel_avail.saturating_mul(2))
                                        .max(1)
                                        .min(avail_salvage);
                                    let fuel_need = made.div_ceil(2);
                                    if made > 0 && fuel_avail >= fuel_need {
                                        inv.take_up_to(CommodityKind::SalvageAlloy, made);
                                        inv.take_up_to(fc, fuel_need);
                                        inv.add(CommodityKind::IronIngot, made);
                                        inv.processed_total =
                                            inv.processed_total.saturating_add(made as u64);
                                        ctx.world.global_conservation.processed_in = ctx
                                            .world
                                            .global_conservation
                                            .processed_in
                                            .saturating_add((made + fuel_need) as u64);
                                        ctx.world.global_conservation.processed_out = ctx
                                            .world
                                            .global_conservation
                                            .processed_out
                                            .saturating_add(made as u64);
                                        produced = made;
                                        custom_log = Some(format!(
                                            "t{tick}: {active_workers} workers reclaimed {made} iron_ingot from salvage_alloy (urgent tools)"
                                        ));
                                    }
                                }
                            } else if avail_cu >= 2 && cur_wire < wire_cap && fuel_comm.is_some() {
                                if let Some(fc) = fuel_comm {
                                    let fuel_avail = inv.get(fc);
                                    let wire_room = wire_cap.saturating_sub(cur_wire).max(1);
                                    let made = desired
                                        .min(avail_cu)
                                        .min(fuel_avail.saturating_mul(2))
                                        .min(wire_room);
                                    if made > 0 {
                                        let fuel_need = made.div_ceil(2);
                                        inv.take_up_to(CommodityKind::CopperOre, made);
                                        inv.take_up_to(fc, fuel_need);
                                        inv.add(CommodityKind::CopperWire, made);
                                        inv.processed_total =
                                            inv.processed_total.saturating_add(made as u64);
                                        ctx.world.global_conservation.processed_in = ctx
                                            .world
                                            .global_conservation
                                            .processed_in
                                            .saturating_add((made + fuel_need) as u64);
                                        ctx.world.global_conservation.processed_out = ctx
                                            .world
                                            .global_conservation
                                            .processed_out
                                            .saturating_add(made as u64);
                                        produced = made;
                                        custom_log = Some(format!(
                                            "t{tick}: {active_workers} workers drew {made} copper_wire"
                                        ));
                                    }
                                }
                            } else if avail_ingot == 0
                                && avail_ore == 0
                                && avail_salvage >= 2
                                && fuel_comm.is_some()
                            {
                                if let Some(fc) = fuel_comm {
                                    let fuel_avail = inv.get(fc);
                                    let max_by_salvage = (avail_salvage / 2).max(1);
                                    let made = desired
                                        .min(max_by_salvage)
                                        .min(fuel_avail.saturating_mul(2))
                                        .max(1)
                                        .min(avail_salvage);
                                    let fuel_need = made.div_ceil(2);
                                    if made > 0 && fuel_avail >= fuel_need {
                                        inv.take_up_to(CommodityKind::SalvageAlloy, made);
                                        inv.take_up_to(fc, fuel_need);
                                        inv.add(CommodityKind::IronIngot, made);
                                        inv.processed_total =
                                            inv.processed_total.saturating_add(made as u64);
                                        ctx.world.global_conservation.processed_in = ctx
                                            .world
                                            .global_conservation
                                            .processed_in
                                            .saturating_add((made + fuel_need) as u64);
                                        ctx.world.global_conservation.processed_out = ctx
                                            .world
                                            .global_conservation
                                            .processed_out
                                            .saturating_add(made as u64);
                                        produced = made;
                                        custom_log = Some(format!(
                                            "t{tick}: {active_workers} workers reclaimed {made} iron_ingot from salvage_alloy"
                                        ));
                                    }
                                }
                            } else if tick >= 1200
                                && avail_ore == 0
                                && avail_ingot < 8
                                && avail_salvage == 0
                                && region_pop >= 40
                                && !scrap_reclaimed_regions.contains(&wp_region)
                                && tools_worn >= 2
                                && (avail_ingot == 0 || avail_timber == 0)
                            {
                                // Late-game circular Urban Scrap Reclamation from real worn-out Tools
                                let needs_cu = grid_by_region.contains_key(&wp_region)
                                    && avail_cu == 0
                                    && cur_wire < 4
                                    && (tick / 12) % 2 == 1;
                                let reclaimed_comm = if needs_cu {
                                    CommodityKind::CopperOre
                                } else {
                                    CommodityKind::IronIngot
                                };
                                inv.add(reclaimed_comm, 1);
                                inv.processed_total = inv.processed_total.saturating_add(1);
                                ctx.world.global_conservation.processed_out = ctx
                                    .world
                                    .global_conservation
                                    .processed_out
                                    .saturating_add(1);
                                scrap_reclaimed_regions.insert(wp_region);
                                produced = 1;
                                custom_log = Some(format!(
                                    "t{tick}: urban scrap reclamation recovered 1 {} from worn tools",
                                    reclaimed_comm.code()
                                ));
                            } else if cur_tools >= tools_cap {
                                if avail_cu >= 2 && cur_wire < wire_cap && fuel_comm.is_none() {
                                    stall_msg = Some("missing fuel for copper_wire".to_string());
                                } else {
                                    custom_log =
                                        Some(format!("t{tick}: warehouse tools full ({tools_cap}+)"));
                                }
                            } else {
                                let tool_room = tools_cap.saturating_sub(cur_tools);
                                let made =
                                    desired.min(avail_ingot).min(avail_timber).min(tool_room);
                                if made > 0 {
                                    inv.take_up_to(CommodityKind::IronIngot, made);
                                    inv.take_up_to(CommodityKind::Timber, made);
                                    inv.add(CommodityKind::Tools, made);
                                    inv.processed_total =
                                        inv.processed_total.saturating_add(made as u64);
                                    ctx.world.global_conservation.processed_in = ctx
                                        .world
                                        .global_conservation
                                        .processed_in
                                        .saturating_add((made * 2) as u64);
                                    ctx.world.global_conservation.processed_out = ctx
                                        .world
                                        .global_conservation
                                        .processed_out
                                        .saturating_add(made as u64);
                                    produced = made;
                                } else if avail_cu >= 2 && cur_wire < wire_cap && fuel_comm.is_none()
                                {
                                    stall_msg = Some("missing fuel for copper_wire".to_string());
                                } else if avail_ingot == 0
                                    && avail_ore == 0
                                    && avail_salvage >= 2
                                    && fuel_comm.is_none()
                                {
                                    stall_msg = Some(
                                        "missing fuel for salvage reclamation".to_string(),
                                    );
                                } else {
                                    stall_msg = Some(
                                        "missing iron_ingot or timber for tools".to_string(),
                                    );
                                }
                            }
                        }
                        WorkplaceKind::Bakery => {
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            let cur_bread = inv.get(CommodityKind::Bread);
                            let bread_cap = (120u32
                                + region_pop.saturating_mul(2)
                                + extra_storage.saturating_mul(120))
                            .max(180);
                            if cur_bread >= bread_cap {
                                custom_log =
                                    Some(format!("t{tick}: warehouse bread full ({bread_cap}+)"));
                            } else {
                                let raw_grain = inv.get(CommodityKind::Grain);
                                let avail_grain = if cur_bread >= 20 {
                                    raw_grain.saturating_sub(20)
                                } else {
                                    raw_grain
                                };
                                let room = bread_cap.saturating_sub(cur_bread);
                                let made = desired.min(avail_grain).min(room);
                                if made > 0 {
                                    inv.take_up_to(CommodityKind::Grain, made);
                                    inv.add(CommodityKind::Bread, made);
                                    inv.processed_total =
                                        inv.processed_total.saturating_add(made as u64);
                                    ctx.world.global_conservation.processed_in = ctx
                                        .world
                                        .global_conservation
                                        .processed_in
                                        .saturating_add(made as u64);
                                    ctx.world.global_conservation.processed_out = ctx
                                        .world
                                        .global_conservation
                                        .processed_out
                                        .saturating_add(made as u64);
                                    produced = made;
                                } else if raw_grain == 0 {
                                    stall_msg = Some("missing grain".to_string());
                                } else {
                                    custom_log = Some(format!(
                                        "t{tick}: holding 20 grain reserve for apothecary/exports"
                                    ));
                                }
                            }
                        }
                        WorkplaceKind::Kiln => {
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            let cur_brick = inv.get(CommodityKind::ClayBrick);
                            let brick_cap = (120u32
                                + region_pop.saturating_mul(2)
                                + extra_storage.saturating_mul(100))
                            .max(180);
                            if cur_brick >= brick_cap {
                                custom_log = Some(format!(
                                    "t{tick}: warehouse clay_brick full ({brick_cap}+)"
                                ));
                            } else {
                                let raw_clay = inv.get(CommodityKind::Clay);
                                let avail_clay = if cur_brick >= 20 {
                                    raw_clay.saturating_sub(12)
                                } else {
                                    raw_clay
                                };
                                let fuel_comm = if inv.get(CommodityKind::Coal) > 0 {
                                    Some(CommodityKind::Coal)
                                } else if inv.get(CommodityKind::Timber) > 0 {
                                    Some(CommodityKind::Timber)
                                } else {
                                    None
                                };
                                if avail_clay > 0 {
                                    if let Some(fc) = fuel_comm {
                                        let room = brick_cap.saturating_sub(cur_brick);
                                        let made = desired
                                            .min(avail_clay)
                                            .min(inv.get(fc).saturating_mul(2))
                                            .min(room);
                                        if made > 0 {
                                            let fuel_need = made.div_ceil(2);
                                            inv.take_up_to(CommodityKind::Clay, made);
                                            inv.take_up_to(fc, fuel_need);
                                            inv.add(CommodityKind::ClayBrick, made);
                                            inv.processed_total =
                                                inv.processed_total.saturating_add(made as u64);
                                            ctx.world.global_conservation.processed_in = ctx
                                                .world
                                                .global_conservation
                                                .processed_in
                                                .saturating_add((made + fuel_need) as u64);
                                            ctx.world.global_conservation.processed_out = ctx
                                                .world
                                                .global_conservation
                                                .processed_out
                                                .saturating_add(made as u64);
                                            produced = made;
                                        }
                                    } else {
                                        stall_msg = Some("missing fuel (coal/timber)".to_string());
                                    }
                                } else if raw_clay == 0 {
                                    stall_msg = Some("missing clay".to_string());
                                } else {
                                    custom_log = Some(format!("t{tick}: holding 12 clay reserve"));
                                }
                            }
                        }
                        WorkplaceKind::Apothecary => {
                            let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                            let made = desired
                                .min(inv.get(CommodityKind::Grain))
                                .min(inv.get(CommodityKind::Salt));
                            if made > 0 {
                                inv.take_up_to(CommodityKind::Grain, made);
                                inv.take_up_to(CommodityKind::Salt, made);
                                inv.add(CommodityKind::HerbalTonic, made);
                                inv.processed_total =
                                    inv.processed_total.saturating_add(made as u64);
                                ctx.world.global_conservation.processed_in = ctx
                                    .world
                                    .global_conservation
                                    .processed_in
                                    .saturating_add((made * 2) as u64);
                                ctx.world.global_conservation.processed_out = ctx
                                    .world
                                    .global_conservation
                                    .processed_out
                                    .saturating_add(made as u64);
                                produced = made;
                            } else {
                                stall_msg = Some("missing grain or salt".to_string());
                            }
                        }
                    }

                    if let Some(reason) = stall_msg {
                        let inv = ctx.world.region_inventories.entry(wp_region).or_default();
                        record_stall(inv, format!("{wp_name}: {reason}"));
                        push_workplace_log(
                            &mut ctx.world.workplaces[widx],
                            format!("t{tick}: {reason}"),
                        );
                    }

                    {
                        let wp = &mut ctx.world.workplaces[widx];
                        wp.output_per_shift = produced;
                        if !is_processor_workplace(wp.kind)
                            && workplace_output_commodity(wp).is_none()
                        {
                            wp.output_stock = wp.output_stock.saturating_add(produced).min(200);
                        }
                        wp.total_produced = wp.total_produced.saturating_add(produced as u64);
                        if let Some(msg) = custom_log {
                            push_workplace_log(wp, msg);
                        } else if produced > 0 {
                            let msg = format!(
                                "t{tick}: {active_workers} workers produced {produced} {}",
                                wp.output_item
                            );
                            push_workplace_log(wp, msg);
                        }
                    }

                    // Learning-by-doing (+1 skill, +2 with a Master >= 70 present),
                    // ALSO level active blueprint's minted_skill_id (unblocking InternalCombustion!),
                    // and refresh emergent_title without downgrading Masters/specialists to base crafts.
                    let worker_snapshot = ctx.world.workplaces[widx].worker_ids.clone();
                    let active_bp_skill_id = bp_info.map(|info| info.minted_skill_id);
                    for wid in worker_snapshot {
                        if let Some(pi) = person_idx_by_id.get(wid as usize).copied().flatten() {
                            let p = &mut ctx.world.people[pi];
                            let cur_lvl = p.skill_level(wp_skill_id);
                            let gain: u8 = if has_master && cur_lvl < 70 { 2 } else { 1 };
                            p.bump_skill(wp_skill_id, gain);
                            if let Some(bp_sid) = active_bp_skill_id {
                                if bp_sid != wp_skill_id {
                                    let bp_cur = p.skill_level(bp_sid);
                                    let bp_gain: u8 =
                                        if (bp_has_master || has_master) && bp_cur < 70 {
                                            2
                                        } else {
                                            1
                                        };
                                    p.bump_skill(bp_sid, bp_gain);
                                }
                            }
                            refresh_person_emergent_title(
                                p,
                                active_bp_skill_id.or(Some(wp_skill_id)),
                                &ctx.world.skill_registry,
                            );
                        }
                    }
                }
            }

            // Claimed Wilderness Seam Extraction (every 12 ticks)
            for seam in &mut ctx.world.worldmap.seams {
                let (Some(aid), Some(orig_rid)) = (seam.claimed_by_actor, seam.claimed_region)
                else {
                    continue;
                };
                if seam.richness_total == 0 {
                    continue;
                }
                let target_rid = if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&orig_rid)
                    .copied()
                    .flatten()
                    == Some(aid)
                {
                    orig_rid
                } else if let Some(cap) = ctx.world.graph.actor_capital_region(aid) {
                    seam.claimed_region = Some(cap);
                    cap
                } else if let Some(first_owned) = ctx.world.graph.actor_regions(aid).into_iter().next() {
                    seam.claimed_region = Some(first_owned);
                    first_owned
                } else {
                    continue;
                };
                let comm = match seam.kind {
                    DEPOSIT_IRON_ORE => Some(CommodityKind::IronOre),
                    DEPOSIT_COPPER_ORE => Some(CommodityKind::CopperOre),
                    DEPOSIT_COAL_SEAM => Some(CommodityKind::Coal),
                    DEPOSIT_CRUDE_OIL_SEEP => Some(CommodityKind::CrudeOil),
                    DEPOSIT_ANCIENT_SALVAGE => Some(CommodityKind::SalvageAlloy),
                    DEPOSIT_LIMESTONE => Some(CommodityKind::Stone),
                    DEPOSIT_CLAY => Some(CommodityKind::Clay),
                    DEPOSIT_BRINE_SALT => Some(CommodityKind::Salt),
                    DEPOSIT_SILICA_SAND => Some(CommodityKind::Stone),
                    _ => None,
                };
                let Some(comm) = comm else {
                    continue;
                };
                let amt = 4u32.min(seam.richness_total);
                if amt == 0 {
                    continue;
                }
                seam.richness_total -= amt;
                let inv = ctx.world.region_inventories.entry(target_rid).or_default();
                inv.add(comm, amt);
                inv.extracted_total = inv.extracted_total.saturating_add(amt as u64);
                ctx.world.global_conservation.extracted = ctx
                    .world
                    .global_conservation
                    .extracted
                    .saturating_add(amt as u64);
            }

            // Subsistence & Winter Heating Sinks (every 12 ticks)
            let mut unheated_winter_regions: BTreeSet<RegionId> = BTreeSet::new();
            for (&rid, &pop_cnt) in &pop_by_region {
                let anchor_elev = anchor_by_region
                    .get(&rid)
                    .map(|&(ax, ay)| ctx.world.worldmap.get_elevation(ax, ay))
                    .unwrap_or(80);
                let inv = ctx.world.region_inventories.entry(rid).or_default();
                let food_need = (pop_cnt / 18).clamp(2, 32);
                let ate_bread = inv.take_up_to(CommodityKind::Bread, food_need);
                let rem_after_bread = food_need.saturating_sub(ate_bread);
                let ate_grain = inv.take_up_to(CommodityKind::Grain, rem_after_bread);
                let rem_after_grain = rem_after_bread.saturating_sub(ate_grain);
                let ate_livestock = inv.take_up_to(CommodityKind::Livestock, rem_after_grain);
                let total_eaten = ate_bread + ate_grain + ate_livestock;
                if total_eaten > 0 {
                    inv.consumed_total = inv.consumed_total.saturating_add(total_eaten as u64);
                    ctx.world.global_conservation.sunk_consumed = ctx
                        .world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(total_eaten as u64);
                }

                if is_winter {
                    let heat_need: u32 = if anchor_elev >= 165 { 3 } else { 2 };
                    let heat_coal = inv.take_up_to(CommodityKind::Coal, heat_need);
                    let heat_wood = inv.take_up_to(
                        CommodityKind::Timber,
                        heat_need.saturating_sub(heat_coal),
                    );
                    let total_heat = heat_coal + heat_wood;
                    if total_heat > 0 {
                        inv.consumed_total = inv.consumed_total.saturating_add(total_heat as u64);
                        ctx.world.global_conservation.sunk_consumed = ctx
                            .world
                            .global_conservation
                            .sunk_consumed
                            .saturating_add(total_heat as u64);
                    }
                    if total_heat < heat_need {
                        unheated_winter_regions.insert(rid);
                        record_stall(
                            inv,
                            "Winter heating shortfall: missing coal/timber (-2 mood)".to_string(),
                        );
                    }
                }
            }
            if !unheated_winter_regions.is_empty() {
                for p in &mut ctx.world.people {
                    if p.alive && unheated_winter_regions.contains(&p.region_id) {
                        p.mood = p.mood.saturating_sub(2).max(-100);
                    }
                }
            }

            // Strictly Conserved Household Coin-Velocity Loop (every 12 ticks):
            // Citizen bazaar spending -> tax remittance to treasury + untaxed merchant receipts
            // recirculated to local non-striking workers + conserved treasury-funded wage stimulus
            // (Hume domestic wage inflation when cash-flush). Zero thin-air coin is created.
            let all_rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
            let mut owned_regions_count: BTreeMap<ActorId, u32> = BTreeMap::new();
            let mut actor_has_positive_tax: BTreeMap<ActorId, bool> = BTreeMap::new();
            for &rid in &all_rids {
                if let Some(owner) = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                {
                    *owned_regions_count.entry(owner).or_insert(0) += 1;
                    let rtax = ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.15);
                    let entry = actor_has_positive_tax.entry(owner).or_insert(false);
                    if rtax > 0.0 {
                        *entry = true;
                    }
                }
            }

            // 1. Citizens spend at the local Bazaar directly out of their coin_savings
            let mut bazaar_spending_cents_by_region: BTreeMap<RegionId, i64> = BTreeMap::new();
            let mut residents_by_region: BTreeMap<RegionId, Vec<(usize, u32)>> = BTreeMap::new();
            for (pi, p) in ctx.world.people.iter_mut().enumerate() {
                if !p.alive {
                    continue;
                }
                let bread_spot = bread_spot_by_region
                    .get(&p.region_id)
                    .copied()
                    .unwrap_or_else(|| CommodityKind::Bread.base_price());
                let prev_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                let desired_cents = (bread_spot * 0.35 * 100.0).round() as i64;
                let spend_cents = desired_cents.max(0).min(prev_cents);
                if spend_cents > 0 {
                    p.coin_savings = round2(((prev_cents - spend_cents) as f64) / 100.0);
                    *bazaar_spending_cents_by_region
                        .entry(p.region_id)
                        .or_insert(0) += spend_cents;
                }
                residents_by_region
                    .entry(p.region_id)
                    .or_default()
                    .push((pi, 1));
            }

            // 2. Hume wage-offer pressure + collect non-striking workers & wage offers per region
            let mut wage_offer_sum_by_region: BTreeMap<RegionId, (f64, u32)> = BTreeMap::new();
            let mut active_workers_by_region: BTreeMap<RegionId, BTreeMap<usize, u32>> =
                BTreeMap::new();
            for wp in &mut ctx.world.workplaces {
                let is_stalled_staffed = !wp.worker_ids.is_empty() && wp.output_per_shift == 0;
                if let Some(owner) = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&wp.region_id)
                    .copied()
                    .flatten()
                {
                    if let Some(curr) = ctx.world.currencies.get(&owner) {
                        if curr.treasury_coin > 2000.0 && !is_stalled_staffed {
                            wp.wage_offer = wp.wage_offer.saturating_add(1).min(45);
                        } else if curr.treasury_coin < 120.0 {
                            wp.wage_offer = wp.wage_offer.saturating_sub(1).max(8);
                        }
                    }
                }
                let entry = wage_offer_sum_by_region
                    .entry(wp.region_id)
                    .or_insert((0.0, 0));
                entry.0 += wp.wage_offer as f64;
                entry.1 += 1;
                if striking_wp_ids.contains(&wp.id) || wp.striking_until_tick > tick {
                    continue;
                }
                // Idle stalled mines / zero-output workplaces get 0.25x payroll weight so they never soak up city payroll
                let eff_mult = if wp.output_per_shift > 0 { 1.0 } else { 0.25 };
                let weight = ((wp.wage_offer as f64) * eff_mult).round().max(1.0) as u32;
                let worker_map = active_workers_by_region.entry(wp.region_id).or_default();
                for &wid in &wp.worker_ids {
                    if let Some(pi) = person_idx_by_id.get(wid as usize).copied().flatten() {
                        if ctx.world.people[pi].alive {
                            worker_map
                                .entry(pi)
                                .and_modify(|w| *w = (*w).max(weight))
                                .or_insert(weight);
                        }
                    }
                }
            }

            // 3. Per-region tax remittance, merchant payroll recirculation, and treasury wage stimulus
            for rid in all_rids {
                let bazaar_cents = bazaar_spending_cents_by_region
                    .get(&rid)
                    .copied()
                    .unwrap_or(0);
                let bazaar_spending = round2((bazaar_cents as f64) / 100.0);
                let (w_sum, w_cnt) = wage_offer_sum_by_region.get(&rid).copied().unwrap_or((0.0, 0));
                let avg_wage = if w_cnt > 0 {
                    round2(w_sum / (w_cnt as f64))
                } else {
                    0.0
                };

                let owner = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    .filter(|aid| ctx.world.currencies.contains_key(aid));

                let region_tax_rate = ctx
                    .world
                    .region_taxes
                    .get(&rid)
                    .copied()
                    .unwrap_or(0.15)
                    .clamp(0.0, 0.50);
                let tenure = ctx
                    .world
                    .region_tenure
                    .get(&rid)
                    .copied()
                    .unwrap_or_default();
                let tenure_tax_mult = match tenure {
                    LandTenure::CrownLease => 1.25,
                    LandTenure::GuildCharter => 1.05,
                    LandTenure::Freehold => 0.95,
                    LandTenure::Commons => 0.80,
                };
                let effective_rate = (region_tax_rate * tenure_tax_mult).clamp(0.0, 0.65);
                let tax_cents = if owner.is_some() {
                    ((bazaar_cents as f64) * effective_rate)
                        .round()
                        .clamp(0.0, bazaar_cents as f64) as i64
                } else {
                    0
                };
                let tax_collected = round2((tax_cents as f64) / 100.0);
                if tax_collected > 0.0 {
                    if let Some(owner_id) = owner {
                        if let Some(curr) = ctx.world.currencies.get_mut(&owner_id) {
                            curr.treasury_coin = round2(curr.treasury_coin + tax_collected);
                        }
                    }
                }

                // Recirculate untaxed merchant receipts directly to local non-striking workers
                let merchant_payroll = round2(((bazaar_cents - tax_cents).max(0) as f64) / 100.0);
                let workers: Vec<(usize, u32)> = active_workers_by_region
                    .get(&rid)
                    .map(|m| m.iter().map(|(&pi, &w)| (pi, w)).collect())
                    .unwrap_or_default();
                let absorbed_merchant =
                    distribute_coin_to_people(&mut ctx.world.people, &workers, merchant_payroll);
                let unabsorbed_merchant = round2((merchant_payroll - absorbed_merchant).max(0.0));
                if unabsorbed_merchant > 0.0 {
                    if let Some(owner_id) = owner {
                        if let Some(curr) = ctx.world.currencies.get_mut(&owner_id) {
                            curr.treasury_coin = round2(curr.treasury_coin + unabsorbed_merchant);
                        }
                    } else if let Some(residents) = residents_by_region.get(&rid) {
                        distribute_coin_to_people(
                            &mut ctx.world.people,
                            residents,
                            unabsorbed_merchant,
                        );
                    }
                }

                // Strictly conserved treasury-funded civic wage stimulus / Hume domestic wage inflation
                let mut absorbed_stim = 0.0;
                if let Some(owner_id) = owner {
                    if !workers.is_empty() {
                        let owner_treasury = ctx
                            .world
                            .currencies
                            .get(&owner_id)
                            .map(|c| c.treasury_coin)
                            .unwrap_or(0.0);
                        let has_tax = actor_has_positive_tax
                            .get(&owner_id)
                            .copied()
                            .unwrap_or(true);
                        if owner_treasury > 250.0 && (has_tax || owner_treasury > 600.0) {
                            let reg_cnt = owned_regions_count
                                .get(&owner_id)
                                .copied()
                                .unwrap_or(1)
                                .max(1) as f64;
                            let worker_cnt = workers.len() as f64;
                            let max_draw = (owner_treasury - 250.0).max(0.0);
                            let desired_stim = round2(
                                (((owner_treasury - 250.0) * 0.015) / reg_cnt)
                                    .clamp(0.0, worker_cnt * 4.0)
                                    .min(max_draw),
                            );
                            if desired_stim > 0.0 {
                                absorbed_stim = distribute_coin_to_people(
                                    &mut ctx.world.people,
                                    &workers,
                                    desired_stim,
                                );
                                if absorbed_stim > 0.0 {
                                    if let Some(curr) = ctx.world.currencies.get_mut(&owner_id) {
                                        curr.treasury_coin =
                                            round2((curr.treasury_coin - absorbed_stim).max(0.0));
                                    }
                                }
                            }
                        }
                    }
                }

                let total_wages_paid = round2(absorbed_merchant + absorbed_stim);
                let avg_savings = if let Some(residents) = residents_by_region.get(&rid) {
                    if !residents.is_empty() {
                        let s_sum: f64 = residents
                            .iter()
                            .map(|&(pi, _)| ctx.world.people[pi].coin_savings)
                            .sum();
                        round2(s_sum / (residents.len() as f64))
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                let (prev_out, prev_in) = ctx
                    .world
                    .household_economies
                    .get(&rid)
                    .map(|h| (h.brain_drain_out, h.brain_drain_in))
                    .unwrap_or((0, 0));
                let striking_workplaces = striking_count_by_region.get(&rid).copied().unwrap_or(0);
                ctx.world.household_economies.insert(
                    rid,
                    HouseholdEconomySummary {
                        region_id: rid,
                        avg_wage,
                        total_wages_paid,
                        bazaar_spending,
                        tax_collected,
                        avg_savings,
                        striking_workplaces,
                        brain_drain_out: prev_out,
                        brain_drain_in: prev_in,
                    },
                );
            }

            // Power Grid Upkeep Sink (every 36 ticks): consume 1 CopperWire (fallback 2 CopperOre)
            if tick % 36 == 0 {
                let grid_rids: Vec<RegionId> = ctx.world.power_grids.keys().copied().collect();
                for rid in grid_rids {
                    let gen_w = ctx
                        .world
                        .power_grids
                        .get(&rid)
                        .map(|g| g.generated_watts)
                        .unwrap_or(0);
                    if gen_w == 0 {
                        continue;
                    }
                    let inv = ctx.world.region_inventories.entry(rid).or_default();
                    let copper_used = if inv.try_take(CommodityKind::CopperWire, 1) {
                        1u32
                    } else if inv.try_take(CommodityKind::CopperOre, 2) {
                        2u32
                    } else {
                        0u32
                    };
                    if copper_used > 0 {
                        inv.consumed_total = inv.consumed_total.saturating_add(copper_used as u64);
                        ctx.world.global_conservation.sunk_consumed = ctx
                            .world
                            .global_conservation
                            .sunk_consumed
                            .saturating_add(copper_used as u64);
                        if let Some(grid) = ctx.world.power_grids.get_mut(&rid) {
                            crate::tech_v2::recompute_grid_losses(grid);
                        }
                    } else {
                        record_stall(
                            inv,
                            "Power Grid: missing copper_wire/copper_ore upkeep (line losses elevated)"
                                .to_string(),
                        );
                        if let Some(grid) = ctx.world.power_grids.get_mut(&rid) {
                            crate::tech_v2::recompute_grid_losses(grid);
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

            // Mirror every commodity workplace's output_stock & input_stock to real RegionInventory
            for wp in &mut ctx.world.workplaces {
                if let Some(inv) = ctx.world.region_inventories.get(&wp.region_id) {
                    if let Some(out_c) = workplace_output_commodity(wp) {
                        wp.output_stock = inv.get(out_c).min(200);
                    }
                    if let Some(in_c) = wp.input_item.as_deref().and_then(CommodityKind::parse) {
                        wp.input_stock = inv.get(in_c).min(80);
                    }
                }
            }
        }

        // 2b. Master-Artisan Brain Drain (every 48 ticks)
        if tick > 0 && tick % 48 == 0 {
            let levy_members: BTreeSet<u32> = ctx
                .world
                .levies
                .iter()
                .filter(|lv| lv.status != LevyStatus::Demobilized)
                .flat_map(|lv| lv.member_person_ids.iter().copied())
                .collect();

            let mut scores: BTreeMap<RegionId, f64> = BTreeMap::new();
            for &rid in ctx.world.graph.regions.keys() {
                let avg_wage = ctx
                    .world
                    .household_economies
                    .get(&rid)
                    .map(|h| h.avg_wage)
                    .unwrap_or_else(|| {
                        let mut sum = 0.0;
                        let mut cnt = 0u32;
                        for wp in &ctx.world.workplaces {
                            if wp.region_id == rid {
                                sum += wp.wage_offer as f64;
                                cnt += 1;
                            }
                        }
                        if cnt > 0 {
                            round2(sum / (cnt as f64))
                        } else {
                            0.0
                        }
                    });
                let tenure = ctx
                    .world
                    .region_tenure
                    .get(&rid)
                    .copied()
                    .unwrap_or_default();
                let tenure_tax_mult = match tenure {
                    LandTenure::CrownLease => 1.25,
                    LandTenure::GuildCharter => 1.05,
                    LandTenure::Freehold => 0.95,
                    LandTenure::Commons => 0.80,
                };
                let region_tax_rate = ctx
                    .world
                    .region_taxes
                    .get(&rid)
                    .copied()
                    .unwrap_or(0.15)
                    .clamp(0.0, 0.50);
                let effective_tax = (region_tax_rate * tenure_tax_mult).clamp(0.0, 0.65);
                let bread_spot = ctx
                    .world
                    .commodity_markets
                    .get(&rid)
                    .and_then(|m| m.get(&CommodityKind::Bread))
                    .map(|q| q.spot_price)
                    .unwrap_or_else(|| CommodityKind::Bread.base_price());
                let real_after_tax_wage =
                    (avg_wage * (1.0 - effective_tax)) / bread_spot.max(0.5);

                let mut striking_wps = 0u32;
                let mut staffed_wps = 0u32;
                let mut zero_out_staffed_wps = 0u32;
                for wp in &ctx.world.workplaces {
                    if wp.region_id != rid {
                        continue;
                    }
                    if wp.striking_until_tick > tick {
                        striking_wps += 1;
                    }
                    if !wp.worker_ids.is_empty() {
                        staffed_wps += 1;
                        if wp.output_per_shift == 0 {
                            zero_out_staffed_wps += 1;
                        }
                    }
                }
                let strike_penalty = (striking_wps as f64) * 3.0;
                let zero_out_penalty = if staffed_wps > 0 {
                    ((zero_out_staffed_wps as f64) / (staffed_wps as f64)) * 4.0
                } else {
                    0.0
                };
                let freehold_bonus = if tenure == LandTenure::Freehold {
                    6.0
                } else {
                    0.0
                };
                let bread_stock = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| inv.get(CommodityKind::Bread))
                    .unwrap_or(0);
                let bread_bonus = if bread_stock >= 20 { 4.0 } else { 0.0 };
                let score = round2(
                    (real_after_tax_wage + freehold_bonus + bread_bonus
                        - strike_penalty
                        - zero_out_penalty)
                        .max(0.0),
                );
                scores.insert(rid, score);
            }

            let owned_rids: Vec<(RegionId, ActorId)> = ctx
                .world
                .graph
                .region_controller
                .iter()
                .filter_map(|(&rid, &owner)| owner.map(|aid| (rid, aid)))
                .collect();

            for (rid, aid) in owned_rids {
                let src_score = scores.get(&rid).copied().unwrap_or(0.0);
                let mut best_dest: Option<(f64, RegionId, ActorId)> = None;
                for &(c_from, c_to) in &ctx.world.built_corridors {
                    let dest_rid = if c_from == rid {
                        c_to
                    } else if c_to == rid {
                        c_from
                    } else {
                        continue;
                    };
                    if dest_rid == rid {
                        continue;
                    }
                    let Some(dest_owner) = ctx
                        .world
                        .graph
                        .region_controller
                        .get(&dest_rid)
                        .copied()
                        .flatten()
                    else {
                        continue;
                    };
                    if dest_owner == aid || !ctx.world.actor_knows_actor(aid, dest_owner) {
                        continue;
                    }
                    let dest_score = scores.get(&dest_rid).copied().unwrap_or(0.0);
                    if dest_score >= src_score + 5.0 {
                        let better = match best_dest {
                            None => true,
                            Some((bs, br, _)) => {
                                dest_score > bs
                                    || ((dest_score - bs).abs() < 1e-9 && dest_rid < br)
                            }
                        };
                        if better {
                            best_dest = Some((dest_score, dest_rid, dest_owner));
                        }
                    }
                }

                let Some((dest_score, dest_rid, dest_owner)) = best_dest else {
                    continue;
                };

                // Pick at most 1 unhappy/underpaid Master citizen in rid not in an active levy
                let candidate_idx = ctx
                    .world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        p.alive
                            && p.region_id == rid
                            && !levy_members.contains(&p.id)
                            && (p.mood < -5 || p.coin_savings < 6.0)
                            && p.skills.iter().map(|&(_, lvl)| lvl).max().unwrap_or(0) >= 65
                    })
                    .min_by_key(|(_, p)| {
                        let top_lvl = p.skills.iter().map(|&(_, lvl)| lvl).max().unwrap_or(0);
                        (std::cmp::Reverse(top_lvl), p.id)
                    })
                    .map(|(pi, _)| pi);

                let Some(pi) = candidate_idx else {
                    continue;
                };

                let (pid, pname, old_wp_id, top_skill_id) = {
                    let p = &ctx.world.people[pi];
                    (
                        p.id,
                        p.name.clone(),
                        p.workplace_id,
                        p.top_skill().map(|(sid, _)| sid),
                    )
                };

                if let Some(old_wid) = old_wp_id {
                    if let Some(old_wp) =
                        ctx.world.workplaces.iter_mut().find(|w| w.id == old_wid)
                    {
                        old_wp.worker_ids.retain(|&w| w != pid);
                    }
                }

                let (dest_ax, dest_ay) = ctx
                    .world
                    .worldmap
                    .settlement_anchor(dest_rid)
                    .map(|a| (a.x, a.y))
                    .unwrap_or((128, 128));
                let dest_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&dest_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| dest_rid.to_string());

                // Assign to matching workplace in dest_rid (prefer same skill with room, then highest wage)
                let dest_widx = ctx
                    .world
                    .workplaces
                    .iter()
                    .enumerate()
                    .filter(|(_, wp)| {
                        wp.region_id == dest_rid
                            && top_skill_id == Some(wp.primary_skill_id)
                            && wp.worker_ids.len() < wp.max_workers as usize
                    })
                    .max_by_key(|(_, wp)| (wp.wage_offer, std::cmp::Reverse(wp.id)))
                    .map(|(wi, _)| wi)
                    .or_else(|| {
                        ctx.world
                            .workplaces
                            .iter()
                            .enumerate()
                            .filter(|(_, wp)| {
                                wp.region_id == dest_rid
                                    && top_skill_id == Some(wp.primary_skill_id)
                            })
                            .max_by_key(|(_, wp)| (wp.wage_offer, std::cmp::Reverse(wp.id)))
                            .map(|(wi, _)| wi)
                    })
                    .or_else(|| {
                        ctx.world
                            .workplaces
                            .iter()
                            .enumerate()
                            .filter(|(_, wp)| {
                                wp.region_id == dest_rid
                                    && wp.worker_ids.len() < wp.max_workers as usize
                            })
                            .max_by_key(|(_, wp)| (wp.wage_offer, std::cmp::Reverse(wp.id)))
                            .map(|(wi, _)| wi)
                    })
                    .or_else(|| {
                        ctx.world
                            .workplaces
                            .iter()
                            .enumerate()
                            .filter(|(_, wp)| wp.region_id == dest_rid)
                            .max_by_key(|(_, wp)| (wp.wage_offer, std::cmp::Reverse(wp.id)))
                            .map(|(wi, _)| wi)
                    });

                let assigned = if let Some(dwi) = dest_widx {
                    let wp = &mut ctx.world.workplaces[dwi];
                    if !wp.worker_ids.contains(&pid) {
                        if wp.worker_ids.len() >= wp.max_workers as usize {
                            wp.max_workers = wp.max_workers.saturating_add(1).min(12);
                        }
                        wp.worker_ids.push(pid);
                    }
                    Some((
                        wp.id,
                        format!("{} at {}", wp.kind.work_verb(), wp.name),
                    ))
                } else {
                    None
                };

                {
                    let p = &mut ctx.world.people[pi];
                    p.region_id = dest_rid;
                    p.home_wx = dest_ax;
                    p.home_wy = dest_ay;
                    p.world_x = dest_ax as f32;
                    p.world_y = dest_ay as f32;
                    if let Some((new_wid, label)) = assigned {
                        p.workplace_id = Some(new_wid);
                        p.activity_label = label;
                    } else {
                        p.workplace_id = None;
                    }
                    p.log_event(
                        tick,
                        format!("Emigrated to {dest_name} seeking better wages and liberty"),
                    );
                }

                {
                    let src_he = ctx
                        .world
                        .household_economies
                        .entry(rid)
                        .or_insert_with(|| HouseholdEconomySummary {
                            region_id: rid,
                            ..Default::default()
                        });
                    src_he.brain_drain_out = src_he.brain_drain_out.saturating_add(1);
                }
                {
                    let dst_he = ctx
                        .world
                        .household_economies
                        .entry(dest_rid)
                        .or_insert_with(|| HouseholdEconomySummary {
                            region_id: dest_rid,
                            ..Default::default()
                        });
                    dst_he.brain_drain_in = dst_he.brain_drain_in.saturating_add(1);
                }
                ctx.world.brain_drain_total = ctx.world.brain_drain_total.saturating_add(1);

                ctx.bus.emit(
                    tick,
                    "workplaces_v2",
                    EventKind::CitizenMilestone,
                    dest_rid,
                    vec![rid, aid, dest_owner],
                    serde_json::json!({
                        "kind": "master_brain_drain",
                        "person_id": pid,
                        "person_name": pname,
                        "from_region": rid,
                        "to_region": dest_rid,
                        "from_actor": aid,
                        "to_actor": dest_owner,
                        "src_score": src_score,
                        "dest_score": dest_score,
                        "summary": format!(
                            "Master artisan {} emigrated from {} to {} (attractiveness {:.1} vs {:.1})",
                            pname, rid, dest_rid, dest_score, src_score
                        ),
                    }),
                    ChronicleTier::Notable,
                );
            }
        }

        // 3. Dynamic Workplace Capacity Scaling & Wage Re-Allocation / Emergent Specialization (every 24 ticks)
        if tick > 0 && tick % 24 == 0 {
            let mut outbreak_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            for p in &ctx.world.people {
                if p.alive && p.infection_stage == InfectionStage::Symptomatic {
                    *outbreak_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }

            // Scale max_workers dynamically up to 12 when city_v1 DistrictGrid completes districts
            let mut district_counts: BTreeMap<RegionId, (u8, u8, u8, u8, u8)> = BTreeMap::new();
            for (&rid, grid) in &ctx.world.districts {
                let workshops = grid.count_completed(DistrictTileKind::Workshop).min(255) as u8;
                let extra_farms = grid
                    .count_completed(DistrictTileKind::FarmTerrace)
                    .saturating_sub(6)
                    .min(255) as u8;
                let extra_quarries = grid
                    .count_completed(DistrictTileKind::Quarry)
                    .saturating_sub(1)
                    .min(255) as u8;
                let extra_bazaars = grid
                    .count_completed(DistrictTileKind::Bazaar)
                    .saturating_sub(1)
                    .min(255) as u8;
                let extra_tenements = grid
                    .count_completed(DistrictTileKind::Tenement)
                    .saturating_sub(2)
                    .min(255) as u8;
                district_counts.insert(
                    rid,
                    (workshops, extra_farms, extra_quarries, extra_bazaars, extra_tenements),
                );
            }

            let mut anchor_map: BTreeMap<RegionId, (u16, u16)> = BTreeMap::new();
            for anchor in &ctx.world.worldmap.settlements {
                anchor_map.insert(anchor.region_id, (anchor.x, anchor.y));
            }

            // Update max_workers & wage offers dynamically; NEVER bid up dead/stalled mines!
            for wp in &mut ctx.world.workplaces {
                if let Some(&(ws, ef, eq, eb, et)) = district_counts.get(&wp.region_id) {
                    let base_max: u8 = match wp.kind {
                        WorkplaceKind::FarmPlot => 7,
                        WorkplaceKind::Bakery
                        | WorkplaceKind::Foundry
                        | WorkplaceKind::Workshop
                        | WorkplaceKind::Apothecary
                        | WorkplaceKind::MineShaft
                        | WorkplaceKind::Bazaar => 6,
                        _ => 5,
                    };
                    let dist_bonus: u8 = match wp.kind {
                        WorkplaceKind::Workshop
                        | WorkplaceKind::Foundry
                        | WorkplaceKind::Kiln
                        | WorkplaceKind::Apothecary => ws.saturating_mul(2),
                        WorkplaceKind::FarmPlot
                        | WorkplaceKind::Bakery
                        | WorkplaceKind::PasturePen => ef,
                        WorkplaceKind::QuarryPit
                        | WorkplaceKind::MineShaft
                        | WorkplaceKind::OilDerrick
                        | WorkplaceKind::Sawmill => eq.saturating_mul(2),
                        WorkplaceKind::Bazaar => eb.saturating_mul(2),
                        _ => 0,
                    };
                    let urban_bonus = et / 2;
                    let scaled = base_max
                        .saturating_add(dist_bonus)
                        .saturating_add(urban_bonus)
                        .min(12);
                    wp.max_workers = wp.max_workers.max(scaled).min(12);
                }

                let sick_cnt = outbreak_by_region.get(&wp.region_id).copied().unwrap_or(0);
                let is_depleted_extractor = matches!(
                    wp.kind,
                    WorkplaceKind::MineShaft | WorkplaceKind::OilDerrick | WorkplaceKind::QuarryPit
                ) && {
                    let out_comm = workplace_output_commodity(wp).unwrap_or(CommodityKind::Stone);
                    let (ax, ay) = anchor_map
                        .get(&wp.region_id)
                        .copied()
                        .unwrap_or((wp.x, wp.y));
                    find_nearest_active_seam(
                        &ctx.world.worldmap.seams,
                        out_comm,
                        wp.x,
                        wp.y,
                        ax,
                        ay,
                    )
                    .is_none()
                };

                if is_depleted_extractor || (!wp.worker_ids.is_empty() && wp.output_per_shift == 0) {
                    // Dead/stalled workplace: LOWER wage so workers leave for living farms/foundries
                    wp.wage_offer = wp.wage_offer.saturating_sub(2).max(6);
                } else if wp.kind == WorkplaceKind::Apothecary && sick_cnt > 0 {
                    wp.wage_offer = wp.wage_offer.saturating_add(8).min(45);
                } else if wp.worker_ids.is_empty() || (wp.output_stock < 8 && wp.output_per_shift > 0) {
                    wp.wage_offer = wp.wage_offer.saturating_add(3).min(45);
                } else if wp.output_stock > 60 {
                    wp.wage_offer = wp.wage_offer.saturating_sub(2).max(8);
                } else if wp.output_stock > 30 {
                    wp.wage_offer = wp.wage_offer.saturating_sub(1).max(10);
                }
            }

            // Group workplace indices by region
            let mut wps_by_region: BTreeMap<RegionId, Vec<usize>> = BTreeMap::new();
            for (idx, wp) in ctx.world.workplaces.iter().enumerate() {
                wps_by_region.entry(wp.region_id).or_default().push(idx);
            }

            // Precompute primary aptitude per workplace for fast scoring
            let wp_primary_apt: Vec<u8> = ctx
                .world
                .workplaces
                .iter()
                .map(|wp| {
                    ctx.world
                        .skill_registry
                        .get(wp.primary_skill_id)
                        .map(|s| s.primary_aptitude)
                        .unwrap_or(APT_WIT)
                })
                .collect();

            // Evaluate emergent job shifts for alive citizens
            let people_len = ctx.world.people.len();
            for pi in 0..people_len {
                if !ctx.world.people[pi].alive {
                    continue;
                }
                let rid = ctx.world.people[pi].region_id;
                let Some(region_wps) = wps_by_region.get(&rid) else {
                    continue;
                };

                let pid = ctx.world.people[pi].id;
                let cur_wp_id = ctx.world.people[pi].workplace_id;
                let cur_widx = cur_wp_id
                    .and_then(|wid| wp_idx_by_id.get(wid as usize).copied().flatten());

                let cur_score: u64 = if let Some(ci) = cur_widx {
                    let cwp = &ctx.world.workplaces[ci];
                    let apt = ctx.world.people[pi].aptitudes.get(wp_primary_apt[ci]) as u64;
                    let sk = ctx.world.people[pi].skill_level(cwp.primary_skill_id) as u64;
                    let eff_wage = if cwp.output_per_shift == 0 && !cwp.worker_ids.is_empty() {
                        (cwp.wage_offer as u64 / 2).max(1)
                    } else {
                        cwp.wage_offer as u64
                    };
                    eff_wage * (apt + sk + 20)
                } else {
                    0
                };

                let mut best_widx: Option<usize> = None;
                let mut best_score: u64 = 0;
                for &wi in region_wps {
                    if Some(wi) == cur_widx {
                        continue;
                    }
                    let wp = &ctx.world.workplaces[wi];
                    if wp.worker_ids.len() >= wp.max_workers as usize {
                        continue;
                    }
                    let apt = ctx.world.people[pi].aptitudes.get(wp_primary_apt[wi]) as u64;
                    let sk = ctx.world.people[pi].skill_level(wp.primary_skill_id) as u64;
                    let eff_wage = if wp.output_per_shift == 0 && !wp.worker_ids.is_empty() {
                        (wp.wage_offer as u64 / 2).max(1)
                    } else {
                        wp.wage_offer as u64
                    };
                    let sc = eff_wage * (apt + sk + 20);
                    if sc > best_score {
                        best_score = sc;
                        best_widx = Some(wi);
                    }
                }

                let should_shift = match (cur_widx, best_widx) {
                    (None, Some(_)) => true,
                    (Some(_), Some(_)) => best_score.saturating_mul(100) > cur_score.saturating_mul(135),
                    _ => false,
                };

                if should_shift {
                    if let Some(new_wi) = best_widx {
                        if let Some(old_wi) = cur_widx {
                            ctx.world.workplaces[old_wi].worker_ids.retain(|&w| w != pid);
                        }
                        let (new_wp_id, new_skill_id, new_label) = {
                            let new_wp = &mut ctx.world.workplaces[new_wi];
                            if !new_wp.worker_ids.contains(&pid) {
                                new_wp.worker_ids.push(pid);
                            }
                            (
                                new_wp.id,
                                new_wp.primary_skill_id,
                                format!("{} at {}", new_wp.kind.work_verb(), new_wp.name),
                            )
                        };
                        let p = &mut ctx.world.people[pi];
                        p.workplace_id = Some(new_wp_id);
                        p.bump_skill(new_skill_id, 1);
                        refresh_person_emergent_title(
                            p,
                            Some(new_skill_id),
                            &ctx.world.skill_registry,
                        );
                        p.activity_label = new_label;
                    }
                }
            }

            // 3b. Organic Workplace Spawning (every 72 ticks) when cities have >= 8 unemployed/overflow workers
            //     and high local commodity demand, bounded safely by local housing/district capacity.
            if tick % 72 == 0 {
                let mut occupied_tiles: BTreeSet<(u16, u16)> = ctx
                    .world
                    .workplaces
                    .iter()
                    .map(|wp| (wp.x, wp.y))
                    .collect();
                let mut next_wp_id = ctx
                    .world
                    .workplaces
                    .iter()
                    .map(|w| w.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);

                let region_ids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
                for rid in region_ids {
                    let mut unemployed_indices: Vec<usize> = Vec::new();
                    let mut alive_adults: usize = 0;
                    for (pi, p) in ctx.world.people.iter().enumerate() {
                        if p.alive && p.region_id == rid {
                            alive_adults += 1;
                            if p.workplace_id.is_none() {
                                unemployed_indices.push(pi);
                            }
                        }
                    }

                    let mut local_wp_count: usize = 0;
                    let mut total_capacity: usize = 0;
                    let mut farm_cnt: usize = 0;
                    let mut bakery_cnt: usize = 0;
                    let mut workshop_cnt: usize = 0;
                    let mut foundry_cnt: usize = 0;
                    let mut ind_cnt: u32 = 0;
                    for wp in &ctx.world.workplaces {
                        if wp.region_id == rid {
                            local_wp_count += 1;
                            total_capacity += wp.max_workers as usize;
                            if is_industrial_workplace(wp.kind) {
                                ind_cnt += 1;
                            }
                            match wp.kind {
                                WorkplaceKind::FarmPlot => farm_cnt += 1,
                                WorkplaceKind::Bakery => bakery_cnt += 1,
                                WorkplaceKind::Workshop => workshop_cnt += 1,
                                WorkplaceKind::Foundry => foundry_cnt += 1,
                                _ => {}
                            }
                        }
                    }

                    let overflow = alive_adults.saturating_sub(total_capacity);
                    if unemployed_indices.len() < 8 && overflow < 8 {
                        continue;
                    }

                    let max_local_wps: usize = ctx
                        .world
                        .districts
                        .get(&rid)
                        .map(|g| {
                            let tenements = g.count_completed(DistrictTileKind::Tenement);
                            let workshops = g.count_completed(DistrictTileKind::Workshop);
                            let farms = g.count_completed(DistrictTileKind::FarmTerrace);
                            let quarries = g.count_completed(DistrictTileKind::Quarry);
                            (10 + (tenements / 2) + workshops + (farms / 3) + quarries).min(22)
                        })
                        .unwrap_or(14);
                    if local_wp_count >= max_local_wps {
                        continue;
                    }

                    let Some(&(ax, ay)) = anchor_map.get(&rid) else {
                        continue;
                    };
                    let (fert, _, _) = avg_local_soil_env(&ctx.world.worldmap, ax, ay);
                    let inv = ctx.world.region_inventories.get(&rid);
                    let grain = inv.map(|i| i.get(CommodityKind::Grain)).unwrap_or(0);
                    let bread = inv.map(|i| i.get(CommodityKind::Bread)).unwrap_or(0);
                    let tools = inv.map(|i| i.get(CommodityKind::Tools)).unwrap_or(0);
                    let wire = inv.map(|i| i.get(CommodityKind::CopperWire)).unwrap_or(0);
                    let ore = inv.map(|i| i.get(CommodityKind::IronOre)).unwrap_or(0);
                    let ingots = inv.map(|i| i.get(CommodityKind::IronIngot)).unwrap_or(0);
                    let cu_ore = inv.map(|i| i.get(CommodityKind::CopperOre)).unwrap_or(0);
                    let salvage = inv.map(|i| i.get(CommodityKind::SalvageAlloy)).unwrap_or(0);
                    let has_workshop_metal = ore
                        .saturating_add(ingots)
                        .saturating_add(cu_ore)
                        .saturating_add(salvage)
                        > 0;

                    let chosen_kind = if (grain < 24 || bread < 20) && fert >= 30 && farm_cnt < 4 {
                        Some(WorkplaceKind::FarmPlot)
                    } else if bread < 32 && grain >= 24 && bakery_cnt < 3 {
                        Some(WorkplaceKind::Bakery)
                    } else if has_workshop_metal
                        && (tools < ind_cnt.saturating_mul(4) || wire < 16)
                        && workshop_cnt < 4
                    {
                        Some(WorkplaceKind::Workshop)
                    } else if ore >= 16 && ingots < 20 && foundry_cnt < 3 {
                        Some(WorkplaceKind::Foundry)
                    } else if fert >= 30 && farm_cnt < 3 {
                        Some(WorkplaceKind::FarmPlot)
                    } else if has_workshop_metal && workshop_cnt < 3 {
                        Some(WorkplaceKind::Workshop)
                    } else if bakery_cnt < 2 && (bakery_cnt == 0 || grain >= 12) {
                        Some(WorkplaceKind::Bakery)
                    } else if ore > 0 && foundry_cnt < 2 {
                        Some(WorkplaceKind::Foundry)
                    } else {
                        None
                    };

                    let Some(kind) = chosen_kind else {
                        continue;
                    };
                    let Some((sx, sy)) =
                        find_clear_workplace_tile(&ctx.world.worldmap, &occupied_tiles, ax, ay)
                    else {
                        continue;
                    };

                    let owner_actor = ctx
                        .world
                        .graph
                        .region_controller
                        .get(&rid)
                        .copied()
                        .flatten();
                    ctx.world.worldmap.set_structure(sx, sy, kind.structure_code());
                    ctx.world
                        .worldmap
                        .set_controller_region(sx, sy, rid.0 as u16);
                    if let Some(aid) = owner_actor {
                        ctx.world.worldmap.set_owner_actor(sx, sy, aid.0 as u16);
                    }
                    occupied_tiles.insert((sx, sy));

                    let skill_code = kind.primary_skill_code();
                    let skill_id = ctx
                        .world
                        .skill_registry
                        .find_by_code(skill_code)
                        .map(|s| s.id)
                        .unwrap_or(1);
                    let (in_opt, out_str) = kind.io_recipe();
                    let rname = ctx
                        .world
                        .graph
                        .regions
                        .get(&rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| rid.to_string());
                    let wp_id = next_wp_id;
                    next_wp_id = next_wp_id.saturating_add(1);
                    let wp_name = format!("{rname} New {} #{wp_id}", kind.label());

                    let mut assigned_ids: Vec<u32> = Vec::new();
                    for &pi in unemployed_indices.iter().take(6) {
                        let p = &mut ctx.world.people[pi];
                        p.workplace_id = Some(wp_id);
                        p.bump_skill(skill_id, 1);
                        refresh_person_emergent_title(
                            p,
                            Some(skill_id),
                            &ctx.world.skill_registry,
                        );
                        p.activity_label = format!("{} at {}", kind.work_verb(), wp_name);
                        assigned_ids.push(p.id);
                    }

                    ctx.world.workplaces.push(Workplace {
                        id: wp_id,
                        name: wp_name.clone(),
                        kind,
                        region_id: rid,
                        x: sx,
                        y: sy,
                        owner_actor,
                        primary_skill_id: skill_id,
                        max_workers: 6,
                        worker_ids: assigned_ids,
                        wage_offer: 16,
                        input_item: in_opt.map(|s| s.to_string()),
                        input_stock: 0,
                        output_item: out_str.to_string(),
                        output_stock: 0,
                        output_per_shift: 0,
                        total_produced: 0,
                        active_tech_name: None,
                        recent_log: vec![format!("t{tick}: Organically founded {wp_name}")],
                        striking_until_tick: 0,
                    });

                    ctx.bus.emit(
                        tick,
                        "workplaces_v2",
                        EventKind::CitizenMilestone,
                        rid,
                        owner_actor.into_iter().collect(),
                        serde_json::json!({
                            "kind": "workplace_spawned",
                            "workplace_id": wp_id,
                            "workplace_name": wp_name,
                            "workplace_kind": kind.label(),
                            "summary": format!("Overflow artisans in {rname} opened {wp_name}"),
                        }),
                        ChronicleTier::Minor,
                    );
                }
            }

            recompute_skill_practitioners(ctx.world);
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        if order.verb != "found_guild" {
            return None;
        }

        let raw_code = order
            .params
            .get("code")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let slug = slugify_code(raw_code);
        if slug.is_empty() {
            return Some(OrderOutcome::Rejected {
                reason: "found_guild requires a non-empty 'code' parameter".into(),
            });
        }

        let display_name = order
            .params
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| title_case_from_slug(&slug));

        let title_noun = order
            .params
            .get("title_noun")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| default_title_noun(&display_name));

        let primary_apt = order
            .params
            .get("aptitude")
            .and_then(|v| v.as_str())
            .map(parse_aptitude)
            .unwrap_or(APT_WIT);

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
                reason: "no valid target region for found_guild".into(),
            });
        };

        // 1. Mint the new GuildDoctrine skill in world.skill_registry
        let skill_id = ctx.world.skill_registry.register_or_get(
            &slug,
            &display_name,
            &title_noun,
            primary_apt,
            SkillOrigin::GuildDoctrine {
                actor_id: order.actor_id,
                code: slug.clone(),
            },
            ctx.tick,
        );

        let region_name = ctx
            .world
            .graph
            .regions
            .get(&rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| format!("{rid}"));

        // 2. Re-specialize an existing ScribeHall (preferred) or Workshop in target_region,
        //    or create a new guild hall if none exists.
        let existing_idx = {
            let reg = &ctx.world.skill_registry;
            let wps = &ctx.world.workplaces;
            let is_base = |wp: &Workplace| {
                reg.get(wp.primary_skill_id)
                    .map(|s| matches!(s.origin, SkillOrigin::BaseCraft))
                    .unwrap_or(true)
            };
            wps.iter()
                .position(|wp| {
                    wp.region_id == rid && wp.kind == WorkplaceKind::ScribeHall && is_base(wp)
                })
                .or_else(|| {
                    wps.iter().position(|wp| {
                        wp.region_id == rid && wp.kind == WorkplaceKind::Workshop && is_base(wp)
                    })
                })
                .or_else(|| {
                    wps.iter()
                        .position(|wp| wp.region_id == rid && wp.kind == WorkplaceKind::ScribeHall)
                })
        };

        let guild_widx = if let Some(idx) = existing_idx {
            let wp = &mut ctx.world.workplaces[idx];
            wp.name = format!("{region_name} {display_name} Guild");
            wp.primary_skill_id = skill_id;
            wp.owner_actor = Some(order.actor_id);
            wp.max_workers = wp.max_workers.max(6);
            wp.wage_offer = wp.wage_offer.max(26);
            wp.active_tech_name = Some(display_name.clone());
            push_workplace_log(
                wp,
                format!("t{}: Chartered as {display_name} guild hall", ctx.tick),
            );
            idx
        } else {
            let next_id = ctx
                .world
                .workplaces
                .iter()
                .map(|w| w.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            let (ax, ay) = ctx
                .world
                .worldmap
                .settlement_anchor(rid)
                .map(|s| (s.x, s.y))
                .unwrap_or((128, 128));
            let (in_opt, out_str) = WorkplaceKind::ScribeHall.io_recipe();
            ctx.world.workplaces.push(Workplace {
                id: next_id,
                name: format!("{region_name} {display_name} Guild"),
                kind: WorkplaceKind::ScribeHall,
                region_id: rid,
                x: ax,
                y: ay,
                owner_actor: Some(order.actor_id),
                primary_skill_id: skill_id,
                max_workers: 6,
                worker_ids: Vec::new(),
                wage_offer: 26,
                input_item: in_opt.map(|s| s.to_string()),
                input_stock: 0,
                output_item: out_str.to_string(),
                output_stock: 4,
                output_per_shift: 0,
                total_produced: 0,
                active_tech_name: Some(display_name.clone()),
                recent_log: vec![format!(
                    "t{}: Founded {display_name} guild hall",
                    ctx.tick
                )],
                striking_until_tick: 0,
            });
            ctx.world.workplaces.len() - 1
        };

        let guild_wp_id = ctx.world.workplaces[guild_widx].id;
        let guild_wp_name = ctx.world.workplaces[guild_widx].name.clone();

        // 3. Induct any existing hall workers + up to 4 keen local apprentices ranked by primary aptitude
        let existing_member_ids: Vec<u32> = ctx.world.workplaces[guild_widx].worker_ids.clone();
        let mut candidates: Vec<(u8, u32, usize)> = ctx
            .world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && p.region_id == rid)
            .map(|(pi, p)| (p.aptitudes.get(primary_apt), p.id, pi))
            .collect();
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        candidates.truncate(4);

        let mut induct_indices: Vec<(u32, usize)> = Vec::new();
        for pid in existing_member_ids {
            if let Some(pi) = ctx.world.people.iter().position(|p| p.id == pid && p.alive) {
                induct_indices.push((pid, pi));
            }
        }
        for &(_, pid, pi) in &candidates {
            if !induct_indices.iter().any(|&(ep, _)| ep == pid) {
                induct_indices.push((pid, pi));
            }
        }

        let mut trained_count = 0usize;
        for (pid, pi) in induct_indices {
            if let Some(old_wp_id) = ctx.world.people[pi].workplace_id {
                if old_wp_id != guild_wp_id {
                    if let Some(old_wp) = ctx.world.workplaces.iter_mut().find(|w| w.id == old_wp_id)
                    {
                        old_wp.worker_ids.retain(|&w| w != pid);
                    }
                }
            }
            {
                let gwp = &mut ctx.world.workplaces[guild_widx];
                if !gwp.worker_ids.contains(&pid) {
                    if gwp.worker_ids.len() >= gwp.max_workers as usize {
                        gwp.max_workers = gwp.max_workers.saturating_add(1).min(10);
                    }
                    gwp.worker_ids.push(pid);
                }
            }

            let p = &mut ctx.world.people[pi];
            p.workplace_id = Some(guild_wp_id);
            let new_lvl = p.bump_skill(skill_id, 18);
            p.emergent_title = emergent_rank_title(new_lvl, &title_noun);
            p.activity_label = format!("Practicing {display_name} at {guild_wp_name}");
            p.log_event(
                ctx.tick,
                format!("Joined {display_name} guild as {}", p.emergent_title),
            );
            trained_count += 1;
        }

        recompute_skill_practitioners(ctx.world);

        let summary = format!(
            "Founded guild '{display_name}' (skill #{skill_id}, {}) in {region_name} with {trained_count} apprentices",
            aptitude_name(primary_apt)
        );
        ctx.bus.emit(
            ctx.tick,
            "workplaces_v2",
            EventKind::CitizenMilestone,
            rid,
            vec![order.actor_id],
            serde_json::json!({
                "summary": summary,
                "skill_id": skill_id,
                "skill_code": slug,
                "skill_name": display_name,
                "workplace_id": guild_wp_id,
                "apprentices": trained_count,
            }),
            ChronicleTier::Notable,
        );

        Some(OrderOutcome::Accepted { note: summary })
    }

    fn publish_truth(&self, world: &mut WorldState) {
        if world.workplaces.is_empty() && world.skill_registry.skills.is_empty() {
            return;
        }
        let mut counts: BTreeMap<RegionId, (i64, i64)> = BTreeMap::new();
        for wp in &world.workplaces {
            let entry = counts.entry(wp.region_id).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += wp.output_per_shift as i64;
        }
        let reg_skills = world.skill_registry.skills.len() as i64;
        let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in region_ids {
            let (wp_cnt, out_shift) = counts.get(&rid).copied().unwrap_or((0, 0));
            world
                .truth
                .set_measured(rid, "workplaces.count", FieldValue::Int(wp_cnt));
            world
                .truth
                .set_measured(rid, "workplaces.output", FieldValue::Int(out_shift));
            world
                .truth
                .set_measured(rid, "skills.registered", FieldValue::Int(reg_skills));
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::json!({})
    }

    fn load_state(&mut self, _value: serde_json::Value) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech_v2::{check_mastery_prerequisites, install_blueprint_in_region};

    #[test]
    fn dead_mines_cut_wages_instead_of_bidding_max() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("wp_dead_mine_wage_test", 94401, &cfg);

        let mine_idx = w
            .workplaces
            .iter()
            .position(|wp| wp.kind == WorkplaceKind::MineShaft)
            .expect("expected at least one MineShaft");
        let mine_id = w.workplaces[mine_idx].id;
        let rid = w.workplaces[mine_idx].region_id;
        let out_comm = workplace_output_commodity(&w.workplaces[mine_idx])
            .unwrap_or(CommodityKind::IronOre);

        // Deplete every seam of this commodity so the mine produces 0
        for seam in &mut w.worldmap.seams {
            if CommodityKind::from_deposit_kind(seam.kind) == Some(out_comm) {
                seam.richness_total = 0;
            }
        }
        w.workplaces[mine_idx].wage_offer = 24;
        w.workplaces[mine_idx].output_stock = 0;
        if w.workplaces[mine_idx].worker_ids.is_empty() {
            if let Some(p) = w.people.iter_mut().find(|p| p.alive && p.region_id == rid) {
                p.workplace_id = Some(mine_id);
                w.workplaces[mine_idx].worker_ids.push(p.id);
            }
        }

        let mut engine = SimEngine::new(w, b, vec![Box::new(WorkplacesV2Module)]);
        engine.step_n(72);

        let mine = engine
            .world
            .workplaces
            .iter()
            .find(|wp| wp.id == mine_id)
            .unwrap();
        assert_eq!(mine.output_per_shift, 0, "depleted mine should produce 0");
        assert!(
            mine.wage_offer < 24,
            "dead mine must lower wage_offer instead of bidding up to 45 (got {})",
            mine.wage_offer
        );
    }

    #[test]
    fn minted_skills_level_on_upgraded_workplaces_unblocking_internal_combustion() {
        let cfg = LegendsConfig::default();
        let (mut w, mut b) = LegendsGenerator::generate("wp_ic_unblock_test", 94402, &cfg);

        let derrick_idx = w
            .workplaces
            .iter()
            .position(|wp| wp.kind == WorkplaceKind::OilDerrick)
            .unwrap_or_else(|| {
                let first_idx = 0;
                w.workplaces[first_idx].kind = WorkplaceKind::OilDerrick;
                w.workplaces[first_idx].output_item = "crude_oil".to_string();
                first_idx
            });
        let derrick_id = w.workplaces[derrick_idx].id;
        let rid = w.workplaces[derrick_idx].region_id;
        let (wx, wy) = (w.workplaces[derrick_idx].x, w.workplaces[derrick_idx].y);
        let owner_actor = w.graph.region_controller.get(&rid).copied().flatten();

        // Ensure abundant local CrudeOil seam + Iron + Coal + Tools so shifts run smoothly
        let next_seam_id = w.worldmap.seams.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        w.worldmap.seams.push(ResourceSeam {
            id: next_seam_id,
            name: "Test Oil Basin".to_string(),
            kind: DEPOSIT_CRUDE_OIL_SEEP,
            x: wx,
            y: wy,
            tiles: 10,
            richness_total: 10_000,
            nearest_region: Some(rid),
            claimed_by_actor: None,
            claimed_region: None,
            deep_prospects: 0,
        });
        {
            let inv = w.region_inventories.entry(rid).or_default();
            inv.add(CommodityKind::CrudeOil, 80);
            inv.add(CommodityKind::Coal, 200);
            inv.add(CommodityKind::IronIngot, 60);
            inv.add(CommodityKind::Tools, 120);
            inv.add(CommodityKind::Bread, 200);
        }

        // Staff OilDerrick with 2 dedicated workers and keep high wage so they stay
        let workers: Vec<u32> = w
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .take(2)
            .map(|p| p.id)
            .collect();
        assert!(workers.len() >= 2);
        for wp in &mut w.workplaces {
            if wp.region_id == rid && wp.id != derrick_id {
                wp.worker_ids.retain(|wid| !workers.contains(wid));
                wp.wage_offer = 8;
            }
        }
        w.workplaces[derrick_idx].worker_ids = workers.clone();
        w.workplaces[derrick_idx].wage_offer = 45;
        let smelt_id = w.skill_registry.register_or_get(
            "metal_smelting",
            "Metal Smelting",
            "Smelter",
            APT_STRENGTH,
            SkillOrigin::BaseCraft,
            0,
        );
        for p in &mut w.people {
            if workers.contains(&p.id) {
                p.workplace_id = Some(derrick_id);
                p.mood = 30;
                p.set_skill_level(smelt_id, 68);
            }
        }

        // Install Oil Refinery blueprint (mints fractional_refining) onto the OilDerrick
        let ref_couplers = parse_prototype_preset("oil_refinery").unwrap();
        let ref_eval = evaluate_blueprint(&ref_couplers);
        let ref_bp = install_blueprint_in_region(
            &mut w,
            &mut b,
            0,
            &ref_eval,
            &ref_couplers,
            rid,
            owner_actor,
            Some(workers[0]),
            "Lead Refiner",
        );
        w.workplaces[derrick_idx].active_tech_name = Some(ref_bp.name.clone());

        let mut engine = SimEngine::new(w, b, vec![Box::new(WorkplacesV2Module)]);
        engine.step_n(480);

        let max_refining = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .map(|p| p.skill_level(ref_bp.minted_skill_id))
            .max()
            .unwrap_or(0);
        assert!(
            max_refining >= 50,
            "expected upgraded OilDerrick workers to level fractional_refining >= 50 (got {max_refining})"
        );
        assert!(
            engine.world.people.iter().any(|p| {
                workers.contains(&p.id) && p.emergent_title.contains("Refiner")
            }),
            "expected worker emergent_title to reflect Refiner craft without being overwritten back to base craft"
        );

        let ic_couplers = parse_prototype_preset("combustion_engine").unwrap();
        let ic_eval = evaluate_blueprint(&ic_couplers);
        // Ensure refinery fuel (Coal) is in stock after 480 ticks of refining
        engine
            .world
            .region_inventories
            .entry(rid)
            .or_default()
            .add(CommodityKind::Coal, 12);
        assert!(
            check_mastery_prerequisites(&engine.world, rid, &ic_eval).is_ok(),
            "InternalCombustion prerequisites should now be unblocked: {:?}",
            check_mastery_prerequisites(&engine.world, rid, &ic_eval)
        );
    }

    #[test]
    fn power_grid_brownout_throttles_linked_workplace_output() {
        let cfg = LegendsConfig::default();
        let (mut w_base, b_base) = LegendsGenerator::generate("wp_grid_brownout_test", 94403, &cfg);

        let bakery_idx = w_base
            .workplaces
            .iter()
            .position(|wp| wp.kind == WorkplaceKind::Bakery)
            .expect("expected a Bakery workplace");
        let bakery_id = w_base.workplaces[bakery_idx].id;
        let rid = w_base.workplaces[bakery_idx].region_id;
        let (bx, by) = (w_base.workplaces[bakery_idx].x, w_base.workplaces[bakery_idx].y);

        // Give Bakery 5 skilled workers and abundant Grain, 0 Bread
        let pids: Vec<u32> = w_base
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .take(5)
            .map(|p| p.id)
            .collect();
        for wp in &mut w_base.workplaces {
            if wp.region_id == rid && wp.id != bakery_id {
                wp.worker_ids.clear();
            }
        }
        w_base.workplaces[bakery_idx].worker_ids = pids.clone();
        w_base.workplaces[bakery_idx].max_workers = 6;
        for p in &mut w_base.people {
            if pids.contains(&p.id) {
                p.workplace_id = Some(bakery_id);
                p.mood = 30;
            }
        }
        {
            let inv = w_base.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Grain, 300);
            inv.stocks.insert(CommodityKind::Bread, 0);
            inv.stocks.insert(CommodityKind::Tools, 50);
        }

        // Case A: Healthy full-power grid (net = 1500W, demand = 260W -> ratio = 1.0)
        let mut w_full = w_base.clone();
        w_full.power_grids.insert(
            rid,
            PowerGridState {
                region_id: rid,
                conductor_mat: MaterialKind::Copper,
                generated_watts: 1600,
                consumed_watts: 260,
                line_loss_watts: 100,
                powered_workplaces: 1,
                pole_tiles: Vec::new(),
                links: vec![(bx, by, bx, by)],
            },
        );
        let mut e_full = SimEngine::new(w_full, b_base.clone(), vec![Box::new(WorkplacesV2Module)]);
        e_full.step_n(12);
        let out_full = e_full
            .world
            .workplaces
            .iter()
            .find(|wp| wp.id == bakery_id)
            .unwrap()
            .output_per_shift;

        // Case B: Copper-starved brownout grid (net = 80W, demand = 260W -> ratio ~= 0.31)
        let mut w_brown = w_base;
        w_brown.power_grids.insert(
            rid,
            PowerGridState {
                region_id: rid,
                conductor_mat: MaterialKind::Copper,
                generated_watts: 1600,
                consumed_watts: 80,
                line_loss_watts: 1520,
                powered_workplaces: 1,
                pole_tiles: Vec::new(),
                links: vec![(bx, by, bx, by)],
            },
        );
        let mut e_brown = SimEngine::new(w_brown, b_base, vec![Box::new(WorkplacesV2Module)]);
        e_brown.step_n(12);
        let out_brown = e_brown
            .world
            .workplaces
            .iter()
            .find(|wp| wp.id == bakery_id)
            .unwrap()
            .output_per_shift;

        assert!(
            out_brown < out_full,
            "expected brownout linked workplace output ({out_brown}) < full-power output ({out_full})"
        );
        assert!(
            e_brown.world.region_inventories[&rid]
                .stalled_workplaces
                .iter()
                .any(|s| s.contains("grid brownout")),
            "expected grid brownout recorded in stalled_workplaces"
        );
    }
}
