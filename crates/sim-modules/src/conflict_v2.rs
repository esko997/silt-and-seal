use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

const FORMATION_OFFSETS: [(f32, f32); 16] = [
    (0.0, 0.0),
    (0.5, 0.0),
    (-0.5, 0.0),
    (0.0, 0.5),
    (0.0, -0.5),
    (0.5, 0.5),
    (-0.5, 0.5),
    (0.5, -0.5),
    (-0.5, -0.5),
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (1.0, 0.5),
    (-1.0, 0.5),
    (1.0, -0.5),
];

#[inline]
fn quantize_coord(v: f32, max_v: f32) -> f32 {
    let q = (v * 16.0).round() / 16.0;
    let c = q.clamp(0.0, max_v);
    if c == 0.0 { 0.0 } else { c }
}

#[inline]
fn is_organic_border_militia(name: &str) -> bool {
    name.contains("Frontier Militia") || name.contains("Border Watch Militia")
}

#[inline]
fn dist_sq(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x1 - x2;
    let dy = y1 - y2;
    dx * dx + dy * dy
}

fn push_workplace_log(wp: &mut Workplace, entry: String) {
    wp.recent_log.push(entry);
    if wp.recent_log.len() > 4 {
        let excess = wp.recent_log.len() - 4;
        wp.recent_log.drain(0..excess);
    }
}

fn refresh_person_civilian_title(
    p: &mut Person,
    active_skill_id: Option<u32>,
    registry: &SkillRegistry,
) {
    if let Some(sid) = active_skill_id {
        if let Some(def) = registry.get(sid) {
            let lvl = p.skill_level(sid);
            p.emergent_title = emergent_rank_title(lvl, &def.title_noun);
            return;
        }
    }
    if let Some((top_sid, top_lvl)) = p.top_skill() {
        if let Some(def) = registry.get(top_sid) {
            p.emergent_title = emergent_rank_title(top_lvl, &def.title_noun);
            return;
        }
    }
    p.emergent_title = "Citizen".to_string();
}

fn soldier_title_for_tier(tier: GearTier) -> &'static str {
    match tier {
        GearTier::Improvised => "Levy Militia",
        GearTier::IronPikes => "Levy Pikeman",
        GearTier::PoweredKit => "Steam-Trooper",
        GearTier::MotorizedEngine => "Engine-Dragoon",
    }
}

fn levy_unit_label(tier: GearTier) -> &'static str {
    match tier {
        GearTier::Improvised => "Militia Levy",
        GearTier::IronPikes => "Pike Levy",
        GearTier::PoweredKit => "Steam Levy",
        GearTier::MotorizedEngine => "Engine Dragoons",
    }
}

fn gear_lethality_pct(tier: GearTier) -> u64 {
    match tier {
        GearTier::Improvised => 10,
        GearTier::IronPikes => 15,
        GearTier::PoweredKit => 20,
        GearTier::MotorizedEngine => 25,
    }
}

fn gear_casualty_mult_pct(tier: GearTier) -> u32 {
    match tier {
        GearTier::Improvised => 100,
        GearTier::IronPikes => 115,
        GearTier::PoweredKit => 130,
        GearTier::MotorizedEngine => 150,
    }
}

fn region_has_sect_tenet(
    world: &WorldState,
    rid: RegionId,
    tenet: SectTenet,
    min_pop: i64,
) -> bool {
    let Some(sid) = world.graph.region_primary_site(rid) else {
        return false;
    };
    let Some(cohorts) = world.pops.get(&sid) else {
        return false;
    };
    let adherents: i64 = cohorts
        .iter()
        .filter(|c| {
            world
                .sects
                .get(&c.creed)
                .map(|s| s.tenets.contains(&tenet))
                .unwrap_or(false)
        })
        .map(|c| c.size.max(0))
        .sum();
    adherents >= min_pop
}

/// Deterministic integer Bresenham line between two tile coordinates (inclusive).
fn bresenham_line(start: (u16, u16), end: (u16, u16)) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    let mut x0 = start.0 as i32;
    let mut y0 = start.1 as i32;
    let x1 = end.0 as i32;
    let y1 = end.1 as i32;

    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;

    loop {
        out.push((x0.max(0) as u16, y0.max(0) as u16));
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
    out
}

fn append_segment(out: &mut Vec<(u16, u16)>, start: (u16, u16), end: (u16, u16)) {
    for pt in bresenham_line(start, end) {
        if out.last().copied() != Some(pt) {
            out.push(pt);
        }
    }
}

fn settlement_coords(world: &WorldState, rid: RegionId) -> (u16, u16) {
    world
        .worldmap
        .settlement_anchor(rid)
        .map(|a| (a.x, a.y))
        .unwrap_or((128, 128))
}

fn append_region_hop_route(
    world: &WorldState,
    from_rid: RegionId,
    to_rid: RegionId,
    out: &mut Vec<(u16, u16)>,
) {
    let start_pos = settlement_coords(world, from_rid);
    let end_pos = settlement_coords(world, to_rid);

    if let Some(corr) = world.worldmap.corridors.iter().find(|c| {
        (c.from_region == from_rid && c.to_region == to_rid)
            || (c.from_region == to_rid && c.to_region == from_rid)
    }) {
        let mut pts: Vec<(u16, u16)> = corr.tiles.clone();
        if corr.from_region == to_rid {
            pts.reverse();
        }
        if pts.is_empty() {
            append_segment(out, start_pos, end_pos);
            return;
        }
        let mut cursor = out.last().copied().unwrap_or(start_pos);
        if cursor != pts[0] {
            append_segment(out, cursor, pts[0]);
            cursor = pts[0];
        } else if out.is_empty() {
            out.push(cursor);
        }
        for &wp in pts.iter().skip(1) {
            append_segment(out, cursor, wp);
            cursor = wp;
        }
        if cursor != end_pos {
            append_segment(out, cursor, end_pos);
        }
        return;
    }

    let cursor = out.last().copied().unwrap_or(start_pos);
    append_segment(out, cursor, end_pos);
}

fn build_contiguous_route(
    world: &WorldState,
    from_rid: RegionId,
    to_rid: RegionId,
) -> Vec<(u16, u16)> {
    let start_pos = settlement_coords(world, from_rid);
    if from_rid == to_rid {
        return vec![start_pos];
    }

    let mut route = Vec::new();
    if let Some(hops) = world.graph.shortest_path(from_rid, to_rid) {
        if !hops.is_empty() {
            let mut prev = from_rid;
            for next in hops {
                append_region_hop_route(world, prev, next, &mut route);
                prev = next;
            }
            if !route.is_empty() {
                return route;
            }
        }
    }

    append_region_hop_route(world, from_rid, to_rid, &mut route);
    if route.is_empty() {
        route.push(start_pos);
    }
    route
}

fn build_route_from_pos_to_region(
    world: &WorldState,
    start: (u16, u16),
    target_rid: RegionId,
) -> Vec<(u16, u16)> {
    let target_pos = settlement_coords(world, target_rid);
    let near_anchor = world
        .worldmap
        .settlements
        .iter()
        .find(|s| {
            let dx = s.x as i32 - start.0 as i32;
            let dy = s.y as i32 - start.1 as i32;
            dx * dx + dy * dy <= 16
        })
        .map(|s| s.region_id);

    if let Some(near_rid) = near_anchor {
        if near_rid != target_rid {
            let base = build_contiguous_route(world, near_rid, target_rid);
            if !base.is_empty() {
                let mut route = Vec::with_capacity(base.len() + 4);
                append_segment(&mut route, start, base[0]);
                for &pt in base.iter().skip(1) {
                    if route.last().copied() != Some(pt) {
                        route.push(pt);
                    }
                }
                return route;
            }
        }
    }

    bresenham_line(start, target_pos)
}

fn detect_chokepoint(map: &ContiguousWorldMap, route: &[(u16, u16)]) -> Option<(u16, u16)> {
    if !map.is_initialized() || route.is_empty() {
        return None;
    }
    let mut bridges = Vec::new();
    let mut rivers = Vec::new();
    for &(tx, ty) in route {
        if map.get_structure(tx, ty) == STRUCT_BRIDGE {
            bridges.push((tx, ty));
        } else if map.get_biome(tx, ty) == BIOME_RIVER_WATER {
            rivers.push((tx, ty));
        }
    }
    if !bridges.is_empty() {
        return Some(bridges[bridges.len() / 2]);
    }
    if !rivers.is_empty() {
        return Some(rivers[rivers.len() / 2]);
    }
    None
}

fn skirmish_terrain_info(
    map: &ContiguousWorldMap,
    x: u16,
    y: u16,
    att_pos: (u16, u16),
    def_pos: (u16, u16),
    cp_a: Option<(u16, u16)>,
    cp_b: Option<(u16, u16)>,
) -> (&'static str, bool) {
    if !map.is_initialized() {
        return ("Open Corridor", false);
    }
    let mut has_bridge = false;
    let mut has_river = false;
    let mut has_highland = false;

    for dy in -3i32..=3 {
        for dx in -3i32..=3 {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx >= 0 && ny >= 0 && (nx as u16) < map.width && (ny as u16) < map.height {
                let ux = nx as u16;
                let uy = ny as u16;
                if map.get_structure(ux, uy) == STRUCT_BRIDGE {
                    has_bridge = true;
                }
                match map.get_biome(ux, uy) {
                    BIOME_RIVER_WATER => has_river = true,
                    BIOME_HIGHLAND_STONE => has_highland = true,
                    _ => {}
                }
            }
        }
    }

    for &(px, py) in &[att_pos, def_pos] {
        if px < map.width && py < map.height {
            if map.get_structure(px, py) == STRUCT_BRIDGE {
                has_bridge = true;
            }
            match map.get_biome(px, py) {
                BIOME_RIVER_WATER => has_river = true,
                BIOME_HIGHLAND_STONE => has_highland = true,
                _ => {}
            }
        }
    }

    for cp in [cp_a, cp_b].into_iter().flatten() {
        let d2 = (cp.0 as i32 - x as i32).pow(2) + (cp.1 as i32 - y as i32).pow(2);
        if d2 <= 25 {
            if map.get_structure(cp.0, cp.1) == STRUCT_BRIDGE {
                has_bridge = true;
            } else if map.get_biome(cp.0, cp.1) == BIOME_RIVER_WATER {
                has_river = true;
            }
        }
    }

    if has_bridge {
        ("River Bridge Chokepoint", true)
    } else if has_river {
        ("River Ford Chokepoint", true)
    } else if has_highland {
        ("Highland Pass Chokepoint", true)
    } else {
        ("Open Corridor", false)
    }
}

fn stamp_barracks_near(world: &mut WorldState, rid: RegionId, actor_id: ActorId) {
    if !world.worldmap.is_initialized() {
        return;
    }
    let (ax, ay) = settlement_coords(world, rid);
    let max_x = world.worldmap.width.saturating_sub(1) as i32;
    let max_y = world.worldmap.height.saturating_sub(1) as i32;

    // Skip if a barracks already stands near the settlement
    let x0 = (ax as i32 - 12).clamp(0, max_x);
    let x1 = (ax as i32 + 12).clamp(0, max_x);
    let y0 = (ay as i32 - 12).clamp(0, max_y);
    let y1 = (ay as i32 + 12).clamp(0, max_y);
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            if world.worldmap.get_structure(tx as u16, ty as u16) == STRUCT_BARRACKS {
                return;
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
                if tx >= 2
                    && ty >= 2
                    && (tx as u16) + 2 < world.worldmap.width
                    && (ty as u16) + 2 < world.worldmap.height
                {
                    let ux = tx as u16;
                    let uy = ty as u16;
                    if world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER
                        && matches!(
                            world.worldmap.get_structure(ux, uy),
                            STRUCT_NONE | STRUCT_DIRT_PATH
                        )
                    {
                        world.worldmap.set_structure(ux, uy, STRUCT_BARRACKS);
                        world.worldmap.set_controller_region(ux, uy, rid.0 as u16);
                        world.worldmap.set_owner_actor(ux, uy, actor_id.0 as u16);
                        return;
                    }
                }
            }
        }
    }
}

fn region_tech_domains(
    world: &WorldState,
    rid: RegionId,
    actor_id: Option<ActorId>,
) -> BTreeSet<TechDomain> {
    let active_names: BTreeSet<&str> = world
        .workplaces
        .iter()
        .filter(|wp| wp.region_id == rid)
        .filter_map(|wp| wp.active_tech_name.as_deref())
        .collect();

    let mut domains = BTreeSet::new();
    for bp in &world.tech_blueprints {
        let local = bp.origin_region_id == rid || active_names.contains(bp.name.as_str());
        let known = actor_id
            .map(|aid| bp.origin_actor_id == Some(aid) || bp.known_by_actors.contains(&aid))
            .unwrap_or(false);
        if local || known {
            domains.insert(bp.domain);
        }
    }
    domains
}

fn supply_mode_for_region(
    world: &WorldState,
    rid: RegionId,
    actor_id: Option<ActorId>,
) -> SupplyMode {
    let domains = region_tech_domains(world, rid, actor_id);
    if domains.contains(&TechDomain::InternalCombustion) {
        SupplyMode::CombustionTruck
    } else if domains.contains(&TechDomain::SteamPower) {
        SupplyMode::SteamConvoy
    } else if domains.contains(&TechDomain::Hauling) {
        SupplyMode::FreightCarts
    } else {
        SupplyMode::PackBearers
    }
}

fn draw_local_rations(
    world: &mut WorldState,
    rid: RegionId,
    max_units: u32,
    tick: u64,
    note: &str,
) -> u32 {
    let mut remaining = max_units;
    let mut drawn = 0u32;

    for pass in [WorkplaceKind::Bakery, WorkplaceKind::FarmPlot] {
        for wp in &mut world.workplaces {
            if remaining == 0 {
                break;
            }
            if wp.region_id == rid && wp.kind == pass && wp.output_stock > 0 {
                let take = wp.output_stock.min(remaining);
                wp.output_stock -= take;
                drawn += take;
                remaining -= take;
                push_workplace_log(wp, format!("t{tick}: Issued {take} {} ({note})", wp.output_item));
            }
        }
    }

    drawn
}

fn draw_crafted_gear(
    world: &mut WorldState,
    rid: RegionId,
    actor_id: ActorId,
    needed_units: u32,
    tick: u64,
    levy_name: &str,
) -> (u32, GearTier) {
    let domains = region_tech_domains(world, rid, Some(actor_id));
    let mut remaining = needed_units;
    let mut drawn = 0u32;

    for pass in [WorkplaceKind::Foundry, WorkplaceKind::Workshop] {
        for wp in &mut world.workplaces {
            if remaining == 0 {
                break;
            }
            if wp.region_id == rid && wp.kind == pass && wp.output_stock > 0 {
                let take = wp.output_stock.min(remaining);
                wp.output_stock -= take;
                drawn += take;
                remaining -= take;
                push_workplace_log(
                    wp,
                    format!("t{tick}: Issued {take} {} to {levy_name}", wp.output_item),
                );
            }
        }
    }

    let has_ic = domains.contains(&TechDomain::InternalCombustion);
    let has_powered = domains.contains(&TechDomain::SteamPower)
        || domains.contains(&TechDomain::ElectricalGrid);

    let tier = if has_ic && drawn >= 4 {
        GearTier::MotorizedEngine
    } else if has_powered && drawn >= 4 {
        GearTier::PoweredKit
    } else if drawn >= 4 {
        GearTier::IronPikes
    } else {
        GearTier::Improvised
    };

    (drawn, tier)
}

fn compute_levy_strength(
    world: &WorldState,
    member_ids: &[u32],
    gear_tier: GearTier,
    supply_rations: u16,
    morale: u8,
) -> u32 {
    let mut living = 0u32;
    let mut str_sum = 0u32;
    for &pid in member_ids {
        if let Some(p) = world.people.iter().find(|p| p.id == pid && p.alive) {
            living += 1;
            str_sum += p.aptitudes.strength as u32;
        }
    }
    if living == 0 {
        return 0;
    }
    let avg_str = str_sum / living;
    let base = living * (40 + avg_str);
    let geared = (base * gear_tier.power_bonus_pct()) / 100;
    let supply_factor: u32 = if supply_rations >= 25 {
        100
    } else if supply_rations > 0 {
        65 + supply_rations as u32
    } else {
        45
    };
    let morale_factor: u32 = (50 + (morale as u32) / 2).clamp(40, 110);
    (((geared * supply_factor) / 100) * morale_factor) / 100
}

fn pick_default_target_region(
    world: &WorldState,
    home_rid: RegionId,
    actor_id: ActorId,
) -> Option<RegionId> {
    let (hx, hy) = settlement_coords(world, home_rid);

    // Prefer nearest rival-controlled settlement
    let mut best_rival: Option<(i64, RegionId)> = None;
    let mut best_any: Option<(i64, RegionId)> = None;

    for &rid in world.graph.regions.keys() {
        if rid == home_rid {
            continue;
        }
        let (tx, ty) = settlement_coords(world, rid);
        let d2 = ((tx as i64 - hx as i64).pow(2)) + ((ty as i64 - hy as i64).pow(2));
        let owner = world.graph.region_controller.get(&rid).copied().flatten();
        let is_rival = owner.map(|o| o != actor_id).unwrap_or(true);
        if is_rival {
            match best_rival {
                None => best_rival = Some((d2, rid)),
                Some((bd, brid)) if d2 < bd || (d2 == bd && rid < brid) => {
                    best_rival = Some((d2, rid));
                }
                _ => {}
            }
        }
        match best_any {
            None => best_any = Some((d2, rid)),
            Some((bd, brid)) if d2 < bd || (d2 == bd && rid < brid) => {
                best_any = Some((d2, rid));
            }
            _ => {}
        }
    }

    best_rival.or(best_any).map(|(_, rid)| rid)
}

fn strategic_seams_near(world: &WorldState, rid: RegionId) -> (bool, bool, bool, bool) {
    let (ax, ay) = settlement_coords(world, rid);
    let mut has_iron = false;
    let mut has_coal = false;
    let mut has_copper = false;
    let mut has_oil = false;

    for sm in &world.worldmap.seams {
        let dx = sm.x as i32 - ax as i32;
        let dy = sm.y as i32 - ay as i32;
        if dx * dx + dy * dy <= 44 * 44 {
            match sm.kind {
                DEPOSIT_IRON_ORE => has_iron = true,
                DEPOSIT_COAL_SEAM => has_coal = true,
                DEPOSIT_COPPER_ORE => has_copper = true,
                DEPOSIT_CRUDE_OIL_SEEP => has_oil = true,
                _ => {}
            }
        }
    }
    (has_iron, has_coal, has_copper, has_oil)
}

fn step_axis(cur: i8, target: i32, is_seed: bool) -> i8 {
    let clamped_target = target.clamp(-95, 95);
    if is_seed {
        return clamped_target.clamp(-80, 80) as i8;
    }
    let cur_i = cur as i32;
    let diff = clamped_target - cur_i;
    if diff == 0 {
        return cur;
    }
    let delta = if diff.abs() <= 3 {
        diff
    } else if diff.abs() <= 12 {
        diff.signum() * diff.abs().clamp(3, 6)
    } else {
        (diff / 2).clamp(-18, 18)
    };
    (cur_i + delta).clamp(-100, 100) as i8
}

/// Recompute downstream regional ideologies, ethos labels, war weariness, and tension scores
/// strictly from real lived workplaces, tech blueprints, geology/ecology, and active levies.
pub fn update_ideologies(world: &mut WorldState, tick: u64) {
    let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
    if region_ids.is_empty() {
        return;
    }

    // Pass 1: compute per-region profile, ethos, drift_summary, and war_weariness
    for &rid in &region_ids {
        let owner = world.graph.region_controller.get(&rid).copied().flatten();
        let existing = world.region_ideologies.get(&rid).cloned();
        let is_seed = tick <= 1 || existing.is_none();

        let active_levies_from_home = world
            .levies
            .iter()
            .filter(|l| l.home_region_id == rid && l.status != LevyStatus::Demobilized)
            .count() as i32;

        let mut war_weariness = existing.as_ref().map(|e| e.war_weariness).unwrap_or(0);
        if tick > 1 {
            if active_levies_from_home > 0 {
                war_weariness = war_weariness
                    .saturating_add((active_levies_from_home as u8).saturating_mul(3))
                    .min(100);
            } else {
                war_weariness = war_weariness.saturating_sub(2);
            }
        }

        // Workplaces in this region
        let mut foundry_cnt = 0i32;
        let mut mine_cnt = 0i32;
        let mut oil_cnt = 0i32;
        let mut kiln_cnt = 0i32;
        let mut farm_cnt = 0i32;
        let mut pasture_cnt = 0i32;
        let mut apoth_cnt = 0i32;
        let mut well_cnt = 0i32;
        let mut scribe_cnt = 0i32;
        let mut workshop_cnt = 0i32;
        let mut bazaar_cnt = 0i32;
        let mut wage_sum = 0i32;
        let mut wp_cnt = 0i32;
        let mut food_stock = 0u32;
        let mut farm_workers = 0usize;
        let mut total_workers = 0usize;
        let mut local_active_tech_names: BTreeSet<String> = BTreeSet::new();

        for wp in &world.workplaces {
            if wp.region_id != rid {
                continue;
            }
            wp_cnt += 1;
            wage_sum += wp.wage_offer as i32;
            total_workers += wp.worker_ids.len();
            if let Some(tn) = &wp.active_tech_name {
                local_active_tech_names.insert(tn.clone());
            }
            match wp.kind {
                WorkplaceKind::Foundry => foundry_cnt += 1,
                WorkplaceKind::MineShaft => mine_cnt += 1,
                WorkplaceKind::OilDerrick => oil_cnt += 1,
                WorkplaceKind::Kiln => kiln_cnt += 1,
                WorkplaceKind::FarmPlot => {
                    farm_cnt += 1;
                    food_stock += wp.output_stock;
                    farm_workers += wp.worker_ids.len();
                }
                WorkplaceKind::PasturePen => {
                    pasture_cnt += 1;
                    farm_workers += wp.worker_ids.len();
                }
                WorkplaceKind::Bakery => {
                    food_stock += wp.output_stock;
                }
                WorkplaceKind::Apothecary => apoth_cnt += 1,
                WorkplaceKind::WellPump => well_cnt += 1,
                WorkplaceKind::ScribeHall => scribe_cnt += 1,
                WorkplaceKind::Workshop => workshop_cnt += 1,
                WorkplaceKind::Bazaar => bazaar_cnt += 1,
                WorkplaceKind::QuarryPit | WorkplaceKind::Sawmill => {}
            }
        }
        let avg_wage = if wp_cnt > 0 { wage_sum / wp_cnt } else { 14 };

        // Tech blueprints local to this region or owned by its actor
        let mut industrial_tech_push = 0i32;
        let mut exclusive_bp_cnt = 0i32;
        let mut shared_bp_cnt = 0i32;
        for bp in &world.tech_blueprints {
            let is_local = bp.origin_region_id == rid
                || local_active_tech_names.contains(&bp.name)
                || owner.map(|a| bp.origin_actor_id == Some(a)).unwrap_or(false);
            if !is_local {
                continue;
            }
            industrial_tech_push += match bp.domain {
                TechDomain::InternalCombustion => 24,
                TechDomain::SteamPower => 20,
                TechDomain::ElectricalGrid => 14,
                TechDomain::Refining => 14,
                TechDomain::ThermalSmelting => 12,
                TechDomain::Hauling => 6,
                _ => 2,
            };
            if bp.known_by_actors.len() <= 1 {
                exclusive_bp_cnt += 1;
            } else {
                shared_bp_cnt += 1;
            }
        }

        // Worldmap biome, salinity, fertility, seams, corridors
        let (ax, ay) = settlement_coords(world, rid);
        let anchor_biome = world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| a.biome)
            .unwrap_or(BIOME_ALLUVIAL_PLAIN);
        let (mut avg_salinity, mut avg_fertility) = (50i32, 140i32);
        if world.worldmap.is_initialized() {
            let max_x = world.worldmap.width.saturating_sub(1) as i32;
            let max_y = world.worldmap.height.saturating_sub(1) as i32;
            let x0 = (ax as i32 - 10).clamp(0, max_x);
            let x1 = (ax as i32 + 10).clamp(0, max_x);
            let y0 = (ay as i32 - 10).clamp(0, max_y);
            let y1 = (ay as i32 + 10).clamp(0, max_y);
            let mut sal_sum = 0i32;
            let mut fert_sum = 0i32;
            let mut samples = 0i32;
            let mut ty = y0;
            while ty <= y1 {
                let mut tx = x0;
                while tx <= x1 {
                    let ux = tx as u16;
                    let uy = ty as u16;
                    if world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER {
                        sal_sum += world.worldmap.get_salinity(ux, uy) as i32;
                        fert_sum += world.worldmap.get_fertility(ux, uy) as i32;
                        samples += 1;
                    }
                    tx += 2;
                }
                ty += 2;
            }
            if samples > 0 {
                avg_salinity = sal_sum / samples;
                avg_fertility = fert_sum / samples;
            }
        }

        let (has_iron, has_coal, has_copper, has_oil) = strategic_seams_near(world, rid);
        let seam_ind_bonus = (if has_iron { 16 } else { 0 })
            + (if has_coal { 16 } else { 0 })
            + (if has_oil { 18 } else { 0 });
        let corridor_cnt = world
            .worldmap
            .corridors
            .iter()
            .filter(|c| c.from_region == rid || c.to_region == rid)
            .count() as i32;

        // Living citizens hunger stress
        let mut hunger_sum = 0i32;
        let mut pop_cnt = 0i32;
        for p in &world.people {
            if p.alive && p.region_id == rid {
                hunger_sum += p.hunger as i32;
                pop_cnt += 1;
            }
        }
        let avg_hunger = if pop_cnt > 0 { hunger_sum / pop_cnt } else { 20 };

        // Unrest, capital status, treasury
        let mut unrest_sum = 0.0f64;
        let mut est_cnt = 0usize;
        for est in world.graph.estates.values() {
            if est.region_id == rid {
                unrest_sum += est.unrest;
                est_cnt += 1;
            }
        }
        let avg_unrest = if est_cnt > 0 {
            unrest_sum / est_cnt as f64
        } else {
            0.20
        };
        let is_capital = owner
            .and_then(|aid| world.graph.actor_capital_region(aid))
            .map(|cap| cap == rid)
            .unwrap_or(false);
        let treasury = owner
            .and_then(|aid| world.currencies.get(&aid))
            .map(|c| c.treasury_coin)
            .unwrap_or(100.0);

        // Compute target axis values (-95..=95)
        // 1. ecology_vs_industry (- Ecology, + Industry)
        let biome_ei = match anchor_biome {
            BIOME_HIGHLAND_STONE => 18,
            BIOME_ARID_OIL_BASIN => 20,
            BIOME_ANCIENT_RUIN_FIELD => 18,
            BIOME_ALLUVIAL_PLAIN => -24,
            BIOME_COASTAL_MARSH => -22,
            BIOME_HARDWOOD_FOREST => -16,
            BIOME_GRASSLAND_PASTURE => -12,
            _ => 0,
        };
        let active_mine_ind = if has_iron || has_coal || has_oil {
            mine_cnt * 14
        } else {
            0
        };
        let ind_push = foundry_cnt * 12
            + active_mine_ind
            + oil_cnt * 18
            + kiln_cnt * 5
            + industrial_tech_push
            + seam_ind_bonus;
        let eco_push = farm_cnt * 14
            + pasture_cnt * 10
            + apoth_cnt * 14
            + well_cnt * 8
            + if avg_salinity > 90 {
                ((avg_salinity - 80) / 2).min(38)
            } else {
                0
            }
            + if avg_fertility < 105 {
                ((110 - avg_fertility) / 3).min(28)
            } else {
                0
            };
        let target_ei = biome_ei + ind_push - eco_push;

        // 2. commons_vs_guild (- Commons, + Guild)
        let guild_push = ((avg_wage - 14).max(0) * 5).min(32)
            + scribe_cnt * 14
            + workshop_cnt * 14
            + foundry_cnt * 8
            + bazaar_cnt * 6
            + if has_copper { 26 } else { 0 }
            + if !has_iron && has_copper { 10 } else { 0 };
        let food_stress_push = if avg_hunger > 40 {
            ((avg_hunger - 35) / 2).min(28)
        } else {
            0
        } + if food_stock < 12 { 14 } else { 0 };
        let broad_farm_push = farm_cnt * 14
            + pasture_cnt * 8
            + if matches!(anchor_biome, BIOME_ALLUVIAL_PLAIN | BIOME_COASTAL_MARSH) {
                18
            } else {
                0
            }
            + if total_workers > 0 && farm_workers * 3 >= total_workers {
                12
            } else {
                0
            };
        let (tenure_cg, tenure_as) = match world.region_tenure.get(&rid).copied() {
            Some(LandTenure::Commons) => (-18, -6),
            Some(LandTenure::Freehold) => (-6, -18),
            Some(LandTenure::GuildCharter) => (18, 6),
            Some(LandTenure::CrownLease) => (6, 18),
            None => (0, 0),
        };
        let target_cg = guild_push - food_stress_push - broad_farm_push + tenure_cg;

        // 3. open_vs_secret (- Open, + Secret)
        let basin_secret_push = if matches!(anchor_biome, BIOME_ARID_OIL_BASIN | BIOME_ANCIENT_RUIN_FIELD)
            || has_oil
        {
            26
        } else {
            0
        };
        let secret_push = (exclusive_bp_cnt * 18).min(54) + scribe_cnt * 8 + basin_secret_push;
        let open_push = (shared_bp_cnt * 16).min(48)
            + bazaar_cnt * 12
            + (corridor_cnt * 5).min(20)
            + if has_copper { 12 } else { 0 };
        let target_os = secret_push - open_push;

        // 4. autonomy_vs_state (- Autonomy, + State)
        let state_push = (if is_capital { 22 } else { 0 })
            + if has_iron && has_coal { 14 } else { 0 }
            + if treasury >= 250.0 {
                18
            } else if treasury >= 140.0 {
                8
            } else {
                0
            }
            + if avg_unrest < 0.25 { 10 } else { 0 };
        let autonomy_push = (war_weariness as i32 * 2) / 3
            + active_levies_from_home * 16
            + if avg_unrest > 0.35 {
                (((avg_unrest - 0.30) * 65.0) as i32).min(35)
            } else {
                0
            }
            + if !is_capital { 12 } else { 0 };
        let target_as = state_push - autonomy_push + tenure_as;

        let cur_prof = existing.as_ref().map(|e| e.profile).unwrap_or_default();
        let next_profile = IdeologyProfile {
            commons_vs_guild: step_axis(cur_prof.commons_vs_guild, target_cg, is_seed),
            ecology_vs_industry: step_axis(cur_prof.ecology_vs_industry, target_ei, is_seed),
            open_vs_secret: step_axis(cur_prof.open_vs_secret, target_os, is_seed),
            autonomy_vs_state: step_axis(cur_prof.autonomy_vs_state, target_as, is_seed),
        };

        // Human-readable drift_summary highlighting top real drivers
        let mut drivers: Vec<(i32, &'static str)> = Vec::new();
        if target_ei >= 14 {
            if industrial_tech_push >= 14 {
                drivers.push((target_ei, "Foundry & steam boom (+Industry)"));
            } else {
                drivers.push((target_ei, "Mines & fuel seams (+Industry)"));
            }
        } else if target_ei <= -14 {
            if avg_salinity > 90 || avg_fertility < 105 {
                drivers.push((-target_ei, "Salinity & soil stewardship (+Ecology)"));
            } else {
                drivers.push((-target_ei, "Farms & apothecaries (+Ecology)"));
            }
        }
        if target_cg >= 14 {
            if !has_iron {
                drivers.push((target_cg, "Guild halls & scarce iron (+Guild)"));
            } else {
                drivers.push((target_cg, "High guild wages & workshops (+Guild)"));
            }
        } else if target_cg <= -14 {
            if food_stress_push >= 14 {
                drivers.push((-target_cg, "Food stress & mutual aid (+Commons)"));
            } else {
                drivers.push((-target_cg, "Broad farming commons (+Commons)"));
            }
        }
        if target_os >= 12 {
            drivers.push((target_os, "Exclusive blueprints (+Secret)"));
        } else if target_os <= -12 {
            drivers.push((-target_os, "Shared tech & trade bazaars (+Open)"));
        }
        if target_as >= 14 {
            drivers.push((target_as, "Capital treasury & order (+State)"));
        } else if target_as <= -14 {
            if active_levies_from_home > 0 || war_weariness >= 15 {
                drivers.push((-target_as, "Conscription & war weariness (+Autonomy)"));
            } else {
                drivers.push((-target_as, "Frontier self-rule (+Autonomy)"));
            }
        }

        drivers.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let drift_summary = if drivers.is_empty() {
            "Steady civic balance".to_string()
        } else {
            drivers
                .into_iter()
                .take(2)
                .map(|(_, s)| s)
                .collect::<Vec<_>>()
                .join("; ")
        };

        let dominant_ethos = next_profile.dominant_ethos();
        world.region_ideologies.insert(
            rid,
            RegionIdeologyState {
                region_id: rid,
                profile: next_profile,
                dominant_ethos,
                drift_summary,
                war_weariness,
                tension_score: existing.as_ref().map(|e| e.tension_score).unwrap_or(0),
            },
        );
    }

    // Pass 2: compute per-region tension_score (0..=100).
    // Before First Contact: calm (5..=18).
    // After First Contact: sharp ideological divergence (tension_with * 1.3),
    // missing strategic resource gaps (+15 per Iron/Coal/Copper/Oil held by a contacted rival),
    // border/unrest pressure, skirmishes, and war weariness.
    let profiles_snap: BTreeMap<RegionId, IdeologyProfile> = world
        .region_ideologies
        .iter()
        .map(|(&rid, st)| (rid, st.profile))
        .collect();
    let seams_snap: BTreeMap<RegionId, (bool, bool, bool, bool)> = region_ids
        .iter()
        .map(|&rid| (rid, strategic_seams_near(world, rid)))
        .collect();

    // Aggregate strategic resource holdings per actor across all owned regions
    let mut actor_seams: BTreeMap<ActorId, (bool, bool, bool, bool)> = BTreeMap::new();
    for (&rid, &s) in &seams_snap {
        if let Some(aid) = world.graph.region_controller.get(&rid).copied().flatten() {
            let entry = actor_seams.entry(aid).or_insert((false, false, false, false));
            entry.0 |= s.0;
            entry.1 |= s.1;
            entry.2 |= s.2;
            entry.3 |= s.3;
        }
    }

    // Water-rights grievance from upstream rival actors sharing a river_id
    let mut water_grievance_map: BTreeMap<RegionId, (u32, bool)> = BTreeMap::new();
    let mut upstream_friction_map: BTreeMap<RegionId, u32> = BTreeMap::new();
    for (&down_rid, down_rm) in &world.region_river_metrics {
        let Some(down_owner) = world
            .graph
            .region_controller
            .get(&down_rid)
            .copied()
            .flatten()
        else {
            continue;
        };
        if down_rm.effluent < 0.30 && down_rm.water_flow >= 0.72 {
            continue;
        }
        let upstream_rivals: Vec<RegionId> = world
            .region_river_metrics
            .iter()
            .filter(|&(&up_rid, up_rm)| {
                up_rid != down_rid
                    && up_rm.river_id == down_rm.river_id
                    && up_rm.river_pos_pct < down_rm.river_pos_pct
                    && world
                        .graph
                        .region_controller
                        .get(&up_rid)
                        .copied()
                        .flatten()
                        .map(|uo| uo != down_owner)
                        .unwrap_or(false)
            })
            .map(|(&up_rid, _)| up_rid)
            .collect();
        if upstream_rivals.is_empty() {
            continue;
        }
        let severe = down_rm.effluent >= 0.45 || down_rm.water_flow < 0.60;
        let mut term: u32 = 10;
        if down_rm.effluent >= 0.45 {
            term += 8;
        } else if down_rm.effluent >= 0.30 {
            term += 4;
        }
        if down_rm.water_flow < 0.60 {
            term += 8;
        } else if down_rm.water_flow < 0.72 {
            term += 4;
        }
        term = term.clamp(10, 24);
        water_grievance_map.insert(down_rid, (term, severe));
        if severe {
            for up_rid in upstream_rivals {
                let entry = upstream_friction_map.entry(up_rid).or_insert(0);
                *entry = (*entry).max(8);
            }
        }
    }

    for &rid in &region_ids {
        let my_owner = world.graph.region_controller.get(&rid).copied().flatten();
        let my_prof = profiles_snap.get(&rid).copied().unwrap_or_default();
        let (ax, ay) = settlement_coords(world, rid);
        let (water_grievance_term, water_grievance_severe) =
            water_grievance_map.get(&rid).copied().unwrap_or((0, false));
        let water_upstream_term = upstream_friction_map.get(&rid).copied().unwrap_or(0);
        let water_term = water_grievance_term + water_upstream_term;

        // Local unrest for border/civic pressure
        let mut unrest_sum = 0.0f64;
        let mut est_cnt = 0usize;
        for est in world.graph.estates.values() {
            if est.region_id == rid {
                unrest_sum += est.unrest;
                est_cnt += 1;
            }
        }
        let avg_unrest = if est_cnt > 0 {
            unrest_sum / est_cnt as f64
        } else {
            0.20
        };

        // Determine contacted rival sovereigns via First Contact records
        let mut contacted_rivals: BTreeSet<ActorId> = BTreeSet::new();
        if !world.first_contacts.is_empty() {
            if let Some(me) = my_owner {
                for fc in &world.first_contacts {
                    if fc.actor_a == me && fc.actor_b != me {
                        contacted_rivals.insert(fc.actor_b);
                    } else if fc.actor_b == me && fc.actor_a != me {
                        contacted_rivals.insert(fc.actor_a);
                    }
                }
            }
        }

        // Active border disputes involving this region's controller (escalating tension_bonus each)
        let dispute_term: u32 = my_owner
            .map(|me| {
                world
                    .border_disputes
                    .iter()
                    .filter(|d| d.actor_a == me || d.actor_b == me)
                    .map(|d| {
                        let age_bonus = crate::worldmap_v2::border_dispute_tension_bonus(
                            tick.saturating_sub(d.opened_tick),
                        );
                        d.tension_bonus.max(age_bonus).max(0) as u32
                    })
                    .sum()
            })
            .unwrap_or(0);

        if contacted_rivals.is_empty() {
            // Pre-contact calm isolation (5..=18), escalated if border disputes or water-rights grievances are active
            if let Some(st) = world.region_ideologies.get_mut(&rid) {
                let unrest_bump = (avg_unrest * 10.0).round() as u32;
                let wear_bump = (st.war_weariness as u32) / 12;
                if dispute_term == 0 && water_term == 0 {
                    st.tension_score = (6 + unrest_bump + wear_bump).clamp(5, 18) as u8;
                } else {
                    st.tension_score =
                        (6 + unrest_bump + wear_bump + dispute_term + water_term).min(100) as u8;
                }
                if water_grievance_severe && !st.drift_summary.contains("water-rights") {
                    if st.drift_summary == "Steady civic balance" {
                        st.drift_summary = "Upstream water-rights grievance".to_string();
                    } else {
                        st.drift_summary
                            .push_str("; Upstream water-rights grievance");
                    }
                }
            }
            continue;
        }

        let my_holdings = my_owner
            .and_then(|aid| actor_seams.get(&aid).copied())
            .unwrap_or_else(|| seams_snap.get(&rid).copied().unwrap_or((false, false, false, false)));

        let mut max_ideo_dist: u8 = 0;
        let mut max_gap_term: u32 = 0;
        for &rival_aid in &contacted_rivals {
            for &rrid in &region_ids {
                if world.graph.region_controller.get(&rrid).copied().flatten() == Some(rival_aid) {
                    if let Some(rprof) = profiles_snap.get(&rrid) {
                        max_ideo_dist = max_ideo_dist.max(my_prof.tension_with(rprof));
                    }
                }
            }
            let r_holdings = actor_seams
                .get(&rival_aid)
                .copied()
                .unwrap_or((false, false, false, false));
            let mut gap = 0u32;
            if !my_holdings.0 && r_holdings.0 {
                gap += 15; // missing Iron
            }
            if !my_holdings.1 && r_holdings.1 {
                gap += 15; // missing Coal
            }
            if !my_holdings.2 && r_holdings.2 {
                gap += 15; // missing Copper
            }
            if !my_holdings.3 && r_holdings.3 {
                gap += 15; // missing CrudeOil
            }
            max_gap_term = max_gap_term.max(gap);
        }

        let has_rival_corridor = world.built_corridors.iter().any(|&(a, b)| {
            a == rid
                && world
                    .graph
                    .region_controller
                    .get(&b)
                    .copied()
                    .flatten()
                    .map(|o| contacted_rivals.contains(&o))
                    .unwrap_or(false)
        });
        let border_term: u32 = if has_rival_corridor { 8 } else { 0 };
        let unrest_term: u32 = ((avg_unrest * 18.0).round() as u32).min(14);

        let recent_skirmishes: u32 = world
            .skirmishes
            .iter()
            .filter(|sk| {
                tick.saturating_sub(sk.tick) <= 80
                    && (my_owner
                        .map(|a| sk.attacker_actor_id == a || sk.defender_actor_id == a)
                        .unwrap_or(false)
                        || dist_sq(sk.x as f32, sk.y as f32, ax as f32, ay as f32) <= 40.0 * 40.0)
            })
            .count() as u32;
        let skirmish_term = (recent_skirmishes * 10).min(25);

        if let Some(st) = world.region_ideologies.get_mut(&rid) {
            let weariness_term = (st.war_weariness as u32) / 4;
            let ideo_term = ((max_ideo_dist as u32) * 130) / 100;
            let raw = ideo_term
                + max_gap_term
                + border_term
                + unrest_term
                + skirmish_term
                + weariness_term
                + dispute_term
                + water_term;
            st.tension_score = raw.min(100) as u8;
            if water_grievance_severe && !st.drift_summary.contains("water-rights") {
                if st.drift_summary == "Steady civic balance" {
                    st.drift_summary = "Upstream water-rights grievance".to_string();
                } else {
                    st.drift_summary
                        .push_str("; Upstream water-rights grievance");
                }
            }
        }
    }
}

fn demobilize_levy(world: &mut WorldState, bus: &mut EventBus, tick: u64, levy_idx: usize) -> usize {
    if levy_idx >= world.levies.len() {
        return 0;
    }
    if world.levies[levy_idx].status == LevyStatus::Demobilized {
        return 0;
    }

    let levy_id = world.levies[levy_idx].id;
    let levy_name = world.levies[levy_idx].name.clone();
    let actor_id = world.levies[levy_idx].actor_id;
    let home_rid = world.levies[levy_idx].home_region_id;
    let member_ids = world.levies[levy_idx].member_person_ids.clone();
    let former_map: BTreeMap<u32, u32> = world.levies[levy_idx]
        .former_workplaces
        .iter()
        .copied()
        .collect();

    let mut restored_workers = 0usize;
    for pid in member_ids {
        let Some(pi) = world.people.iter().position(|p| p.id == pid) else {
            continue;
        };
        if !world.people[pi].alive {
            continue;
        }

        let mut returned_to_wp: Option<(u32, u32, String)> = None;
        if let Some(&former_wp_id) = former_map.get(&pid) {
            if let Some(wp) = world.workplaces.iter_mut().find(|w| w.id == former_wp_id) {
                let cap = (wp.max_workers as usize).saturating_add(2);
                if wp.worker_ids.contains(&pid) || wp.worker_ids.len() < cap {
                    if !wp.worker_ids.contains(&pid) {
                        wp.worker_ids.push(pid);
                    }
                    let pname = world.people[pi].name.clone();
                    push_workplace_log(wp, format!("t{tick}: {pname} returned from {levy_name}"));
                    returned_to_wp = Some((
                        wp.id,
                        wp.primary_skill_id,
                        format!("{} at {}", wp.kind.work_verb(), wp.name),
                    ));
                    restored_workers += 1;
                }
            }
        }

        let p = &mut world.people[pi];
        if let Some((wp_id, skill_id, label)) = returned_to_wp {
            p.workplace_id = Some(wp_id);
            refresh_person_civilian_title(p, Some(skill_id), &world.skill_registry);
            p.activity_label = label;
        } else {
            p.workplace_id = None;
            refresh_person_civilian_title(p, None, &world.skill_registry);
            p.activity_label = "Resting at household".to_string();
        }
        p.world_x = p.home_wx as f32;
        p.world_y = p.home_wy as f32;
        p.log_event(
            tick,
            format!("Demobilized from {levy_name}; returned to workplace"),
        );
    }

    world.levies[levy_idx].status = LevyStatus::Demobilized;
    world.levies[levy_idx].strength_score = 0;

    if let Some(ideo) = world.region_ideologies.get_mut(&home_rid) {
        ideo.war_weariness = ideo.war_weariness.saturating_sub(5);
    }

    for tr in &mut world.supply_trains {
        if tr.levy_id == levy_id && !tr.intercepted {
            tr.returning = true;
        }
    }

    let summary = format!(
        "Demobilized {levy_name}; {restored_workers} surviving citizens returned to their former workplaces"
    );
    bus.emit(
        tick,
        "conflict_v2",
        EventKind::CitizenMilestone,
        home_rid,
        vec![actor_id],
        serde_json::json!({
            "kind": "levy_demobilized",
            "levy_id": levy_id,
            "levy_name": levy_name,
            "restored_workers": restored_workers,
            "summary": summary,
        }),
        ChronicleTier::Minor,
    );

    restored_workers
}

fn apply_skirmish_casualties(
    world: &mut WorldState,
    tick: u64,
    levy_i: usize,
    count: usize,
    note: &str,
    opp_gear: GearTier,
) -> u32 {
    let levy_actor = world.levies[levy_i].actor_id;
    let base_fatal_pct = gear_lethality_pct(opp_gear);
    let mut applied = 0u32;
    for _ in 0..count {
        if let Some(pid) = world.levies[levy_i].member_person_ids.pop() {
            let mut fallen_legacy: Option<(f64, u32, RegionId)> = None;
            if let Some(p) = world.people.iter_mut().find(|p| p.id == pid && p.alive) {
                let fatal_pct = if p.health <= 35 {
                    (base_fatal_pct + 10).min(50)
                } else {
                    base_fatal_pct
                };
                let roll = (tick.wrapping_mul(31)
                    ^ (pid as u64).wrapping_mul(17)
                    ^ (applied as u64).wrapping_mul(13))
                    % 100;
                let fatal = roll < fatal_pct;
                if fatal {
                    p.alive = false;
                    p.health = 0;
                    p.workplace_id = None;
                    p.activity_label = "Fallen in battle".to_string();
                    p.log_event(tick, format!("Fell at {note} skirmish"));
                    if p.coin_savings > 0.0 {
                        fallen_legacy = Some((p.coin_savings, p.household_id, p.region_id));
                        p.coin_savings = 0.0;
                    }
                } else {
                    p.health = p.health.saturating_sub(25).max(20);
                    p.world_x = p.home_wx as f32;
                    p.world_y = p.home_wy as f32;
                    p.workplace_id = None;
                    p.activity_label = "Recovering from battle wounds".to_string();
                    p.log_event(
                        tick,
                        format!("Wounded at {note} skirmish; sent home to recover"),
                    );
                }
                applied += 1;
            }
            // Strictly conserve fallen soldier's coin_savings into household heir or treasury
            if let Some((legacy_coin, hh_id, p_rid)) = fallen_legacy {
                let heir_idx = world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && p.region_id == p_rid && p.household_id == hh_id)
                    .min_by_key(|(_, p)| p.id)
                    .map(|(idx, _)| idx);
                if let Some(hidx) = heir_idx {
                    let h = &mut world.people[hidx];
                    h.coin_savings = ((h.coin_savings + legacy_coin) * 100.0).round() / 100.0;
                } else if let Some(curr) = world.currencies.get_mut(&levy_actor) {
                    curr.treasury_coin =
                        ((curr.treasury_coin + legacy_coin) * 100.0).round() / 100.0;
                } else if let Some(fallback_idx) = world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && p.region_id == p_rid)
                    .min_by_key(|(_, p)| p.id)
                    .map(|(idx, _)| idx)
                {
                    let h = &mut world.people[fallback_idx];
                    h.coin_savings = ((h.coin_savings + legacy_coin) * 100.0).round() / 100.0;
                } else if let Some(p) = world.people.iter_mut().find(|p| p.id == pid) {
                    p.coin_savings = legacy_coin;
                }
            }
        }
    }
    applied
}

fn ensure_route_starts_at_home(world: &WorldState, levy: &mut CitizenLevy) {
    let home_pos = settlement_coords(world, levy.home_region_id);
    let cur_pos = (levy.x.round().max(0.0) as u16, levy.y.round().max(0.0) as u16);
    let starts_near_home = levy
        .route_tiles
        .first()
        .map(|&(rx, ry)| {
            let dx = rx as i32 - home_pos.0 as i32;
            let dy = ry as i32 - home_pos.1 as i32;
            dx * dx + dy * dy <= 9
        })
        .unwrap_or(false);

    if !starts_near_home || levy.route_tiles.is_empty() {
        let mut path = bresenham_line(home_pos, cur_pos);
        if path.is_empty() {
            path.push(home_pos);
        }
        levy.route_idx = path.len().saturating_sub(1);
        levy.route_tiles = path;
    } else if levy.route_idx >= levy.route_tiles.len() {
        levy.route_idx = levy.route_tiles.len().saturating_sub(1);
    }
}

fn canonical_actor_pair_key(a: ActorId, b: ActorId) -> String {
    let lo = a.0.min(b.0);
    let hi = a.0.max(b.0);
    format!("{lo}:{hi}")
}

fn closest_owned_region_to(
    world: &WorldState,
    actor: ActorId,
    x: u16,
    y: u16,
) -> Option<(RegionId, i64)> {
    world
        .graph
        .actor_regions(actor)
        .into_iter()
        .map(|rid| {
            let (ax, ay) = settlement_coords(world, rid);
            let dx = ax as i64 - x as i64;
            let dy = ay as i64 - y as i64;
            (rid, dx * dx + dy * dy)
        })
        .min_by_key(|&(rid, d2)| (d2, rid))
}

fn frontier_regions_near_dispute(
    world: &WorldState,
    actor: ActorId,
    bx: u16,
    by: u16,
) -> Vec<RegionId> {
    let mut owned: Vec<(i64, RegionId)> = world
        .graph
        .actor_regions(actor)
        .into_iter()
        .map(|rid| {
            let (ax, ay) = settlement_coords(world, rid);
            let dx = ax as i64 - bx as i64;
            let dy = ay as i64 - by as i64;
            (dx * dx + dy * dy, rid)
        })
        .collect();
    owned.sort_by_key(|&(d2, rid)| (d2, rid));

    let nearby: Vec<RegionId> = owned
        .iter()
        .filter(|&&(d2, _)| d2 <= 45 * 45)
        .map(|&(_, rid)| rid)
        .collect();
    if !nearby.is_empty() {
        nearby
    } else {
        owned.into_iter().take(1).map(|(_, rid)| rid).collect()
    }
}

fn apply_border_dispute_pain(world: &mut WorldState, bus: &mut EventBus, tick: u64) {
    if world.border_disputes.is_empty() {
        return;
    }

    const RAW_DISRUPT_ORDER: [CommodityKind; 6] = [
        CommodityKind::IronOre,
        CommodityKind::Coal,
        CommodityKind::CopperOre,
        CommodityKind::Timber,
        CommodityKind::Stone,
        CommodityKind::Grain,
    ];

    let mut disputes: Vec<BorderDispute> = world.border_disputes.clone();
    disputes.sort_by_key(|d| d.id);

    // Keep stored tension_bonus fresh with dispute age even if conflict_v2 ticks standalone.
    for d in &mut world.border_disputes {
        d.tension_bonus =
            crate::worldmap_v2::border_dispute_tension_bonus(tick.saturating_sub(d.opened_tick));
    }

    let mut harassed_convoys: BTreeSet<u32> = BTreeSet::new();

    for bd in disputes {
        let age = tick.saturating_sub(bd.opened_tick);
        let tier: u32 = if age >= 180 {
            3
        } else if age >= 60 {
            2
        } else {
            1
        };

        let rids_a = frontier_regions_near_dispute(world, bd.actor_a, bd.x, bd.y);
        let rids_b = frontier_regions_near_dispute(world, bd.actor_b, bd.x, bd.y);

        // 1. Civic unrest drain on estates in frontier regions (+0.012 * tier, clamped <= 0.85)
        let mut frontier_set: BTreeSet<RegionId> = BTreeSet::new();
        for &rid in rids_a.iter().chain(rids_b.iter()) {
            frontier_set.insert(rid);
        }
        if !frontier_set.is_empty() {
            let unrest_delta = 0.012 * (tier as f64);
            for est in world.graph.estates.values_mut() {
                if frontier_set.contains(&est.region_id) && est.unrest < 0.85 {
                    est.unrest = (est.unrest + unrest_delta).min(0.85);
                }
            }
        }

        // 2. Contested-border seam/stock disruption (strictly mass-conserved into sunk_consumed)
        let nearby_seam_commodity: Option<CommodityKind> = world
            .worldmap
            .seams
            .iter()
            .filter_map(|sm| {
                let dx = sm.x as i64 - bd.x as i64;
                let dy = sm.y as i64 - bd.y as i64;
                let d2 = dx * dx + dy * dy;
                if d2 <= 24 * 24 {
                    CommodityKind::from_deposit_kind(sm.kind).map(|c| (d2, sm.id, c))
                } else {
                    None
                }
            })
            .min_by_key(|&(d2, sid, _)| (d2, sid))
            .map(|(_, _, c)| c);

        let mut primary_rids: Vec<RegionId> = Vec::new();
        if let Some(&ra) = rids_a.first() {
            primary_rids.push(ra);
        }
        if let Some(&rb) = rids_b.first() {
            if !primary_rids.contains(&rb) {
                primary_rids.push(rb);
            }
        }
        for rid in primary_rids {
            let chosen: Option<(CommodityKind, u32)> =
                world.region_inventories.get(&rid).and_then(|inv| {
                    if let Some(sc) = nearby_seam_commodity {
                        let cur = inv.get(sc);
                        if cur > 8 {
                            return Some((sc, cur));
                        }
                    }
                    let mut best: Option<(CommodityKind, u32)> = None;
                    for &c in &RAW_DISRUPT_ORDER {
                        let cur = inv.get(c);
                        if cur > 8 {
                            match best {
                                None => best = Some((c, cur)),
                                Some((_, best_cur)) if cur > best_cur => best = Some((c, cur)),
                                _ => {}
                            }
                        }
                    }
                    best
                });

            if let Some((comm, cur)) = chosen {
                let want = tier.min(cur.saturating_sub(8)).max(1);
                let taken = world
                    .region_inventories
                    .entry(rid)
                    .or_default()
                    .take_up_to(comm, want);
                if taken > 0 {
                    if let Some(inv) = world.region_inventories.get_mut(&rid) {
                        inv.consumed_total = inv.consumed_total.saturating_add(taken as u64);
                    }
                    world.global_conservation.sunk_consumed = world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(taken as u64);
                }
            }
        }

        // 3. Border customs/convoy harassment on active non-bullion trade convoys within 18 tiles
        let convoy_count = world.trade_convoys.len();
        for ci in 0..convoy_count {
            let (cv_id, commodity, origin_rid, cx, cy, victim_actor, rival_actor, skim) = {
                let cv = &world.trade_convoys[ci];
                if cv.intercepted
                    || cv.is_bullion_settlement
                    || cv.qty == 0
                    || harassed_convoys.contains(&cv.id)
                {
                    continue;
                }
                if dist_sq(cv.x, cv.y, bd.x as f32, bd.y as f32) > 18.0 * 18.0 {
                    continue;
                }
                if (tick + cv.id as u64) % 5 != 0 {
                    continue;
                }
                let (victim, rival) = if cv.seller_actor_id == bd.actor_a {
                    (bd.actor_a, bd.actor_b)
                } else if cv.seller_actor_id == bd.actor_b {
                    (bd.actor_b, bd.actor_a)
                } else if cv.buyer_actor_id == bd.actor_a {
                    (bd.actor_a, bd.actor_b)
                } else if cv.buyer_actor_id == bd.actor_b {
                    (bd.actor_b, bd.actor_a)
                } else {
                    continue;
                };
                let raw_skim = ((cv.qty as f64) * 0.15).round() as u32;
                let skim = raw_skim.clamp(1, 4).min(cv.qty);
                if skim == 0 {
                    continue;
                }
                (
                    cv.id,
                    cv.commodity,
                    cv.origin_region_id,
                    cv.x,
                    cv.y,
                    victim,
                    rival,
                    skim,
                )
            };

            harassed_convoys.insert(cv_id);
            {
                let cv = &mut world.trade_convoys[ci];
                cv.qty = cv.qty.saturating_sub(skim);
                if cv.qty == 0 {
                    cv.intercepted = true;
                }
            }
            world.global_conservation.in_transit = world
                .global_conservation
                .in_transit
                .saturating_sub(skim as u64);

            let seized_to: Option<RegionId> =
                closest_owned_region_to(world, rival_actor, bd.x, bd.y)
                    .filter(|&(_, d2)| d2 <= 45 * 45)
                    .map(|(rid, _)| rid);

            if let Some(rival_rid) = seized_to {
                let rinv = world.region_inventories.entry(rival_rid).or_default();
                rinv.add(commodity, skim);
                rinv.imported_total = rinv.imported_total.saturating_add(skim as u64);
            } else {
                world.global_conservation.sunk_consumed = world
                    .global_conservation
                    .sunk_consumed
                    .saturating_add(skim as u64);
                let oinv = world.region_inventories.entry(origin_rid).or_default();
                oinv.consumed_total = oinv.consumed_total.saturating_add(skim as u64);
            }

            let victim_name = world
                .graph
                .actors
                .get(&victim_actor)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| victim_actor.to_string());
            let rival_name = world
                .graph
                .actors
                .get(&rival_actor)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| rival_actor.to_string());
            let primary_ent = seized_to.unwrap_or(origin_rid);
            let fate_note = if let Some(rrid) = seized_to {
                format!("diverted to {rival_name} ({rrid})")
            } else {
                "lost in border skirmishing".to_string()
            };
            let summary = format!(
                "Border irregulars harassed {victim_name} convoy #{cv_id} near dispute #{} ({},{}), skimming {skim} {} ({fate_note})",
                bd.id,
                bd.x,
                bd.y,
                commodity.label()
            );
            bus.emit(
                tick,
                "conflict_v2",
                EventKind::CitizenMilestone,
                primary_ent,
                vec![victim_actor, rival_actor],
                serde_json::json!({
                    "kind": "border_harassment",
                    "dispute_id": bd.id,
                    "convoy_id": cv_id,
                    "commodity": commodity.code(),
                    "skimmed_qty": skim,
                    "victim_actor": victim_actor,
                    "rival_actor": rival_actor,
                    "seized_to_region": seized_to,
                    "x": cx.round().max(0.0) as u16,
                    "y": cy.round().max(0.0) as u16,
                    "summary": summary,
                }),
                ChronicleTier::Minor,
            );
        }
    }
}

fn find_qualifying_militia_region(
    world: &WorldState,
    actor: ActorId,
    bx: u16,
    by: u16,
    min_tension: u8,
    max_weariness: u8,
    min_adults: usize,
    busy_ids: &BTreeSet<u32>,
) -> Option<(RegionId, u8, usize)> {
    let mut regions: Vec<(i64, RegionId)> = world
        .graph
        .actor_regions(actor)
        .into_iter()
        .map(|rid| {
            let (ax, ay) = settlement_coords(world, rid);
            let dx = ax as i64 - bx as i64;
            let dy = ay as i64 - by as i64;
            (dx * dx + dy * dy, rid)
        })
        .collect();
    regions.sort_by_key(|&(d2, rid)| (d2, rid));

    for (_, rid) in regions {
        let Some(ideo) = world.region_ideologies.get(&rid) else {
            continue;
        };
        if ideo.tension_score < min_tension || ideo.war_weariness >= max_weariness {
            continue;
        }
        let avail = world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid && !busy_ids.contains(&p.id))
            .count();
        if avail >= min_adults {
            return Some((rid, ideo.tension_score, avail));
        }
    }
    None
}

/// Milestone 4 module: downstream regional ideologies, real citizen conscription from workplaces,
/// crafted gear tiers, physical supply trains with interception, and contiguous chokepoint skirmishes.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ConflictV2Module {
    #[serde(default)]
    pub next_levy_id: u32,
    #[serde(default)]
    pub next_train_id: u32,
    #[serde(default)]
    pub next_skirmish_id: u32,
    #[serde(default, with = "protocol::vec_map")]
    pub pair_skirmish_tick: BTreeMap<(u32, u32), u64>,
    #[serde(default)]
    pub last_organic_clash_tick: BTreeMap<String, u64>,
    #[serde(default)]
    pub settlement_siege_ticks: BTreeMap<u32, (RegionId, u16)>,
}

impl ConflictV2Module {
    pub fn new() -> Self {
        Self {
            next_levy_id: 1,
            next_train_id: 1,
            next_skirmish_id: 1,
            pair_skirmish_tick: BTreeMap::new(),
            last_organic_clash_tick: BTreeMap::new(),
            settlement_siege_ticks: BTreeMap::new(),
        }
    }

    fn alloc_levy_id(&mut self, world: &WorldState) -> u32 {
        let max_existing = world.levies.iter().map(|l| l.id).max().unwrap_or(0);
        let id = self.next_levy_id.max(max_existing.saturating_add(1)).max(1);
        self.next_levy_id = id.saturating_add(1);
        id
    }

    fn alloc_train_id(&mut self, world: &WorldState) -> u32 {
        let max_existing = world.supply_trains.iter().map(|t| t.id).max().unwrap_or(0);
        let id = self.next_train_id.max(max_existing.saturating_add(1)).max(1);
        self.next_train_id = id.saturating_add(1);
        id
    }

    fn alloc_skirmish_id(&mut self, world: &WorldState) -> u32 {
        let max_existing = world.skirmishes.iter().map(|s| s.id).max().unwrap_or(0);
        let id = self
            .next_skirmish_id
            .max(max_existing.saturating_add(1))
            .max(1);
        self.next_skirmish_id = id.saturating_add(1);
        id
    }

    fn spawn_supply_train_for_levy(
        &mut self,
        world: &mut WorldState,
        levy_idx: usize,
        tick: u64,
    ) -> SupplyTrain {
        let levy_id = world.levies[levy_idx].id;
        let actor_id = world.levies[levy_idx].actor_id;
        let home_rid = world.levies[levy_idx].home_region_id;
        let lx = world.levies[levy_idx].x;
        let ly = world.levies[levy_idx].y;
        let mode = supply_mode_for_region(world, home_rid, Some(actor_id));
        let cap = mode.ration_capacity();

        // Draw real bread/grain from local Bakery / FarmPlot (1 food unit = 4 rations)
        let food_need = ((cap as u32) / 4).max(4);
        let _drawn = draw_local_rations(
            world,
            home_rid,
            food_need,
            tick,
            &format!("supply train for levy #{levy_id}"),
        );

        let home_pos = settlement_coords(world, home_rid);
        let levy_pos = (lx.round().max(0.0) as u16, ly.round().max(0.0) as u16);

        let route_tiles = {
            let lv = &world.levies[levy_idx];
            let starts_home = lv
                .route_tiles
                .first()
                .map(|&p| p == home_pos)
                .unwrap_or(false);
            let end_matches_levy = !lv.route_tiles.is_empty() && {
                let ei = lv.route_idx.min(lv.route_tiles.len().saturating_sub(1));
                let (ex, ey) = lv.route_tiles[ei];
                dist_sq(ex as f32, ey as f32, lx, ly) <= 4.0
            };
            if starts_home && end_matches_levy {
                let end_i = lv.route_idx.min(lv.route_tiles.len().saturating_sub(1));
                let mut rt = lv.route_tiles[..=end_i].to_vec();
                if rt.len() < 2 && lv.route_tiles.len() >= 2 {
                    rt = lv.route_tiles.clone();
                }
                rt
            } else {
                bresenham_line(home_pos, levy_pos)
            }
        };

        let start = route_tiles.first().copied().unwrap_or(home_pos);
        let train_id = self.alloc_train_id(world);
        let train = SupplyTrain {
            id: train_id,
            levy_id,
            actor_id,
            origin_region_id: home_rid,
            x: start.0 as f32,
            y: start.1 as f32,
            route_tiles,
            route_idx: 0,
            returning: false,
            mode,
            cargo_rations: cap,
            intercepted: false,
        };
        world.supply_trains.push(train.clone());
        train
    }

    #[allow(clippy::too_many_arguments)]
    fn muster_border_militia(
        &mut self,
        world: &mut WorldState,
        tick: u64,
        actor_id: ActorId,
        home_rid: RegionId,
        target_rid: RegionId,
        target_xy: (u16, u16),
        desired_count: usize,
        role_label: &str,
        busy_ids: &mut BTreeSet<u32>,
    ) -> Option<(u32, String, usize)> {
        let mut wp_remaining_workers: BTreeMap<u32, usize> = world
            .workplaces
            .iter()
            .filter(|wp| wp.region_id == home_rid)
            .map(|wp| (wp.id, wp.worker_ids.len()))
            .collect();

        let mut employed: Vec<(u16, u32, u32)> = Vec::new();
        let mut unemployed: Vec<(u16, u32)> = Vec::new();
        for p in &world.people {
            if !p.alive || p.region_id != home_rid || busy_ids.contains(&p.id) {
                continue;
            }
            let score = p.aptitudes.strength as u16 + p.aptitudes.dexterity as u16;
            if let Some(wid) = p.workplace_id {
                employed.push((score, p.id, wid));
            } else {
                unemployed.push((score, p.id));
            }
        }
        employed.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        unemployed.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut chosen_ids: Vec<u32> = Vec::with_capacity(desired_count);
        let mut deferred_last_workers: Vec<u32> = Vec::new();

        for &(_, pid, wid) in &employed {
            if chosen_ids.len() >= desired_count {
                break;
            }
            let rem = wp_remaining_workers.get(&wid).copied().unwrap_or(0);
            if rem > 1 {
                chosen_ids.push(pid);
                wp_remaining_workers.insert(wid, rem - 1);
            } else {
                deferred_last_workers.push(pid);
            }
        }
        for &(_, pid) in &unemployed {
            if chosen_ids.len() >= desired_count {
                break;
            }
            chosen_ids.push(pid);
        }
        for pid in deferred_last_workers {
            if chosen_ids.len() >= desired_count {
                break;
            }
            chosen_ids.push(pid);
        }

        if chosen_ids.is_empty() {
            return None;
        }

        let levy_id = self.alloc_levy_id(world);
        let region_name = world
            .graph
            .regions
            .get(&home_rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| format!("{home_rid}"));

        let needed_gear = (chosen_ids.len() as u32).saturating_mul(2);
        let preliminary_name = format!("{region_name} {role_label} #{levy_id}");
        let (gear_units_crafted, gear_tier) = draw_crafted_gear(
            world,
            home_rid,
            actor_id,
            needed_gear,
            tick,
            &preliminary_name,
        );
        let levy_name = preliminary_name;
        let soldier_title = soldier_title_for_tier(gear_tier);

        let mut former_workplaces: Vec<(u32, u32)> = Vec::new();
        for &pid in &chosen_ids {
            busy_ids.insert(pid);
            let Some(pi) = world.people.iter().position(|p| p.id == pid) else {
                continue;
            };
            let former_wp_id = world.people[pi].workplace_id;
            let wp_name = if let Some(wid) = former_wp_id {
                if let Some(wp) = world.workplaces.iter_mut().find(|w| w.id == wid) {
                    wp.worker_ids.retain(|&id| id != pid);
                    former_workplaces.push((pid, wid));
                    let pname = world.people[pi].name.clone();
                    push_workplace_log(
                        wp,
                        format!("t{tick}: {pname} rallied into {levy_name}"),
                    );
                    Some(wp.name.clone())
                } else {
                    None
                }
            } else {
                None
            };

            let p = &mut world.people[pi];
            p.workplace_id = None;
            p.emergent_title = soldier_title.to_string();
            p.activity_label = format!("Marching in {levy_name}");
            if let Some(wname) = wp_name {
                p.log_event(tick, format!("Rallied from {wname} into {levy_name}"));
            } else {
                p.log_event(tick, format!("Rallied from {region_name} into {levy_name}"));
            }
        }

        stamp_barracks_near(world, home_rid, actor_id);

        let home_pos = settlement_coords(world, home_rid);
        let mut route_tiles = bresenham_line(home_pos, target_xy);
        if route_tiles.is_empty() {
            route_tiles.push(home_pos);
        }
        let start_tile = route_tiles.first().copied().unwrap_or(home_pos);

        // Draw real local grain/bread rations (zero coin cost, strictly conserved)
        let wp_food = draw_local_rations(world, home_rid, 6, tick, &levy_name);
        let mut inv_food = 0u32;
        if wp_food < 6 {
            let need = 6 - wp_food;
            if let Some(inv) = world.region_inventories.get_mut(&home_rid) {
                let bread_avail = inv.get(CommodityKind::Bread).saturating_sub(4);
                let take_b = inv.take_up_to(CommodityKind::Bread, need.min(bread_avail));
                let rem = need.saturating_sub(take_b);
                let grain_avail = inv.get(CommodityKind::Grain).saturating_sub(4);
                let take_g = inv.take_up_to(CommodityKind::Grain, rem.min(grain_avail));
                inv_food = take_b + take_g;
                if inv_food > 0 {
                    inv.consumed_total = inv.consumed_total.saturating_add(inv_food as u64);
                    world.global_conservation.sunk_consumed = world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(inv_food as u64);
                }
            }
        }
        let food_drawn = wp_food + inv_food;
        let initial_rations = (55 + (food_drawn * 5).min(35)).min(95) as u16;
        let has_pacifist_sect =
            region_has_sect_tenet(world, home_rid, SectTenet::PacifistLevy, 30);
        if has_pacifist_sect {
            for est in world.graph.estates.values_mut() {
                if est.region_id == home_rid {
                    est.unrest = (est.unrest + 0.08).min(1.0);
                }
            }
        }
        let initial_morale = if has_pacifist_sect { 66u8 } else { 78u8 };
        let strength_score = compute_levy_strength(
            world,
            &chosen_ids,
            gear_tier,
            initial_rations,
            initial_morale,
        );
        let count = chosen_ids.len();

        let levy = CitizenLevy {
            id: levy_id,
            name: levy_name.clone(),
            actor_id,
            home_region_id: home_rid,
            target_region_id: target_rid,
            x: start_tile.0 as f32,
            y: start_tile.1 as f32,
            route_tiles,
            route_idx: 0,
            member_person_ids: chosen_ids,
            former_workplaces,
            gear_tier,
            gear_label: gear_tier.label().to_string(),
            gear_units_crafted,
            supply_rations: initial_rations,
            morale: initial_morale,
            strength_score,
            status: LevyStatus::Mustering,
            chokepoint_tile: None,
            created_tick: tick,
        };
        world.levies.push(levy);
        let levy_idx = world.levies.len() - 1;
        let _train = self.spawn_supply_train_for_levy(world, levy_idx, tick);

        if let Some(ideo) = world.region_ideologies.get_mut(&home_rid) {
            ideo.war_weariness = ideo.war_weariness.saturating_add(6).min(100);
        }

        Some((levy_id, levy_name, count))
    }

    fn maybe_escalate_border_militias(
        &mut self,
        world: &mut WorldState,
        bus: &mut EventBus,
        tick: u64,
    ) {
        if world.border_disputes.is_empty() {
            return;
        }

        let mut disputes: Vec<BorderDispute> = world.border_disputes.clone();
        disputes.sort_by_key(|d| d.id);

        let mut busy_ids: BTreeSet<u32> = BTreeSet::new();
        for lv in &world.levies {
            if lv.status != LevyStatus::Demobilized {
                for &pid in &lv.member_person_ids {
                    busy_ids.insert(pid);
                }
            }
        }
        for cv in &world.pioneer_convoys {
            if !cv.intercepted {
                for &pid in &cv.settler_person_ids {
                    busy_ids.insert(pid);
                }
            }
        }

        for bd in disputes {
            if tick.saturating_sub(bd.opened_tick) < 96 {
                continue;
            }
            let pair_key = canonical_actor_pair_key(bd.actor_a, bd.actor_b);
            let on_cooldown = self
                .last_organic_clash_tick
                .get(&pair_key)
                .map(|&last| tick.saturating_sub(last) < 144)
                .unwrap_or(false);
            if on_cooldown {
                continue;
            }

            let active_levies_total = world
                .levies
                .iter()
                .filter(|l| l.status != LevyStatus::Demobilized)
                .count();
            if active_levies_total >= 10 {
                break;
            }

            let active_a = world
                .levies
                .iter()
                .filter(|l| l.actor_id == bd.actor_a && l.status != LevyStatus::Demobilized)
                .count();
            let active_b = world
                .levies
                .iter()
                .filter(|l| l.actor_id == bd.actor_b && l.status != LevyStatus::Demobilized)
                .count();

            let cand_a = if active_a < 2 {
                find_qualifying_militia_region(
                    world,
                    bd.actor_a,
                    bd.x,
                    bd.y,
                    72,
                    55,
                    14,
                    &busy_ids,
                )
            } else {
                None
            };
            let cand_b = if active_b < 2 {
                find_qualifying_militia_region(
                    world,
                    bd.actor_b,
                    bd.x,
                    bd.y,
                    72,
                    55,
                    14,
                    &busy_ids,
                )
            } else {
                None
            };

            let (primary_actor, rival_actor, primary_rid, primary_tension, primary_avail) =
                match (cand_a, cand_b) {
                    (Some((ra, ta, aa)), Some((rb, tb, ab))) => {
                        if tb > ta {
                            (bd.actor_b, bd.actor_a, rb, tb, ab)
                        } else {
                            (bd.actor_a, bd.actor_b, ra, ta, aa)
                        }
                    }
                    (Some((ra, ta, aa)), None) => (bd.actor_a, bd.actor_b, ra, ta, aa),
                    (None, Some((rb, tb, ab))) => (bd.actor_b, bd.actor_a, rb, tb, ab),
                    (None, None) => continue,
                };

            let primary_count = if primary_tension >= 90 && primary_avail >= 22 {
                6
            } else if primary_tension >= 80 && primary_avail >= 18 {
                5
            } else {
                4
            };
            let primary_target_rid = closest_owned_region_to(world, rival_actor, bd.x, bd.y)
                .map(|(rid, _)| rid)
                .unwrap_or(primary_rid);

            let Some((p_levy_id, p_levy_name, p_members)) = self.muster_border_militia(
                world,
                tick,
                primary_actor,
                primary_rid,
                primary_target_rid,
                (bd.x, bd.y),
                primary_count,
                "Frontier Militia",
                &mut busy_ids,
            ) else {
                continue;
            };

            let mut counter_info: Option<(u32, String, usize)> = None;
            let active_after_primary = world
                .levies
                .iter()
                .filter(|l| l.status != LevyStatus::Demobilized)
                .count();
            let rival_active_levies = world
                .levies
                .iter()
                .filter(|l| l.actor_id == rival_actor && l.status != LevyStatus::Demobilized)
                .count();

            if active_after_primary < 10 && rival_active_levies < 2 {
                if let Some((rival_rid, rival_tension, rival_avail)) =
                    find_qualifying_militia_region(
                        world,
                        rival_actor,
                        bd.x,
                        bd.y,
                        60,
                        60,
                        14,
                        &busy_ids,
                    )
                {
                    let rival_count = if rival_tension >= 85 && rival_avail >= 22 {
                        6
                    } else if rival_tension >= 72 && rival_avail >= 18 {
                        5
                    } else {
                        4
                    };
                    counter_info = self.muster_border_militia(
                        world,
                        tick,
                        rival_actor,
                        rival_rid,
                        primary_rid,
                        (bd.x, bd.y),
                        rival_count,
                        "Border Watch Militia",
                        &mut busy_ids,
                    );
                }
            }

            self.last_organic_clash_tick.insert(pair_key, tick);

            let p_actor_name = world
                .graph
                .actors
                .get(&primary_actor)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| primary_actor.to_string());
            let r_actor_name = world
                .graph
                .actors
                .get(&rival_actor)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| rival_actor.to_string());

            let (counter_levy_id, summary) = if let Some((c_id, c_name, c_members)) = &counter_info
            {
                (
                    Some(*c_id),
                    format!(
                        "Festering border dispute #{} at ({},{}) sparked organic muster: {p_actor_name} rallied {p_levy_name} ({p_members} citizens) while {r_actor_name} answered with {c_name} ({c_members} citizens)",
                        bd.id, bd.x, bd.y
                    ),
                )
            } else {
                (
                    None,
                    format!(
                        "Festering border dispute #{} at ({},{}) sparked organic muster: {p_actor_name} rallied {p_levy_name} ({p_members} citizens) to march on the contested border with {r_actor_name}",
                        bd.id, bd.x, bd.y
                    ),
                )
            };

            bus.emit(
                tick,
                "conflict_v2",
                EventKind::CitizenMilestone,
                primary_rid,
                vec![primary_actor, rival_actor],
                serde_json::json!({
                    "kind": "border_militia_mustered",
                    "dispute_id": bd.id,
                    "primary_levy_id": p_levy_id,
                    "primary_levy_name": p_levy_name,
                    "counter_levy_id": counter_levy_id,
                    "primary_actor": primary_actor,
                    "rival_actor": rival_actor,
                    "x": bd.x,
                    "y": bd.y,
                    "summary": summary,
                }),
                ChronicleTier::Historic,
            );
        }
    }
}

impl SimModule for ConflictV2Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "conflict_v2".to_string(),
            slot: Some("conflict_v2".to_string()),
            phase: TickPhase::SocietyAndPolitics,
            depends_on: vec!["workplaces_v2".into(), "tech_v2".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "ideology.tension".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "score".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "levies.active".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "levies".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "raise_levy".into(),
                    summary: "Conscript real workers from a region's workplaces into a geared citizen levy with a supply train (region, count?, target?)".into(),
                },
                OrderVerbSpec {
                    verb: "march_levy".into(),
                    summary: "Retarget an active citizen levy along contiguous terrain toward a destination region (levy_id, target)".into(),
                },
                OrderVerbSpec {
                    verb: "demobilize".into(),
                    summary: "Stand down an active citizen levy and return surviving citizens to their former workplaces (levy_id)".into(),
                },
                OrderVerbSpec {
                    verb: "dispatch_supply".into(),
                    summary: "Dispatch a fresh physical supply train from home food stores to replenish an active levy (levy_id)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;

        // 0. Economic & Civic Pain from active BorderDisputes (every 24 ticks, before tension update)
        if tick > 0 && tick % 24 == 0 && !ctx.world.border_disputes.is_empty() {
            apply_border_dispute_pain(ctx.world, ctx.bus, tick);
        }

        // 1. Downstream Ideological Drift (initial seed on tick 1, then every 24 ticks)
        if tick == 1 || (tick > 0 && tick % 24 == 0) {
            update_ideologies(ctx.world, tick);
        }

        // 1a. Record severe upstream rival river grievances in the chronicle (every 96 ticks)
        if tick > 0 && tick % 96 == 0 && !ctx.world.region_river_metrics.is_empty() {
            let mut severe_grievances: Vec<(RegionId, ActorId, ActorId, String, f64, f64)> =
                Vec::new();
            for (&down_rid, down_rm) in &ctx.world.region_river_metrics {
                if down_rm.effluent < 0.45 && down_rm.water_flow >= 0.60 {
                    continue;
                }
                let Some(down_owner) = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&down_rid)
                    .copied()
                    .flatten()
                else {
                    continue;
                };
                if let Some(up_owner) = ctx
                    .world
                    .region_river_metrics
                    .iter()
                    .filter(|&(&up_rid, up_rm)| {
                        up_rid != down_rid
                            && up_rm.river_id == down_rm.river_id
                            && up_rm.river_pos_pct < down_rm.river_pos_pct
                    })
                    .filter_map(|(&up_rid, _)| {
                        ctx.world
                            .graph
                            .region_controller
                            .get(&up_rid)
                            .copied()
                            .flatten()
                            .filter(|&uo| uo != down_owner)
                    })
                    .next()
                {
                    severe_grievances.push((
                        down_rid,
                        down_owner,
                        up_owner,
                        down_rm.river_name.clone(),
                        down_rm.effluent,
                        down_rm.water_flow,
                    ));
                }
            }
            for (down_rid, down_owner, up_owner, river_name, effluent, water_flow) in
                severe_grievances
            {
                let down_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&down_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| down_rid.to_string());
                let up_actor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&up_owner)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| up_owner.to_string());
                let summary = format!(
                    "Water-rights crisis along {river_name}: upstream {up_actor_name} left {down_name} with {:.0}% flow and {:.0}% effluent",
                    water_flow * 100.0,
                    effluent * 100.0
                );
                ctx.bus.emit(
                    tick,
                    "conflict_v2",
                    EventKind::CitizenMilestone,
                    down_rid,
                    vec![down_owner, up_owner],
                    serde_json::json!({
                        "kind": "water_rights_grievance",
                        "region_id": down_rid,
                        "downstream_actor": down_owner,
                        "upstream_actor": up_owner,
                        "river_name": river_name,
                        "effluent": effluent,
                        "water_flow": water_flow,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
            }
        }

        // 1b. Organic Frontier Militia Escalation when border disputes fester (every 48 ticks)
        if tick > 0 && tick % 48 == 0 && !ctx.world.border_disputes.is_empty() {
            self.maybe_escalate_border_militias(ctx.world, ctx.bus, tick);
        }

        ctx.world.active_sieges.clear();
        if ctx.world.levies.is_empty() && ctx.world.supply_trains.is_empty() {
            self.settlement_siege_ticks.clear();
            return;
        }

        let max_x = ctx.world.worldmap.width.saturating_sub(1).max(1) as f32;
        let max_y = ctx.world.worldmap.height.saturating_sub(1).max(1) as f32;

        // 2. Enforce conscription integrity (prevent WorkplacesV2 24-tick wage allocator from
        //    pulling active deployed soldiers back into workplaces mid-campaign)
        let mut active_conscripts: BTreeSet<u32> = BTreeSet::new();
        for lv in &ctx.world.levies {
            if lv.status != LevyStatus::Demobilized {
                for &pid in &lv.member_person_ids {
                    active_conscripts.insert(pid);
                }
            }
        }
        if !active_conscripts.is_empty() {
            for p in &mut ctx.world.people {
                if active_conscripts.contains(&p.id) && p.workplace_id.is_some() {
                    if let Some(wid) = p.workplace_id.take() {
                        if let Some(wp) = ctx.world.workplaces.iter_mut().find(|w| w.id == wid) {
                            wp.worker_ids.retain(|&id| id != p.id);
                        }
                    }
                }
            }
        }

        // 3. Advance active CitizenLevies, drain rations, move members in formation
        let levy_count = ctx.world.levies.len();
        for li in 0..levy_count {
            if ctx.world.levies[li].status == LevyStatus::Demobilized {
                continue;
            }

            // Prune dead citizens
            let alive_members: Vec<u32> = ctx.world.levies[li]
                .member_person_ids
                .iter()
                .copied()
                .filter(|&pid| {
                    ctx.world
                        .people
                        .iter()
                        .any(|p| p.id == pid && p.alive)
                })
                .collect();
            ctx.world.levies[li].member_person_ids = alive_members;

            if ctx.world.levies[li].member_person_ids.is_empty() {
                ctx.world.levies[li].status = LevyStatus::Demobilized;
                ctx.world.levies[li].strength_score = 0;
                continue;
            }

            // Transition Mustering -> Marching, Engaged -> HoldingChokepoint/Marching
            match ctx.world.levies[li].status {
                LevyStatus::Mustering => {
                    ctx.world.levies[li].status = LevyStatus::Marching;
                }
                LevyStatus::Engaged => {
                    let at_end = ctx.world.levies[li].route_idx + 1
                        >= ctx.world.levies[li].route_tiles.len();
                    ctx.world.levies[li].status = if at_end {
                        LevyStatus::HoldingChokepoint
                    } else {
                        LevyStatus::Marching
                    };
                }
                _ => {}
            }

            // Drain 2 rations every 4 ticks
            if tick > 0 && tick % 4 == 0 {
                let lv = &mut ctx.world.levies[li];
                lv.supply_rations = lv.supply_rations.saturating_sub(2);
                if lv.supply_rations == 0 {
                    lv.morale = lv.morale.saturating_sub(3).max(20);
                } else if lv.supply_rations >= 40 {
                    lv.morale = lv.morale.saturating_add(1).min(95);
                }
            }

            // Compute movement steps (1-2 tiles/tick depending on gear, supply & mountain slope)
            let base_steps: usize = {
                let lv = &ctx.world.levies[li];
                if lv.supply_rations < 20 {
                    if tick % 2 == 0 { 1 } else { 0 }
                } else {
                    match lv.gear_tier {
                        GearTier::MotorizedEngine => 2,
                        GearTier::PoweredKit => {
                            if tick % 2 == 0 { 2 } else { 1 }
                        }
                        GearTier::IronPikes | GearTier::Improvised => 1,
                    }
                }
            };
            let ascent_climb: u8 = if ctx.world.worldmap.is_initialized()
                && !ctx.world.levies[li].route_tiles.is_empty()
            {
                let lv = &ctx.world.levies[li];
                let last_idx = lv.route_tiles.len().saturating_sub(1);
                let cur_idx = lv.route_idx.min(last_idx);
                let peek_idx = match lv.status {
                    LevyStatus::Returning => cur_idx.saturating_sub(1),
                    LevyStatus::Marching => (cur_idx + 1).min(last_idx),
                    _ => cur_idx,
                };
                if peek_idx != cur_idx {
                    let mw = ctx.world.worldmap.width.saturating_sub(1);
                    let mh = ctx.world.worldmap.height.saturating_sub(1);
                    let (cx, cy) = lv.route_tiles[cur_idx];
                    let (nx, ny) = lv.route_tiles[peek_idx];
                    let cur_elev = ctx.world.worldmap.get_elevation(cx.min(mw), cy.min(mh));
                    let next_elev = ctx.world.worldmap.get_elevation(nx.min(mw), ny.min(mh));
                    next_elev.saturating_sub(cur_elev)
                } else {
                    0
                }
            } else {
                0
            };
            let steps: usize = if ascent_climb >= 24 {
                if base_steps > 1 {
                    (base_steps - 1).max(1)
                } else if base_steps == 1 && tick % 2 == 0 {
                    0
                } else {
                    base_steps
                }
            } else if ascent_climb >= 14 && base_steps > 1 {
                (base_steps - 1).max(1)
            } else {
                base_steps
            };

            let mut auto_demobilize = false;
            {
                let lv = &mut ctx.world.levies[li];
                if !lv.route_tiles.is_empty() {
                    match lv.status {
                        LevyStatus::Returning => {
                            let step_back = if ascent_climb >= 24 && steps == 0 {
                                0
                            } else {
                                steps.max(1)
                            };
                            lv.route_idx = lv.route_idx.saturating_sub(step_back);
                            let (tx, ty) = lv.route_tiles[lv.route_idx];
                            lv.x = quantize_coord(tx as f32, max_x);
                            lv.y = quantize_coord(ty as f32, max_y);
                            if lv.route_idx == 0 {
                                auto_demobilize = true;
                            }
                        }
                        LevyStatus::Marching => {
                            if steps > 0 {
                                let last_idx = lv.route_tiles.len().saturating_sub(1);
                                let cp_idx = lv
                                    .chokepoint_tile
                                    .and_then(|cp| lv.route_tiles.iter().position(|&t| t == cp));
                                let next_idx = (lv.route_idx + steps).min(last_idx);
                                if let Some(ci) = cp_idx {
                                    if lv.route_idx < ci && next_idx >= ci {
                                        lv.route_idx = ci;
                                        lv.status = LevyStatus::HoldingChokepoint;
                                    } else {
                                        lv.route_idx = next_idx;
                                        if lv.route_idx >= last_idx {
                                            lv.status = LevyStatus::HoldingChokepoint;
                                        }
                                    }
                                } else {
                                    lv.route_idx = next_idx;
                                    if lv.route_idx >= last_idx {
                                        lv.status = LevyStatus::HoldingChokepoint;
                                    }
                                }
                                let (tx, ty) = lv.route_tiles[lv.route_idx];
                                lv.x = quantize_coord(tx as f32, max_x);
                                lv.y = quantize_coord(ty as f32, max_y);
                            }
                        }
                        LevyStatus::HoldingChokepoint
                        | LevyStatus::Mustering
                        | LevyStatus::Engaged
                        | LevyStatus::Demobilized => {}
                    }
                }
            }

            if auto_demobilize {
                demobilize_levy(ctx.world, ctx.bus, tick, li);
                continue;
            }

            // Move living members in formation around (levy.x, levy.y)
            let (lx, ly, status, lname, members, gear_tier, rations, morale) = {
                let lv = &ctx.world.levies[li];
                (
                    lv.x,
                    lv.y,
                    lv.status,
                    lv.name.clone(),
                    lv.member_person_ids.clone(),
                    lv.gear_tier,
                    lv.supply_rations,
                    lv.morale,
                )
            };
            let act_label = match status {
                LevyStatus::HoldingChokepoint => format!("Holding chokepoint with {lname}"),
                LevyStatus::Returning => format!("Returning home with {lname}"),
                LevyStatus::Engaged => format!("Engaged in battle with {lname}"),
                _ => format!("Marching in {lname}"),
            };
            for (k, pid) in members.iter().enumerate() {
                if let Some(p) = ctx.world.people.iter_mut().find(|p| p.id == *pid && p.alive) {
                    let (ox, oy) = FORMATION_OFFSETS[k % FORMATION_OFFSETS.len()];
                    p.world_x = quantize_coord(lx + ox, max_x);
                    p.world_y = quantize_coord(ly + oy, max_y);
                    p.activity_label = act_label.clone();
                }
            }

            let strength = compute_levy_strength(ctx.world, &members, gear_tier, rations, morale);
            ctx.world.levies[li].strength_score = strength;
        }

        // 3b. Contested Wilderness Seam Seizure: active CitizenLevy within 6.0 tiles seizes rival-claimed seam
        if ctx.world.worldmap.is_initialized() && !ctx.world.worldmap.seams.is_empty() {
            let active_levies: Vec<(u32, ActorId, f32, f32, String)> = ctx
                .world
                .levies
                .iter()
                .filter(|lv| {
                    lv.status != LevyStatus::Demobilized && !lv.member_person_ids.is_empty()
                })
                .map(|lv| (lv.id, lv.actor_id, lv.x, lv.y, lv.name.clone()))
                .collect();

            if !active_levies.is_empty() {
                let mut seizures: Vec<(usize, u32, ActorId, ActorId, String)> = Vec::new();
                for (sidx, seam) in ctx.world.worldmap.seams.iter().enumerate() {
                    if seam.richness_total == 0 {
                        continue;
                    }
                    let Some(rival) = seam.claimed_by_actor else {
                        continue;
                    };
                    for (lid, l_actor, lx, ly, lname) in &active_levies {
                        if is_organic_border_militia(lname) {
                            continue;
                        }
                        if *l_actor != rival
                            && dist_sq(*lx, *ly, seam.x as f32, seam.y as f32) <= 6.0 * 6.0
                        {
                            seizures.push((sidx, *lid, *l_actor, rival, lname.clone()));
                            break;
                        }
                    }
                }

                for (sidx, lid, new_actor, prev_actor, lname) in seizures {
                    let (sx, sy, seam_id, seam_name, seam_kind) = {
                        let sm = &ctx.world.worldmap.seams[sidx];
                        (sm.x, sm.y, sm.id, sm.name.clone(), sm.kind_name())
                    };
                    let owned_regions = ctx.world.graph.actor_regions(new_actor);
                    let nearest_rid = owned_regions.iter().copied().min_by_key(|&rid| {
                        let (ax, ay) = settlement_coords(ctx.world, rid);
                        let dx = ax as i32 - sx as i32;
                        let dy = ay as i32 - sy as i32;
                        (dx * dx + dy * dy, rid)
                    });
                    ctx.world.worldmap.seams[sidx].claimed_by_actor = Some(new_actor);
                    ctx.world.worldmap.seams[sidx].claimed_region = nearest_rid;
                    ctx.world.worldmap.set_owner_actor(sx, sy, new_actor.0 as u16);
                    if let Some(nrid) = nearest_rid {
                        ctx.world
                            .worldmap
                            .set_controller_region(sx, sy, nrid.0 as u16);
                    }
                    let primary_ent = nearest_rid.unwrap_or(new_actor);
                    let summary = format!(
                        "{lname} seized seam #{seam_id} {seam_name} ({seam_kind}) at ({sx},{sy}) from {prev_actor}"
                    );
                    ctx.bus.emit(
                        tick,
                        "conflict_v2",
                        EventKind::CitizenMilestone,
                        primary_ent,
                        vec![new_actor, prev_actor],
                        serde_json::json!({
                            "kind": "seam_seized",
                            "seam_id": seam_id,
                            "seam_name": seam_name,
                            "seam_kind": seam_kind,
                            "levy_id": lid,
                            "levy_name": lname,
                            "new_actor": new_actor,
                            "prev_actor": prev_actor,
                            "region_id": nearest_rid,
                            "x": sx,
                            "y": sy,
                            "summary": summary,
                        }),
                        ChronicleTier::Notable,
                    );
                }
            }
        }

        // 3c. Contested LandClaim Seizure: active CitizenLevy within 8.0 tiles seizes rival LandClaim
        if !ctx.world.land_claims.is_empty() {
            let active_levies: Vec<(u32, ActorId, f32, f32, String)> = ctx
                .world
                .levies
                .iter()
                .filter(|lv| {
                    lv.status != LevyStatus::Demobilized && !lv.member_person_ids.is_empty()
                })
                .map(|lv| (lv.id, lv.actor_id, lv.x, lv.y, lv.name.clone()))
                .collect();

            if !active_levies.is_empty() {
                let mut claim_seizures: Vec<(usize, u32, ActorId, ActorId, String)> = Vec::new();
                for (cidx, claim) in ctx.world.land_claims.iter().enumerate() {
                    let is_capital_charter = claim.claimed_tick == 0
                        && ctx.world.worldmap.settlements.iter().any(|s| {
                            s.controller_actor == Some(claim.actor_id) && {
                                let dx = s.x as i32 - claim.x as i32;
                                let dy = s.y as i32 - claim.y as i32;
                                dx * dx + dy * dy <= 10 * 10
                            }
                        });
                    if is_capital_charter {
                        continue;
                    }
                    let has_defender = ctx.world.levies.iter().any(|dl| {
                        dl.actor_id == claim.actor_id
                            && !matches!(dl.status, LevyStatus::Demobilized | LevyStatus::Returning)
                            && !dl.member_person_ids.is_empty()
                            && dist_sq(dl.x, dl.y, claim.x as f32, claim.y as f32) <= 22.0 * 22.0
                    });
                    if has_defender {
                        continue;
                    }
                    for (lid, l_actor, lx, ly, lname) in &active_levies {
                        if is_organic_border_militia(lname) {
                            continue;
                        }
                        if *l_actor != claim.actor_id
                            && dist_sq(*lx, *ly, claim.x as f32, claim.y as f32) <= 8.0 * 8.0
                        {
                            claim_seizures.push((
                                cidx,
                                *lid,
                                *l_actor,
                                claim.actor_id,
                                lname.clone(),
                            ));
                            break;
                        }
                    }
                }

                let mut any_seized = false;
                for (cidx, lid, new_actor, prev_actor, lname) in claim_seizures {
                    any_seized = true;
                    let (cx, cy, radius_i32, claim_id, claim_name) = {
                        let cl = &mut ctx.world.land_claims[cidx];
                        cl.actor_id = new_actor;
                        cl.is_contested = false;
                        cl.contested_by = None;
                        (cl.x, cl.y, cl.radius as i32, cl.id, cl.name.clone())
                    };

                    if ctx.world.worldmap.is_initialized() {
                        let map_w = ctx.world.worldmap.width as i32;
                        let map_h = ctx.world.worldmap.height as i32;
                        let r2 = radius_i32 * radius_i32;
                        let new_u16 = new_actor.0 as u16;
                        let prev_u16 = prev_actor.0 as u16;
                        for dy in -radius_i32..=radius_i32 {
                            let ty = cy as i32 + dy;
                            if ty < 0 || ty >= map_h {
                                continue;
                            }
                            for dx in -radius_i32..=radius_i32 {
                                if dx * dx + dy * dy > r2 {
                                    continue;
                                }
                                let tx = cx as i32 + dx;
                                if tx < 0 || tx >= map_w {
                                    continue;
                                }
                                let ux = tx as u16;
                                let uy = ty as u16;
                                if ctx.world.worldmap.get_biome(ux, uy) == BIOME_RIVER_WATER {
                                    continue;
                                }
                                if ctx.world.worldmap.get_structure(ux, uy) == STRUCT_SETTLEMENT_HALL
                                {
                                    continue;
                                }
                                let cur_owner = ctx.world.worldmap.get_owner_actor(ux, uy);
                                if cur_owner == 0 || cur_owner == prev_u16 {
                                    ctx.world.worldmap.set_owner_actor(ux, uy, new_u16);
                                }
                            }
                        }
                    }

                    let primary_ent = ctx
                        .world
                        .graph
                        .actor_capital_region(new_actor)
                        .or_else(|| ctx.world.graph.actor_regions(new_actor).into_iter().next())
                        .unwrap_or(new_actor);
                    let summary = format!(
                        "{lname} seized land claim #{claim_id} ({claim_name}) at ({cx},{cy}) from {prev_actor}"
                    );
                    ctx.bus.emit(
                        tick,
                        "conflict_v2",
                        EventKind::CitizenMilestone,
                        primary_ent,
                        vec![new_actor, prev_actor],
                        serde_json::json!({
                            "kind": "claim_seized",
                            "claim_id": claim_id,
                            "claim_name": claim_name,
                            "levy_id": lid,
                            "levy_name": lname,
                            "new_actor": new_actor,
                            "prev_actor": prev_actor,
                            "x": cx,
                            "y": cy,
                            "summary": summary,
                        }),
                        ChronicleTier::Notable,
                    );
                }

                if any_seized {
                    crate::worldmap_v2::refresh_border_disputes(ctx.world, ctx.bus, tick);
                }
            }
        }

        // 4. Advance physical SupplyTrains, check enemy interception (<= 4.5 tiles), deliver & reload
        let train_count = ctx.world.supply_trains.len();
        for ti in 0..train_count {
            if ctx.world.supply_trains[ti].intercepted {
                continue;
            }

            let levy_id = ctx.world.supply_trains[ti].levy_id;
            let train_actor = ctx.world.supply_trains[ti].actor_id;
            let origin_rid = ctx.world.supply_trains[ti].origin_region_id;
            let mode = ctx.world.supply_trains[ti].mode;
            let home_pos = settlement_coords(ctx.world, origin_rid);

            let target_levy_idx = ctx
                .world
                .levies
                .iter()
                .position(|l| l.id == levy_id && l.status != LevyStatus::Demobilized);

            if target_levy_idx.is_none() {
                ctx.world.supply_trains[ti].returning = true;
            } else if !ctx.world.supply_trains[ti].returning {
                // Keep route endpoint aligned with moving levy
                let li = target_levy_idx.unwrap();
                let lx = ctx.world.levies[li].x;
                let ly = ctx.world.levies[li].y;
                let needs_repath = ctx.world.supply_trains[ti]
                    .route_tiles
                    .last()
                    .map(|&(ex, ey)| dist_sq(ex as f32, ey as f32, lx, ly) > 9.0)
                    .unwrap_or(true);
                if needs_repath {
                    let cur_tile = (
                        ctx.world.supply_trains[ti].x.round().max(0.0) as u16,
                        ctx.world.supply_trains[ti].y.round().max(0.0) as u16,
                    );
                    let dest_tile = (lx.round().max(0.0) as u16, ly.round().max(0.0) as u16);
                    let mut seg = bresenham_line(home_pos, cur_tile);
                    let cur_idx = seg.len().saturating_sub(1);
                    append_segment(&mut seg, cur_tile, dest_tile);
                    ctx.world.supply_trains[ti].route_tiles = seg;
                    ctx.world.supply_trains[ti].route_idx = cur_idx;
                }
            }

            // Snapshot active enemy levies for interception checks
            let enemy_levies: Vec<(u32, ActorId, f32, f32, String)> = ctx
                .world
                .levies
                .iter()
                .filter(|l| l.status != LevyStatus::Demobilized && l.actor_id != train_actor)
                .map(|l| (l.id, l.actor_id, l.x, l.y, l.name.clone()))
                .collect();

            let steps = mode.tiles_per_tick().max(1);
            for _ in 0..steps {
                if ctx.world.supply_trains[ti].intercepted {
                    break;
                }

                // Advance one tile along route_tiles
                {
                    let tr = &mut ctx.world.supply_trains[ti];
                    if !tr.route_tiles.is_empty() {
                        if tr.returning {
                            tr.route_idx = tr.route_idx.saturating_sub(1);
                        } else if tr.route_idx + 1 < tr.route_tiles.len() {
                            tr.route_idx += 1;
                        }
                        let (tx, ty) = tr.route_tiles[tr.route_idx];
                        tr.x = quantize_coord(tx as f32, max_x);
                        tr.y = quantize_coord(ty as f32, max_y);
                    }
                }

                let tx = ctx.world.supply_trains[ti].x;
                let ty = ctx.world.supply_trains[ti].y;
                let away_from_home = dist_sq(tx, ty, home_pos.0 as f32, home_pos.1 as f32) > 4.0;

                // Enemy interception check within 4.5 tiles while away from home
                if away_from_home {
                    if let Some((raider_id, raider_actor, _, _, raider_name)) = enemy_levies
                        .iter()
                        .find(|&&(_, _, ex, ey, _)| dist_sq(tx, ty, ex, ey) <= 4.5 * 4.5)
                        .cloned()
                    {
                        let lost_rations = ctx.world.supply_trains[ti].cargo_rations;
                        let train_id = ctx.world.supply_trains[ti].id;
                        ctx.world.supply_trains[ti].intercepted = true;
                        ctx.world.supply_trains[ti].cargo_rations = 0;

                        let summary = format!(
                            "{raider_name} intercepted {} #{train_id} near ({:.0},{:.0}), destroying {lost_rations} rations",
                            mode.label(),
                            tx,
                            ty
                        );
                        ctx.bus.emit(
                            tick,
                            "conflict_v2",
                            EventKind::CitizenMilestone,
                            origin_rid,
                            vec![raider_actor, train_actor],
                            serde_json::json!({
                                "kind": "supply_intercepted",
                                "train_id": train_id,
                                "levy_id": levy_id,
                                "raider_levy_id": raider_id,
                                "lost_rations": lost_rations,
                                "x": tx.round() as u16,
                                "y": ty.round() as u16,
                                "summary": summary,
                            }),
                            ChronicleTier::Notable,
                        );
                        break;
                    }
                }

                // Delivery to own active levy
                if !ctx.world.supply_trains[ti].returning {
                    if let Some(li) = target_levy_idx {
                        let lx = ctx.world.levies[li].x;
                        let ly = ctx.world.levies[li].y;
                        let at_route_end = ctx.world.supply_trains[ti].route_idx + 1
                            >= ctx.world.supply_trains[ti].route_tiles.len();
                        let d2 = dist_sq(tx, ty, lx, ly);
                        if d2 <= 2.5 * 2.5 || (at_route_end && d2 <= 4.5 * 4.5) {
                            let cargo = ctx.world.supply_trains[ti].cargo_rations;
                            if cargo > 0 {
                                let lv = &mut ctx.world.levies[li];
                                lv.supply_rations = lv.supply_rations.saturating_add(cargo).min(100);
                                let members = lv.member_person_ids.clone();
                                let gt = lv.gear_tier;
                                let sr = lv.supply_rations;
                                let mo = lv.morale;
                                ctx.world.levies[li].strength_score =
                                    compute_levy_strength(ctx.world, &members, gt, sr, mo);
                            }
                            ctx.world.supply_trains[ti].cargo_rations = 0;
                            ctx.world.supply_trains[ti].returning = true;
                            break;
                        }
                    }
                } else {
                    // Returned to home region: reload if levy is still deployed
                    let at_home = ctx.world.supply_trains[ti].route_idx == 0
                        || dist_sq(tx, ty, home_pos.0 as f32, home_pos.1 as f32) <= 2.0 * 2.0;
                    if at_home {
                        if let Some(li) = target_levy_idx {
                            if !matches!(
                                ctx.world.levies[li].status,
                                LevyStatus::Returning | LevyStatus::Demobilized
                            ) {
                                let new_mode =
                                    supply_mode_for_region(ctx.world, origin_rid, Some(train_actor));
                                let cap = new_mode.ration_capacity();
                                let food_need = ((cap as u32) / 4).max(4);
                                let _ = draw_local_rations(
                                    ctx.world,
                                    origin_rid,
                                    food_need,
                                    tick,
                                    &format!("reload supply train for levy #{levy_id}"),
                                );
                                let lx = ctx.world.levies[li].x;
                                let ly = ctx.world.levies[li].y;
                                let dest_tile =
                                    (lx.round().max(0.0) as u16, ly.round().max(0.0) as u16);
                                let tr = &mut ctx.world.supply_trains[ti];
                                tr.mode = new_mode;
                                tr.cargo_rations = cap;
                                tr.returning = false;
                                tr.route_tiles = bresenham_line(home_pos, dest_tile);
                                tr.route_idx = 0;
                                tr.x = home_pos.0 as f32;
                                tr.y = home_pos.1 as f32;
                            }
                        }
                        break;
                    }
                }
            }
        }

        // 5. Resolve Chokepoint Skirmishes between rival active levies within 5.5 tiles (8-tick pair cooldown)
        let mut skirmish_pairs: Vec<(usize, usize)> = Vec::new();
        for i in 0..ctx.world.levies.len() {
            if ctx.world.levies[i].status == LevyStatus::Demobilized
                || ctx.world.levies[i].member_person_ids.is_empty()
            {
                continue;
            }
            for j in (i + 1)..ctx.world.levies.len() {
                if ctx.world.levies[j].status == LevyStatus::Demobilized
                    || ctx.world.levies[j].member_person_ids.is_empty()
                {
                    continue;
                }
                if ctx.world.levies[i].actor_id == ctx.world.levies[j].actor_id {
                    continue;
                }
                let d2 = dist_sq(
                    ctx.world.levies[i].x,
                    ctx.world.levies[i].y,
                    ctx.world.levies[j].x,
                    ctx.world.levies[j].y,
                );
                if d2 <= 5.5 * 5.5 {
                    let ida = ctx.world.levies[i].id;
                    let idb = ctx.world.levies[j].id;
                    let key = (ida.min(idb), ida.max(idb));
                    let on_cooldown = self
                        .pair_skirmish_tick
                        .get(&key)
                        .map(|&last| tick.saturating_sub(last) < 8)
                        .unwrap_or(false);
                    if !on_cooldown {
                        skirmish_pairs.push((i, j));
                    }
                }
            }
        }

        for (i, j) in skirmish_pairs {
            if ctx.world.levies[i].status == LevyStatus::Demobilized
                || ctx.world.levies[j].status == LevyStatus::Demobilized
                || ctx.world.levies[i].member_person_ids.is_empty()
                || ctx.world.levies[j].member_person_ids.is_empty()
            {
                continue;
            }

            // Determine defender (HoldingChokepoint takes defender role; otherwise higher ground defends) vs attacker
            let (att_idx, def_idx) = if ctx.world.levies[i].status == LevyStatus::HoldingChokepoint
                && ctx.world.levies[j].status != LevyStatus::HoldingChokepoint
            {
                (j, i)
            } else if ctx.world.levies[j].status == LevyStatus::HoldingChokepoint
                && ctx.world.levies[i].status != LevyStatus::HoldingChokepoint
            {
                (i, j)
            } else if ctx.world.worldmap.is_initialized() {
                let mw = ctx.world.worldmap.width.saturating_sub(1);
                let mh = ctx.world.worldmap.height.saturating_sub(1);
                let ei = ctx.world.worldmap.get_elevation(
                    (ctx.world.levies[i].x.round().max(0.0) as u16).min(mw),
                    (ctx.world.levies[i].y.round().max(0.0) as u16).min(mh),
                );
                let ej = ctx.world.worldmap.get_elevation(
                    (ctx.world.levies[j].x.round().max(0.0) as u16).min(mw),
                    (ctx.world.levies[j].y.round().max(0.0) as u16).min(mh),
                );
                if ei >= ej.saturating_add(16) {
                    (j, i)
                } else {
                    (i, j)
                }
            } else {
                (i, j)
            };

            let mx = (((ctx.world.levies[att_idx].x + ctx.world.levies[def_idx].x) * 0.5)
                .round()
                .max(0.0) as u16)
                .min(ctx.world.worldmap.width.saturating_sub(1).max(1));
            let my = (((ctx.world.levies[att_idx].y + ctx.world.levies[def_idx].y) * 0.5)
                .round()
                .max(0.0) as u16)
                .min(ctx.world.worldmap.height.saturating_sub(1).max(1));

            let att_pos = (
                ctx.world.levies[att_idx].x.round().max(0.0) as u16,
                ctx.world.levies[att_idx].y.round().max(0.0) as u16,
            );
            let def_pos = (
                ctx.world.levies[def_idx].x.round().max(0.0) as u16,
                ctx.world.levies[def_idx].y.round().max(0.0) as u16,
            );
            let (terrain_note, is_chokepoint) = skirmish_terrain_info(
                &ctx.world.worldmap,
                mx,
                my,
                att_pos,
                def_pos,
                ctx.world.levies[att_idx].chokepoint_tile,
                ctx.world.levies[def_idx].chokepoint_tile,
            );

            let (att_elev, def_elev) = if ctx.world.worldmap.is_initialized() {
                let mw = ctx.world.worldmap.width.saturating_sub(1);
                let mh = ctx.world.worldmap.height.saturating_sub(1);
                (
                    ctx.world.worldmap.get_elevation(att_pos.0.min(mw), att_pos.1.min(mh)),
                    ctx.world.worldmap.get_elevation(def_pos.0.min(mw), def_pos.1.min(mh)),
                )
            } else {
                (0, 0)
            };
            let high_ground_bonus: f64 = if def_elev >= att_elev.saturating_add(16) {
                ((def_elev - att_elev) as f64 / 200.0).clamp(0.08, 0.22)
            } else {
                0.0
            };

            let att_power = compute_levy_strength(
                ctx.world,
                &ctx.world.levies[att_idx].member_person_ids,
                ctx.world.levies[att_idx].gear_tier,
                ctx.world.levies[att_idx].supply_rations,
                ctx.world.levies[att_idx].morale,
            );
            let def_base = compute_levy_strength(
                ctx.world,
                &ctx.world.levies[def_idx].member_person_ids,
                ctx.world.levies[def_idx].gear_tier,
                ctx.world.levies[def_idx].supply_rations,
                ctx.world.levies[def_idx].morale,
            );
            let chokepoint_power = if is_chokepoint {
                (def_base * 125) / 100
            } else {
                def_base
            };
            let def_power = if high_ground_bonus > 0.0 {
                ((chokepoint_power as f64) * (1.0 + high_ground_bonus)).round() as u32
            } else {
                chokepoint_power
            };

            let att_wins = att_power > def_power;
            let (win_idx, lose_idx, win_pow, lose_pow) = if att_wins {
                (att_idx, def_idx, att_power, def_power)
            } else {
                (def_idx, att_idx, def_power, att_power)
            };

            let lose_members_len = ctx.world.levies[lose_idx].member_person_ids.len();
            let win_members_len = ctx.world.levies[win_idx].member_person_ids.len();
            let win_gear = ctx.world.levies[win_idx].gear_tier;
            let lose_gear = ctx.world.levies[lose_idx].gear_tier;

            let lose_cas_target: usize = if lose_members_len == 0 {
                0
            } else {
                let ratio_pct = (win_pow.saturating_mul(100) / lose_pow.max(1)).clamp(100, 220);
                let gear_mult = gear_casualty_mult_pct(win_gear);
                let raw = ((lose_members_len as u32)
                    .saturating_mul(ratio_pct)
                    .saturating_mul(gear_mult))
                    / 60_000;
                let max_cap = if lose_members_len <= 1 {
                    1
                } else {
                    (lose_members_len / 2).max(1).min(lose_members_len - 1)
                };
                (raw as usize).max(1).min(max_cap)
            };
            let win_cas_target: usize = if win_members_len >= 3 && lose_pow * 100 >= win_pow * 55 {
                let ratio_pct = (lose_pow.saturating_mul(100) / win_pow.max(1)).clamp(55, 100);
                let gear_mult = gear_casualty_mult_pct(lose_gear);
                let raw = ((win_members_len as u32)
                    .saturating_mul(ratio_pct)
                    .saturating_mul(gear_mult))
                    / 90_000;
                (raw as usize).max(1).min((win_members_len / 3).max(1))
            } else {
                0
            };

            // Name notable participating citizens for the chronicle summary before applying casualties
            let att_champ = ctx.world.levies[att_idx]
                .member_person_ids
                .first()
                .and_then(|&pid| ctx.world.people.iter().find(|p| p.id == pid))
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Vanguard".to_string());
            let def_champ = ctx.world.levies[def_idx]
                .member_person_ids
                .first()
                .and_then(|&pid| ctx.world.people.iter().find(|p| p.id == pid))
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Defender".to_string());

            let lose_cas = apply_skirmish_casualties(
                ctx.world,
                tick,
                lose_idx,
                lose_cas_target,
                terrain_note,
                win_gear,
            );
            let win_cas = apply_skirmish_casualties(
                ctx.world,
                tick,
                win_idx,
                win_cas_target,
                terrain_note,
                lose_gear,
            );
            let (cas_att, cas_def) = if att_wins {
                (win_cas, lose_cas)
            } else {
                (lose_cas, win_cas)
            };

            let att_id = ctx.world.levies[att_idx].id;
            let def_id = ctx.world.levies[def_idx].id;
            let att_actor = ctx.world.levies[att_idx].actor_id;
            let def_actor = ctx.world.levies[def_idx].actor_id;
            let att_name = ctx.world.levies[att_idx].name.clone();
            let def_name = ctx.world.levies[def_idx].name.clone();
            let att_home = ctx.world.levies[att_idx].home_region_id;
            let def_home = ctx.world.levies[def_idx].home_region_id;
            let winner_actor = ctx.world.levies[win_idx].actor_id;
            let loser_actor = ctx.world.levies[lose_idx].actor_id;
            let winner_name = ctx.world.levies[win_idx].name.clone();
            let loser_name = ctx.world.levies[lose_idx].name.clone();

            // Update winner & push loser to Returning
            ctx.world.levies[win_idx].status = LevyStatus::HoldingChokepoint;
            ctx.world.levies[win_idx].morale =
                ctx.world.levies[win_idx].morale.saturating_add(6).min(98);
            {
                let members = ctx.world.levies[win_idx].member_person_ids.clone();
                let gt = ctx.world.levies[win_idx].gear_tier;
                let sr = ctx.world.levies[win_idx].supply_rations;
                let mo = ctx.world.levies[win_idx].morale;
                ctx.world.levies[win_idx].strength_score =
                    compute_levy_strength(ctx.world, &members, gt, sr, mo);
            }

            if ctx.world.levies[lose_idx].member_person_ids.is_empty() {
                ctx.world.levies[lose_idx].status = LevyStatus::Demobilized;
                ctx.world.levies[lose_idx].strength_score = 0;
            } else {
                let mut lv_clone = ctx.world.levies[lose_idx].clone();
                ensure_route_starts_at_home(ctx.world, &mut lv_clone);
                lv_clone.status = LevyStatus::Returning;
                lv_clone.morale = lv_clone.morale.saturating_sub(18).max(15);
                lv_clone.strength_score = compute_levy_strength(
                    ctx.world,
                    &lv_clone.member_person_ids,
                    lv_clone.gear_tier,
                    lv_clone.supply_rations,
                    lv_clone.morale,
                );
                ctx.world.levies[lose_idx] = lv_clone;
            }

            // Bump war weariness in both home regions
            for hrid in [att_home, def_home] {
                if let Some(ideo) = ctx.world.region_ideologies.get_mut(&hrid) {
                    ideo.war_weariness = ideo.war_weariness.saturating_add(6).min(100);
                }
            }

            let sk_id = self.alloc_skirmish_id(ctx.world);
            let high_ground_pct = (high_ground_bonus * 100.0).round() as u32;
            let bonus_note = match (is_chokepoint, high_ground_bonus > 0.0) {
                (true, true) => format!(
                    " (+25% chokepoint defense, +{high_ground_pct}% high-ground advantage)"
                ),
                (true, false) => " (+25% chokepoint defense)".to_string(),
                (false, true) => format!(" (+{high_ground_pct}% high-ground advantage)"),
                (false, false) => String::new(),
            };
            let summary = format!(
                "{winner_name} ({att_champ} vs {def_champ}) defeated {loser_name} at {terrain_note} ({mx},{my}){bonus_note}; casualties {cas_att}/{cas_def}"
            );

            ctx.world.skirmishes.push(ChokepointSkirmish {
                id: sk_id,
                tick,
                x: mx,
                y: my,
                terrain_note: terrain_note.to_string(),
                attacker_levy_id: att_id,
                attacker_actor_id: att_actor,
                defender_levy_id: def_id,
                defender_actor_id: def_actor,
                winner_actor_id: winner_actor,
                casualties_attacker: cas_att,
                casualties_defender: cas_def,
                summary: summary.clone(),
            });
            if ctx.world.skirmishes.len() > 40 {
                let excess = ctx.world.skirmishes.len() - 40;
                ctx.world.skirmishes.drain(0..excess);
            }

            let pair_key = (att_id.min(def_id), att_id.max(def_id));
            self.pair_skirmish_tick.insert(pair_key, tick);

            ctx.bus.emit(
                tick,
                "conflict_v2",
                EventKind::CitizenMilestone,
                winner_actor,
                vec![loser_actor, att_home, def_home],
                serde_json::json!({
                    "kind": "chokepoint_skirmish",
                    "skirmish_id": sk_id,
                    "x": mx,
                    "y": my,
                    "terrain_note": terrain_note,
                    "attacker_levy": att_name,
                    "defender_levy": def_name,
                    "winner_actor_id": winner_actor.0,
                    "casualties_attacker": cas_att,
                    "casualties_defender": cas_def,
                    "high_ground_advantage": high_ground_bonus > 0.0,
                    "high_ground_bonus_pct": high_ground_pct,
                    "attacker_elevation": att_elev,
                    "defender_elevation": def_elev,
                    "summary": summary,
                }),
                ChronicleTier::Historic,
            );
        }

        // 5b. Real Settlement Siege & City Capture:
        //     An active, non-militia CitizenLevy (>= 4 members, rations > 0) holding chokepoint
        //     within 10 tiles of its targeted hostile SettlementAnchor (or arrived at its destination
        //     within 10 tiles of it) with no defending levy within 18 tiles besieges and captures it.
        {
            let mut active_siege_levies: BTreeSet<u32> = BTreeSet::new();
            let mut any_city_captured = false;
            let levy_total = ctx.world.levies.len();

            for li in 0..levy_total {
                let (
                    levy_id,
                    attacker_id,
                    lx,
                    ly,
                    levy_name,
                    members_len,
                    rations,
                    status,
                    target_region_id,
                    at_route_end,
                    route_end_tile,
                ) = {
                    let lv = &ctx.world.levies[li];
                    let at_end = lv.route_tiles.is_empty()
                        || lv.route_idx + 1 >= lv.route_tiles.len();
                    (
                        lv.id,
                        lv.actor_id,
                        lv.x,
                        lv.y,
                        lv.name.clone(),
                        lv.member_person_ids.len(),
                        lv.supply_rations,
                        lv.status,
                        lv.target_region_id,
                        at_end,
                        lv.route_tiles.last().copied(),
                    )
                };
                if is_organic_border_militia(&levy_name)
                    || status != LevyStatus::HoldingChokepoint
                    || members_len < 4
                    || rations == 0
                {
                    continue;
                }

                // Find nearest targeted hostile SettlementAnchor within 10 tiles
                let target_anchor: Option<(RegionId, ActorId, u16, u16, u8, String)> = ctx
                    .world
                    .worldmap
                    .settlements
                    .iter()
                    .filter_map(|sa| {
                        let owner = ctx
                            .world
                            .graph
                            .region_controller
                            .get(&sa.region_id)
                            .copied()
                            .flatten()
                            .or(sa.controller_actor)?;
                        if owner == attacker_id {
                            return None;
                        }
                        let intended_target = sa.region_id == target_region_id
                            || (at_route_end
                                && route_end_tile
                                    .map(|(dx, dy)| {
                                        dist_sq(dx as f32, dy as f32, sa.x as f32, sa.y as f32)
                                            <= 10.0 * 10.0
                                    })
                                    .unwrap_or(false));
                        if !intended_target {
                            return None;
                        }
                        let d2 = dist_sq(lx, ly, sa.x as f32, sa.y as f32);
                        if d2 <= 10.0 * 10.0 {
                            Some((
                                (d2 * 16.0).round() as i64,
                                sa.region_id,
                                owner,
                                sa.x,
                                sa.y,
                                sa.radius,
                                sa.name.clone(),
                            ))
                        } else {
                            None
                        }
                    })
                    .min_by_key(|&(d2q, rid, ..)| (d2q, rid))
                    .map(|(_, rid, owner, ax, ay, radius, name)| {
                        (rid, owner, ax, ay, radius, name)
                    });

                let Some((rid, defender_id, anchor_x, anchor_y, anchor_radius, anchor_name)) =
                    target_anchor
                else {
                    continue;
                };

                // Check for any defending CitizenLevy of defender_id within 18 tiles
                let has_defender = ctx.world.levies.iter().any(|dl| {
                    dl.actor_id == defender_id
                        && !matches!(dl.status, LevyStatus::Demobilized | LevyStatus::Returning)
                        && !dl.member_person_ids.is_empty()
                        && dist_sq(dl.x, dl.y, anchor_x as f32, anchor_y as f32) <= 18.0 * 18.0
                });
                if has_defender {
                    continue;
                }

                // Advance siege counter & deduct 1 ration per siege tick
                let prev_ticks = self
                    .settlement_siege_ticks
                    .get(&levy_id)
                    .filter(|&&(prev_rid, _)| prev_rid == rid)
                    .map(|&(_, t)| t)
                    .unwrap_or(0);
                let new_ticks = prev_ticks.saturating_add(1);
                ctx.world.levies[li].supply_rations =
                    ctx.world.levies[li].supply_rations.saturating_sub(1);

                let is_capital = ctx.world.graph.actor_capital_region(defender_id) == Some(rid);
                let base_ticks: u16 = if is_capital { 10 } else { 6 };
                let elev_bonus: u16 = if ctx.world.worldmap.is_initialized() {
                    let mw = ctx.world.worldmap.width.saturating_sub(1);
                    let mh = ctx.world.worldmap.height.saturating_sub(1);
                    let elev = ctx
                        .world
                        .worldmap
                        .get_elevation(anchor_x.min(mw), anchor_y.min(mh));
                    if elev >= 170 {
                        3
                    } else if elev >= 135 {
                        2
                    } else if elev >= 105 {
                        1
                    } else {
                        0
                    }
                } else {
                    0
                };
                let required_ticks = base_ticks + elev_bonus;

                if new_ticks >= required_ticks {
                    // CONQUER THE CITY!
                    any_city_captured = true;
                    self.settlement_siege_ticks.remove(&levy_id);

                    ctx.world
                        .graph
                        .region_controller
                        .insert(rid, Some(attacker_id));
                    if let Some(reg) = ctx.world.graph.regions.get(&rid) {
                        let site_ids = reg.site_ids.clone();
                        for sid in site_ids {
                            ctx.world
                                .graph
                                .site_controller
                                .insert(sid, Some(attacker_id));
                        }
                    }
                    if let Some(sa) = ctx
                        .world
                        .worldmap
                        .settlements
                        .iter_mut()
                        .find(|s| s.region_id == rid)
                    {
                        sa.controller_actor = Some(attacker_id);
                    }

                    // Update tile ownership around the hall & across region tiles
                    if ctx.world.worldmap.is_initialized() {
                        let reg_u16 = rid.0 as u16;
                        let new_u16 = attacker_id.0 as u16;
                        let prev_u16 = defender_id.0 as u16;
                        for ch in &mut ctx.world.worldmap.chunks {
                            let mut touched = false;
                            for idx in 0..ch.controller_region.len().min(CHUNK_TILE_COUNT) {
                                if ch.controller_region[idx] == reg_u16
                                    && ch.owner_actor[idx] != new_u16
                                {
                                    ch.owner_actor[idx] = new_u16;
                                    touched = true;
                                }
                            }
                            if touched {
                                ch.dirty = true;
                            }
                        }
                        let map_w = ctx.world.worldmap.width as i32;
                        let map_h = ctx.world.worldmap.height as i32;
                        let rad = (anchor_radius as i32).max(12);
                        let r2 = rad * rad;
                        for dy in -rad..=rad {
                            let ty = anchor_y as i32 + dy;
                            if ty < 0 || ty >= map_h {
                                continue;
                            }
                            for dx in -rad..=rad {
                                if dx * dx + dy * dy > r2 {
                                    continue;
                                }
                                let tx = anchor_x as i32 + dx;
                                if tx < 0 || tx >= map_w {
                                    continue;
                                }
                                let ux = tx as u16;
                                let uy = ty as u16;
                                let cur_owner = ctx.world.worldmap.get_owner_actor(ux, uy);
                                if cur_owner == prev_u16 || cur_owner == 0 {
                                    ctx.world.worldmap.set_owner_actor(ux, uy, new_u16);
                                    if ctx.world.worldmap.get_controller_region(ux, uy) == 0 {
                                        ctx.world
                                            .worldmap
                                            .set_controller_region(ux, uy, reg_u16);
                                    }
                                }
                            }
                        }
                        let chunks_x = ctx.world.worldmap.chunks_x;
                        let chunks = &ctx.world.worldmap.chunks;
                        for herd in &mut ctx.world.worldmap.herds {
                            let (ci, lo) =
                                ContiguousWorldMap::tile_index(herd.home_x, herd.home_y, chunks_x);
                            if let Some(ch) = chunks.get(ci) {
                                if lo < ch.controller_region.len()
                                    && ch.controller_region[lo] == reg_u16
                                {
                                    herd.domesticated_by = Some(attacker_id);
                                }
                            }
                        }
                    }

                    for wp in &mut ctx.world.workplaces {
                        if wp.region_id == rid && wp.owner_actor == Some(defender_id) {
                            wp.owner_actor = Some(attacker_id);
                        }
                    }

                    // Clear defender's old Governor assignment so they cannot linger and block ! purge
                    if let Some(old_gov_id) = ctx
                        .world
                        .graph
                        .office_assignment
                        .remove(&(rid, OfficeKind::Governor))
                    {
                        if let Some(old_gov) = ctx.world.graph.characters.get_mut(&old_gov_id) {
                            old_gov.plotting_coup = false;
                        }
                    }

                    // Transfer seams tied to the captured region or defender seams within 24 tiles
                    let mut transferred_seams: Vec<(u32, u16, u16)> = Vec::new();
                    for seam in &mut ctx.world.worldmap.seams {
                        let dx = seam.x as i32 - anchor_x as i32;
                        let dy = seam.y as i32 - anchor_y as i32;
                        let within_24 = dx * dx + dy * dy <= 24 * 24;
                        if seam.claimed_region == Some(rid)
                            || (seam.claimed_by_actor == Some(defender_id) && within_24)
                        {
                            seam.claimed_by_actor = Some(attacker_id);
                            seam.claimed_region = Some(rid);
                            transferred_seams.push((seam.id, seam.x, seam.y));
                        }
                    }
                    for (sid, sx, sy) in transferred_seams {
                        if ctx.world.worldmap.is_initialized() {
                            ctx.world
                                .worldmap
                                .set_owner_actor(sx, sy, attacker_id.0 as u16);
                            ctx.world
                                .worldmap
                                .set_controller_region(sx, sy, rid.0 as u16);
                        }
                        ctx.world.record_seam_discovery(attacker_id, sid);
                    }

                    // Redirect in-flight trade convoys bound for the captured city so the conqueror pays
                    for cv in &mut ctx.world.trade_convoys {
                        if !cv.intercepted && cv.dest_region_id == rid {
                            cv.buyer_actor_id = attacker_id;
                        }
                    }

                    // Transfer overlapping defender LandClaims in settlement radius (protecting other held capitals)
                    let claim_rad = (anchor_radius as i32).max(12);
                    for cl in &mut ctx.world.land_claims {
                        if cl.actor_id != defender_id {
                            continue;
                        }
                        let dx = cl.x as i32 - anchor_x as i32;
                        let dy = cl.y as i32 - anchor_y as i32;
                        let reach = cl.radius as i32 + claim_rad;
                        if dx * dx + dy * dy <= reach * reach {
                            let guards_other_capital = cl.claimed_tick == 0
                                && ctx.world.worldmap.settlements.iter().any(|s| {
                                    s.region_id != rid
                                        && s.controller_actor == Some(defender_id)
                                        && ((s.x as i32 - cl.x as i32).pow(2)
                                            + (s.y as i32 - cl.y as i32).pow(2)
                                            <= 10 * 10)
                                });
                            if !guards_other_capital {
                                cl.actor_id = attacker_id;
                                cl.is_contested = false;
                                cl.contested_by = None;
                            }
                        }
                    }

                    // Playable Exile transition if defender now owns 0 regions
                    let region_name = ctx
                        .world
                        .graph
                        .regions
                        .get(&rid)
                        .map(|r| r.name.clone())
                        .unwrap_or(anchor_name);
                    let attacker_name = ctx
                        .world
                        .graph
                        .actors
                        .get(&attacker_id)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| attacker_id.to_string());
                    let defender_name = ctx
                        .world
                        .graph
                        .actors
                        .get(&defender_id)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| defender_id.to_string());

                    let remaining_def_regions = ctx.world.graph.actor_regions(defender_id);
                    let defender_exiled = remaining_def_regions.is_empty();
                    if defender_exiled {
                        if let Some(act) = ctx.world.graph.actors.get_mut(&defender_id) {
                            act.actor_kind = ActorKind::Exile;
                            act.active = true;
                            act.capital_site_id = None;
                        }
                        ctx.bus.emit(
                            tick,
                            "conflict_v2",
                            EventKind::SovereignExiled,
                            defender_id,
                            vec![rid, attacker_id],
                            serde_json::json!({
                                "lost_region": rid,
                                "conqueror": attacker_id,
                                "exile_since_tick": tick,
                                "summary": format!(
                                    "{defender_name} lost their last city {region_name} to {attacker_name} and entered playable exile"
                                ),
                            }),
                            ChronicleTier::Historic,
                        );
                    } else if is_capital {
                        let next_cap = ctx
                            .world
                            .graph
                            .region_primary_site(remaining_def_regions[0]);
                        if let Some(act) = ctx.world.graph.actors.get_mut(&defender_id) {
                            act.capital_site_id = next_cap;
                        }
                    }

                    // If attacker was an Exile reclaiming land, restore Sovereign status
                    let new_cap_site = ctx.world.graph.region_primary_site(rid);
                    if let Some(att_act) = ctx.world.graph.actors.get_mut(&attacker_id) {
                        if att_act.capital_site_id.is_none() {
                            att_act.actor_kind = ActorKind::Sovereign;
                            att_act.capital_site_id = new_cap_site;
                        }
                    }
                    ctx.world.record_region_discovery(attacker_id, rid);

                    let exile_note = if defender_exiled {
                        format!("; {defender_name} fled into playable exile")
                    } else {
                        String::new()
                    };
                    let summary = format!(
                        "{levy_name} ({attacker_name}) captured {region_name} from {defender_name} after a {new_ticks}-tick siege{exile_note}"
                    );

                    // Emit RegionCaptured (triggers ArchiveCaptured in archives_v1 & WakeAlert in engine!)
                    ctx.bus.emit(
                        tick,
                        "conflict_v2",
                        EventKind::RegionCaptured,
                        rid,
                        vec![attacker_id, defender_id],
                        serde_json::json!({
                            "new_owner": attacker_id,
                            "prev_owner": defender_id,
                            "levy_id": levy_id,
                            "levy_name": levy_name,
                            "siege_ticks": new_ticks,
                            "summary": summary,
                        }),
                        ChronicleTier::Historic,
                    );
                    ctx.bus.emit(
                        tick,
                        "conflict_v2",
                        EventKind::CitizenMilestone,
                        rid,
                        vec![attacker_id, defender_id],
                        serde_json::json!({
                            "kind": "city_captured",
                            "region_id": rid,
                            "region_name": region_name,
                            "attacker_actor": attacker_id,
                            "defender_actor": defender_id,
                            "levy_id": levy_id,
                            "levy_name": levy_name,
                            "siege_ticks": new_ticks,
                            "defender_exiled": defender_exiled,
                            "x": anchor_x,
                            "y": anchor_y,
                            "summary": summary,
                        }),
                        ChronicleTier::Historic,
                    );

                    demobilize_levy(ctx.world, ctx.bus, tick, li);
                } else {
                    self.settlement_siege_ticks.insert(levy_id, (rid, new_ticks));
                    active_siege_levies.insert(levy_id);
                    ctx.world.active_sieges.push(ActiveSiegeInfo {
                        region_id: rid,
                        levy_id,
                        attacker_actor_id: attacker_id,
                        defender_actor_id: Some(defender_id),
                        ticks: new_ticks,
                        required_ticks,
                    });
                    let members = ctx.world.levies[li].member_person_ids.clone();
                    let label = format!(
                        "Besieging {anchor_name} ({new_ticks}/{required_ticks}) with {levy_name}"
                    );
                    for pid in members {
                        if let Some(p) = ctx
                            .world
                            .people
                            .iter_mut()
                            .find(|p| p.id == pid && p.alive)
                        {
                            p.activity_label = label.clone();
                        }
                    }
                }
            }

            self.settlement_siege_ticks
                .retain(|lid, _| active_siege_levies.contains(lid));
            ctx.world
                .active_sieges
                .sort_by_key(|s| (s.region_id, s.levy_id));
            if any_city_captured {
                crate::worldmap_v2::refresh_border_disputes(ctx.world, ctx.bus, tick);
            }
        }

        // 6. Military Resolution of a Disputed Border Claim:
        //    When an active levy holds a BorderDispute within 10 tiles (at or near march end)
        //    with no rival levy within 22 tiles, seize the rival's non-capital frontier claim
        //    (or extract conserved border tribute & reset truce on a capital charter) and demobilize cleanly.
        if !ctx.world.border_disputes.is_empty() {
            let mut dispute_ids: Vec<u32> =
                ctx.world.border_disputes.iter().map(|d| d.id).collect();
            dispute_ids.sort_unstable();

            for dispute_id in dispute_ids {
                let Some(bd) = ctx
                    .world
                    .border_disputes
                    .iter()
                    .find(|d| d.id == dispute_id)
                    .cloned()
                else {
                    continue;
                };

                let holder = ctx
                    .world
                    .levies
                    .iter()
                    .enumerate()
                    .find(|(_, lv)| {
                        (lv.actor_id == bd.actor_a || lv.actor_id == bd.actor_b)
                            && !matches!(lv.status, LevyStatus::Demobilized | LevyStatus::Returning)
                            && !lv.member_person_ids.is_empty()
                            && !self.settlement_siege_ticks.contains_key(&lv.id)
                            && dist_sq(lv.x, lv.y, bd.x as f32, bd.y as f32) <= 10.0 * 10.0
                            && (lv.status == LevyStatus::HoldingChokepoint
                                || lv.route_tiles.is_empty()
                                || lv.route_idx + 4 >= lv.route_tiles.len())
                    })
                    .map(|(i, _)| i);
                let Some(li) = holder else {
                    continue;
                };

                let victor_actor = ctx.world.levies[li].actor_id;
                let rival_actor = if victor_actor == bd.actor_a {
                    bd.actor_b
                } else {
                    bd.actor_a
                };

                let rival_contesting = ctx.world.levies.iter().any(|other| {
                    other.actor_id == rival_actor
                        && !matches!(other.status, LevyStatus::Demobilized | LevyStatus::Returning)
                        && !other.member_person_ids.is_empty()
                        && dist_sq(other.x, other.y, bd.x as f32, bd.y as f32) <= 22.0 * 22.0
                });
                if rival_contesting {
                    continue;
                }

                let levy_id = ctx.world.levies[li].id;
                let levy_name = ctx.world.levies[li].name.clone();
                let rival_claim_id = if victor_actor == bd.actor_a {
                    bd.claim_b_id
                } else {
                    bd.claim_a_id
                };
                let rival_claim_idx = ctx
                    .world
                    .land_claims
                    .iter()
                    .position(|c| c.id == rival_claim_id && c.actor_id == rival_actor);

                let is_non_capital_frontier = if let Some(cidx) = rival_claim_idx {
                    let rc = &ctx.world.land_claims[cidx];
                    let near_rival_anchor = ctx.world.worldmap.settlements.iter().any(|s| {
                        s.controller_actor == Some(rival_actor) && {
                            let dx = s.x as i32 - rc.x as i32;
                            let dy = s.y as i32 - rc.y as i32;
                            dx * dx + dy * dy <= 10 * 10
                        }
                    });
                    !near_rival_anchor || rc.claimed_tick > 0
                } else {
                    false
                };

                let victor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&victor_actor)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| victor_actor.to_string());
                let rival_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&rival_actor)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| rival_actor.to_string());
                let primary_ent = ctx
                    .world
                    .graph
                    .actor_capital_region(victor_actor)
                    .or_else(|| ctx.world.graph.actor_regions(victor_actor).into_iter().next())
                    .unwrap_or(victor_actor);

                if is_non_capital_frontier {
                    if let Some(cidx) = rival_claim_idx {
                        let (cx, cy, radius_i32, claim_id, claim_name) = {
                            let cl = &mut ctx.world.land_claims[cidx];
                            cl.actor_id = victor_actor;
                            cl.is_contested = false;
                            cl.contested_by = None;
                            (cl.x, cl.y, cl.radius as i32, cl.id, cl.name.clone())
                        };

                        if ctx.world.worldmap.is_initialized() {
                            let map_w = ctx.world.worldmap.width as i32;
                            let map_h = ctx.world.worldmap.height as i32;
                            let r2 = radius_i32 * radius_i32;
                            let new_u16 = victor_actor.0 as u16;
                            let prev_u16 = rival_actor.0 as u16;
                            for dy in -radius_i32..=radius_i32 {
                                let ty = cy as i32 + dy;
                                if ty < 0 || ty >= map_h {
                                    continue;
                                }
                                for dx in -radius_i32..=radius_i32 {
                                    if dx * dx + dy * dy > r2 {
                                        continue;
                                    }
                                    let tx = cx as i32 + dx;
                                    if tx < 0 || tx >= map_w {
                                        continue;
                                    }
                                    let ux = tx as u16;
                                    let uy = ty as u16;
                                    if ctx.world.worldmap.get_biome(ux, uy) == BIOME_RIVER_WATER {
                                        continue;
                                    }
                                    if ctx.world.worldmap.get_structure(ux, uy)
                                        == STRUCT_SETTLEMENT_HALL
                                    {
                                        continue;
                                    }
                                    let cur_owner = ctx.world.worldmap.get_owner_actor(ux, uy);
                                    if cur_owner == 0 || cur_owner == prev_u16 {
                                        ctx.world.worldmap.set_owner_actor(ux, uy, new_u16);
                                    }
                                }
                            }
                        }

                        crate::worldmap_v2::refresh_border_disputes(ctx.world, ctx.bus, tick);

                        let summary = format!(
                            "{levy_name} ({victor_name}) secured border dispute #{} at ({},{}) and seized frontier claim #{claim_id} ({claim_name}) from {rival_name}",
                            bd.id, bd.x, bd.y
                        );
                        ctx.bus.emit(
                            tick,
                            "conflict_v2",
                            EventKind::CitizenMilestone,
                            primary_ent,
                            vec![victor_actor, rival_actor],
                            serde_json::json!({
                                "kind": "border_claim_seized",
                                "resolution": "claim_seized",
                                "dispute_id": bd.id,
                                "claim_id": claim_id,
                                "claim_name": claim_name,
                                "levy_id": levy_id,
                                "levy_name": levy_name,
                                "victor_actor": victor_actor,
                                "rival_actor": rival_actor,
                                "tribute_coin": 0.0,
                                "x": bd.x,
                                "y": bd.y,
                                "summary": summary,
                            }),
                            ChronicleTier::Historic,
                        );
                    }
                } else {
                    let mut tribute = 0.0f64;
                    if ctx.world.currencies.contains_key(&rival_actor)
                        && ctx.world.currencies.contains_key(&victor_actor)
                    {
                        let rival_treasury = ctx.world.currencies[&rival_actor].treasury_coin;
                        if rival_treasury >= 10.0 {
                            let raw = (rival_treasury * 0.25).min(60.0);
                            tribute = ((raw * 100.0).round() / 100.0).min(rival_treasury);
                            if tribute > 0.0 {
                                if let Some(rc) = ctx.world.currencies.get_mut(&rival_actor) {
                                    rc.treasury_coin =
                                        (((rc.treasury_coin - tribute).max(0.0)) * 100.0).round()
                                            / 100.0;
                                }
                                if let Some(vc) = ctx.world.currencies.get_mut(&victor_actor) {
                                    vc.treasury_coin =
                                        ((vc.treasury_coin + tribute) * 100.0).round() / 100.0;
                                }
                            }
                        }
                    }

                    if let Some(d) = ctx
                        .world
                        .border_disputes
                        .iter_mut()
                        .find(|d| d.id == bd.id)
                    {
                        d.opened_tick = tick;
                        d.tension_bonus = crate::worldmap_v2::border_dispute_tension_bonus(0);
                    }
                    self.last_organic_clash_tick
                        .insert(canonical_actor_pair_key(bd.actor_a, bd.actor_b), tick);

                    let summary = if tribute > 0.0 {
                        format!(
                            "{levy_name} ({victor_name}) enforced a border armistice on dispute #{} at ({},{}), exacting {tribute:.2} coin tribute from {rival_name}",
                            bd.id, bd.x, bd.y
                        )
                    } else {
                        format!(
                            "{levy_name} ({victor_name}) enforced a temporary border armistice on dispute #{} at ({},{}) against {rival_name}",
                            bd.id, bd.x, bd.y
                        )
                    };
                    ctx.bus.emit(
                        tick,
                        "conflict_v2",
                        EventKind::CitizenMilestone,
                        primary_ent,
                        vec![victor_actor, rival_actor],
                        serde_json::json!({
                            "kind": "border_claim_seized",
                            "resolution": "border_tribute",
                            "dispute_id": bd.id,
                            "claim_id": rival_claim_id,
                            "levy_id": levy_id,
                            "levy_name": levy_name,
                            "victor_actor": victor_actor,
                            "rival_actor": rival_actor,
                            "tribute_coin": tribute,
                            "x": bd.x,
                            "y": bd.y,
                            "summary": summary,
                        }),
                        ChronicleTier::Historic,
                    );
                }

                demobilize_levy(ctx.world, ctx.bus, tick, li);
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "raise_levy" => {
                let home_rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());

                let Some(home_rid) = home_rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "raise_levy requires a valid 'region'".into(),
                    });
                };

                if let Some(Some(owner)) = ctx.world.graph.region_controller.get(&home_rid) {
                    if *owner != order.actor_id {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "actor {} does not control region {}",
                                order.actor_id, home_rid
                            ),
                        });
                    }
                }

                let desired_count = order
                    .params
                    .get("count")
                    .and_then(|v| v.as_i64())
                    .map(|c| c.clamp(4, 36) as usize)
                    .unwrap_or(8);

                let target_rid = order
                    .params
                    .get("target")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| *rid != home_rid && ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| pick_default_target_region(ctx.world, home_rid, order.actor_id))
                    .unwrap_or(home_rid);

                // Exclude citizens already deployed in active levies
                let mut already_deployed: BTreeSet<u32> = BTreeSet::new();
                for lv in &ctx.world.levies {
                    if lv.status != LevyStatus::Demobilized {
                        for &pid in &lv.member_person_ids {
                            already_deployed.insert(pid);
                        }
                    }
                }

                // Track current worker counts per workplace so pass 1 keeps >= 1 worker per workplace
                let mut wp_remaining_workers: BTreeMap<u32, usize> = ctx
                    .world
                    .workplaces
                    .iter()
                    .filter(|wp| wp.region_id == home_rid)
                    .map(|wp| (wp.id, wp.worker_ids.len()))
                    .collect();

                // Rank alive eligible citizens by (strength + dexterity) desc, id asc
                let mut employed: Vec<(u16, u32, u32)> = Vec::new();
                let mut unemployed: Vec<(u16, u32)> = Vec::new();
                for p in &ctx.world.people {
                    if !p.alive || p.region_id != home_rid || already_deployed.contains(&p.id) {
                        continue;
                    }
                    let score = p.aptitudes.strength as u16 + p.aptitudes.dexterity as u16;
                    if let Some(wid) = p.workplace_id {
                        employed.push((score, p.id, wid));
                    } else {
                        unemployed.push((score, p.id));
                    }
                }
                employed.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                unemployed.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

                let mut chosen_ids: Vec<u32> = Vec::with_capacity(desired_count);
                let mut deferred_last_workers: Vec<u32> = Vec::new();

                // Pass 1: high-strength/dexterity workplace workers leaving >= 1 worker per workplace
                for &(_, pid, wid) in &employed {
                    if chosen_ids.len() >= desired_count {
                        break;
                    }
                    let rem = wp_remaining_workers.get(&wid).copied().unwrap_or(0);
                    if rem > 1 {
                        chosen_ids.push(pid);
                        wp_remaining_workers.insert(wid, rem - 1);
                    } else {
                        deferred_last_workers.push(pid);
                    }
                }
                // Pass 2: unassigned citizens
                for &(_, pid) in &unemployed {
                    if chosen_ids.len() >= desired_count {
                        break;
                    }
                    chosen_ids.push(pid);
                }
                // Pass 3: remaining workplace workers if still short
                for pid in deferred_last_workers {
                    if chosen_ids.len() >= desired_count {
                        break;
                    }
                    chosen_ids.push(pid);
                }

                if chosen_ids.is_empty() {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("no eligible alive citizens available in {home_rid}"),
                    });
                }

                let levy_id = self.alloc_levy_id(ctx.world);
                let region_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&home_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| format!("{home_rid}"));

                let needed_gear = (chosen_ids.len() as u32).saturating_mul(2);
                let preliminary_name = format!("{region_name} Levy #{levy_id}");
                let (gear_units_crafted, gear_tier) = draw_crafted_gear(
                    ctx.world,
                    home_rid,
                    order.actor_id,
                    needed_gear,
                    ctx.tick,
                    &preliminary_name,
                );
                let levy_name = format!("{region_name} {} #{levy_id}", levy_unit_label(gear_tier));
                let soldier_title = soldier_title_for_tier(gear_tier);

                // Actually pull conscripts out of world.workplaces & log personal diary entries
                let mut former_workplaces: Vec<(u32, u32)> = Vec::new();
                for &pid in &chosen_ids {
                    let Some(pi) = ctx.world.people.iter().position(|p| p.id == pid) else {
                        continue;
                    };
                    let former_wp_id = ctx.world.people[pi].workplace_id;
                    let wp_name = if let Some(wid) = former_wp_id {
                        if let Some(wp) = ctx.world.workplaces.iter_mut().find(|w| w.id == wid) {
                            wp.worker_ids.retain(|&id| id != pid);
                            former_workplaces.push((pid, wid));
                            let pname = ctx.world.people[pi].name.clone();
                            push_workplace_log(
                                wp,
                                format!("t{}: {pname} conscripted into {levy_name}", ctx.tick),
                            );
                            Some(wp.name.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    let p = &mut ctx.world.people[pi];
                    p.workplace_id = None;
                    p.emergent_title = soldier_title.to_string();
                    p.activity_label = format!("Marching in {levy_name}");
                    if let Some(wname) = wp_name {
                        p.log_event(
                            ctx.tick,
                            format!("Conscripted from {wname} into {levy_name}"),
                        );
                    } else {
                        p.log_event(
                            ctx.tick,
                            format!("Conscripted from {region_name} into {levy_name}"),
                        );
                    }
                }

                // Stamp STRUCT_BARRACKS near town center if none nearby
                stamp_barracks_near(ctx.world, home_rid, order.actor_id);

                // Build contiguous route & detect chokepoint
                let route_tiles = build_contiguous_route(ctx.world, home_rid, target_rid);
                let chokepoint_tile = detect_chokepoint(&ctx.world.worldmap, &route_tiles);
                let start_tile = route_tiles
                    .first()
                    .copied()
                    .unwrap_or_else(|| settlement_coords(ctx.world, home_rid));

                // Draw initial campaign rations from local Bakery/FarmPlot
                let food_drawn =
                    draw_local_rations(ctx.world, home_rid, 10, ctx.tick, &levy_name);
                let initial_rations = (60 + (food_drawn * 4).min(40)).min(100) as u16;
                let has_pacifist_sect =
                    region_has_sect_tenet(ctx.world, home_rid, SectTenet::PacifistLevy, 30);
                if has_pacifist_sect {
                    for est in ctx.world.graph.estates.values_mut() {
                        if est.region_id == home_rid {
                            est.unrest = (est.unrest + 0.08).min(1.0);
                        }
                    }
                }
                let initial_morale = if has_pacifist_sect { 68u8 } else { 80u8 };
                let strength_score = compute_levy_strength(
                    ctx.world,
                    &chosen_ids,
                    gear_tier,
                    initial_rations,
                    initial_morale,
                );

                let levy = CitizenLevy {
                    id: levy_id,
                    name: levy_name.clone(),
                    actor_id: order.actor_id,
                    home_region_id: home_rid,
                    target_region_id: target_rid,
                    x: start_tile.0 as f32,
                    y: start_tile.1 as f32,
                    route_tiles,
                    route_idx: 0,
                    member_person_ids: chosen_ids.clone(),
                    former_workplaces,
                    gear_tier,
                    gear_label: gear_tier.label().to_string(),
                    gear_units_crafted,
                    supply_rations: initial_rations,
                    morale: initial_morale,
                    strength_score,
                    status: LevyStatus::Mustering,
                    chokepoint_tile,
                    created_tick: ctx.tick,
                };
                ctx.world.levies.push(levy);
                let levy_idx = ctx.world.levies.len() - 1;

                // Spawn accompanying physical SupplyTrain
                let train = self.spawn_supply_train_for_levy(ctx.world, levy_idx, ctx.tick);

                // Bump war_weariness (+10) in home region
                let ideo_entry = ctx
                    .world
                    .region_ideologies
                    .entry(home_rid)
                    .or_insert_with(|| RegionIdeologyState {
                        region_id: home_rid,
                        profile: IdeologyProfile::default(),
                        dominant_ethos: "Balanced Civic".to_string(),
                        drift_summary: "Initial muster".to_string(),
                        war_weariness: 0,
                        tension_score: 0,
                    });
                ideo_entry.war_weariness = ideo_entry.war_weariness.saturating_add(10).min(100);

                let summary = format!(
                    "Raised {levy_name} ({} citizens, {}, {} crafted gear, {} supply train #{})",
                    chosen_ids.len(),
                    gear_tier.label(),
                    gear_units_crafted,
                    train.mode.label(),
                    train.id
                );
                ctx.bus.emit(
                    ctx.tick,
                    "conflict_v2",
                    EventKind::CitizenMilestone,
                    home_rid,
                    vec![order.actor_id, target_rid],
                    serde_json::json!({
                        "kind": "levy_raised",
                        "levy_id": levy_id,
                        "levy_name": levy_name,
                        "members": chosen_ids.len(),
                        "gear_tier": gear_tier.code(),
                        "gear_units_crafted": gear_units_crafted,
                        "supply_train_id": train.id,
                        "supply_mode": train.mode.code(),
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted { note: summary })
            }
            "march_levy" => {
                let Some(levy_id) = order
                    .params
                    .get("levy_id")
                    .and_then(|v| v.as_i64())
                    .and_then(|n| u32::try_from(n).ok())
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "march_levy requires integer 'levy_id'".into(),
                    });
                };

                let Some(target_rid) = order
                    .params
                    .get("target")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "march_levy requires valid 'target' region".into(),
                    });
                };

                let Some(li) = ctx.world.levies.iter().position(|l| {
                    l.id == levy_id
                        && l.actor_id == order.actor_id
                        && l.status != LevyStatus::Demobilized
                }) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("active levy #{levy_id} not found for actor"),
                    });
                };

                let cur_tile = (
                    ctx.world.levies[li].x.round().max(0.0) as u16,
                    ctx.world.levies[li].y.round().max(0.0) as u16,
                );
                let new_route = build_route_from_pos_to_region(ctx.world, cur_tile, target_rid);
                let new_cp = detect_chokepoint(&ctx.world.worldmap, &new_route);
                let levy_name = ctx.world.levies[li].name.clone();
                let members = ctx.world.levies[li].member_person_ids.clone();

                {
                    let lv = &mut ctx.world.levies[li];
                    lv.target_region_id = target_rid;
                    lv.route_tiles = new_route;
                    lv.route_idx = 0;
                    lv.chokepoint_tile = new_cp;
                    lv.status = LevyStatus::Marching;
                }
                for pid in members {
                    if let Some(p) = ctx.world.people.iter_mut().find(|p| p.id == pid && p.alive) {
                        p.activity_label = format!("Marching in {levy_name}");
                    }
                }

                Some(OrderOutcome::Accepted {
                    note: format!("Retargeted {levy_name} toward {target_rid}"),
                })
            }
            "dispatch_supply" => {
                let Some(levy_id) = order
                    .params
                    .get("levy_id")
                    .and_then(|v| v.as_i64())
                    .and_then(|n| u32::try_from(n).ok())
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "dispatch_supply requires integer 'levy_id'".into(),
                    });
                };

                let Some(li) = ctx.world.levies.iter().position(|l| {
                    l.id == levy_id
                        && l.actor_id == order.actor_id
                        && l.status != LevyStatus::Demobilized
                }) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("active levy #{levy_id} not found for actor"),
                    });
                };

                let train = self.spawn_supply_train_for_levy(ctx.world, li, ctx.tick);
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Dispatched {} #{} ({} rations) to levy #{levy_id}",
                        train.mode.label(),
                        train.id,
                        train.cargo_rations
                    ),
                })
            }
            "demobilize" => {
                let Some(levy_id) = order
                    .params
                    .get("levy_id")
                    .and_then(|v| v.as_i64())
                    .and_then(|n| u32::try_from(n).ok())
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "demobilize requires integer 'levy_id'".into(),
                    });
                };

                let Some(li) = ctx.world.levies.iter().position(|l| {
                    l.id == levy_id
                        && l.actor_id == order.actor_id
                        && l.status != LevyStatus::Demobilized
                }) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("active levy #{levy_id} not found for actor"),
                    });
                };

                let levy_name = ctx.world.levies[li].name.clone();
                self.settlement_siege_ticks.remove(&levy_id);
                let restored = demobilize_levy(ctx.world, ctx.bus, ctx.tick, li);
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Demobilized {levy_name}; restored {restored} citizens to former workplaces"
                    ),
                })
            }
            _ => None,
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in region_ids {
            let tension = world
                .region_ideologies
                .get(&rid)
                .map(|s| s.tension_score as i64)
                .unwrap_or(0);
            let active_levies = world
                .levies
                .iter()
                .filter(|l| l.home_region_id == rid && l.status != LevyStatus::Demobilized)
                .count() as i64;
            world
                .truth
                .set_measured(rid, "ideology.tension", FieldValue::Int(tension));
            world
                .truth
                .set_measured(rid, "levies.active", FieldValue::Int(active_levies));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn total_warehouse_stock(world: &WorldState) -> u64 {
        world
            .region_inventories
            .values()
            .flat_map(|inv| inv.stocks.values())
            .map(|&v| v as u64)
            .sum()
    }

    #[test]
    fn border_dispute_escalates_tension_raises_unrest_and_conserves_goods() {
        let cfg = LegendsConfig::default();
        let (mut world, mut bus) = LegendsGenerator::generate("v26_p2_pain", 92601, &cfg);

        let sovereigns: Vec<ActorId> = world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let cap_a = world.graph.actor_capital_region(actor_a).unwrap();
        let cap_b = world.graph.actor_capital_region(actor_b).unwrap();

        world.land_claims.retain(|c| {
            let dx = c.x as i32 - 130;
            let dy = c.y as i32 - 124;
            dx * dx + dy * dy > 45 * 45
        });
        world.border_disputes.clear();
        let next_cid = world.land_claims.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        world.land_claims.push(LandClaim {
            id: next_cid,
            actor_id: actor_a,
            name: "West Ford Claim".into(),
            x: 120,
            y: 124,
            radius: 16,
            claimed_tick: 1,
            is_contested: false,
            contested_by: None,
        });
        world.land_claims.push(LandClaim {
            id: next_cid + 1,
            actor_id: actor_b,
            name: "East Ford Claim".into(),
            x: 140,
            y: 124,
            radius: 16,
            claimed_tick: 1,
            is_contested: false,
            contested_by: None,
        });

        // Verify escalating tension_bonus across age tiers (0 -> 18, 70 -> 28, 200 -> 40)
        crate::worldmap_v2::refresh_border_disputes(&mut world, &mut bus, 10);
        assert_eq!(world.border_disputes.len(), 1);
        assert_eq!(world.border_disputes[0].opened_tick, 10);
        assert_eq!(world.border_disputes[0].tension_bonus, 18);

        crate::worldmap_v2::refresh_border_disputes(&mut world, &mut bus, 80);
        assert_eq!(world.border_disputes[0].opened_tick, 10);
        assert_eq!(world.border_disputes[0].tension_bonus, 28);

        crate::worldmap_v2::refresh_border_disputes(&mut world, &mut bus, 200);
        assert_eq!(world.border_disputes[0].opened_tick, 10);
        assert_eq!(world.border_disputes[0].tension_bonus, 40);

        // Seed raw stocks, low unrest, and a trade convoy near the dispute midpoint (130, 124)
        let owned_rids: BTreeSet<RegionId> = world
            .graph
            .actor_regions(actor_a)
            .into_iter()
            .chain(world.graph.actor_regions(actor_b))
            .collect();
        for &rid in &owned_rids {
            world
                .region_inventories
                .entry(rid)
                .or_default()
                .add(CommodityKind::IronOre, 25);
        }
        for est in world.graph.estates.values_mut() {
            if owned_rids.contains(&est.region_id) {
                est.unrest = 0.20;
            }
        }
        let unrest_before: f64 = world
            .graph
            .estates
            .values()
            .filter(|e| owned_rids.contains(&e.region_id))
            .map(|e| e.unrest)
            .sum();

        // Pick convoy id=1 so at tick=204: (204 + 1) % 5 == 0 triggers deterministic harassment
        world.trade_convoys.push(TradeConvoy {
            id: 1,
            origin_region_id: cap_a,
            dest_region_id: cap_b,
            seller_actor_id: actor_a,
            buyer_actor_id: actor_b,
            commodity: CommodityKind::Timber,
            qty: 20,
            unit_price: 2.0,
            tariff_paid: 0.0,
            mode: SupplyMode::FreightCarts,
            x: 130.0,
            y: 124.0,
            route_tiles: vec![(130, 124)],
            route_idx: 0,
            is_state_caravan: false,
            intercepted: false,
            is_bullion_settlement: false,
        });
        world.global_conservation.in_transit =
            world.global_conservation.in_transit.saturating_add(20);

        let mass_before = total_warehouse_stock(&world)
            + world.global_conservation.in_transit
            + world.global_conservation.sunk_consumed;
        let sunk_before = world.global_conservation.sunk_consumed;

        apply_border_dispute_pain(&mut world, &mut bus, 204);

        let unrest_after: f64 = world
            .graph
            .estates
            .values()
            .filter(|e| owned_rids.contains(&e.region_id))
            .map(|e| e.unrest)
            .sum();
        assert!(
            unrest_after > unrest_before,
            "expected frontier unrest to rise under active border dispute"
        );
        assert!(
            world.global_conservation.sunk_consumed > sunk_before,
            "expected disrupted raw stocks to record in global_conservation.sunk_consumed"
        );
        assert!(
            world
                .trade_convoys
                .iter()
                .find(|c| c.id == 1)
                .map(|c| c.qty < 20)
                .unwrap_or(false),
            "expected trade convoy near border dispute to lose skimmed cargo"
        );
        assert!(
            bus.history
                .iter()
                .any(|e| e.payload["kind"] == "border_harassment"),
            "expected border_harassment event to be emitted"
        );

        let mass_after = total_warehouse_stock(&world)
            + world.global_conservation.in_transit
            + world.global_conservation.sunk_consumed;
        assert_eq!(
            mass_before, mass_after,
            "expected strict physical commodity conservation across stock disruption & convoy harassment"
        );
    }

    #[test]
    fn festering_border_dispute_musters_organic_militia_and_resolves_claim() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v26_p2_organic", 92602, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let cap_b = engine.world.graph.actor_capital_region(actor_b).unwrap();

        // Establish first contact & polarized ideologies so tension_score cleanly exceeds 72
        engine.world.record_first_contact(
            actor_a,
            actor_b,
            0,
            128,
            124,
            cap_b,
            "Frontier clash contact".into(),
        );
        engine.world.land_claims.retain(|c| {
            let dx = c.x as i32 - 128;
            let dy = c.y as i32 - 124;
            dx * dx + dy * dy > 45 * 45
        });
        engine.world.border_disputes.clear();

        let next_cid = engine
            .world
            .land_claims
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0)
            + 1;
        let claim_a_id = next_cid;
        let claim_b_id = next_cid + 1;
        engine.world.land_claims.push(LandClaim {
            id: claim_a_id,
            actor_id: actor_a,
            name: "North Basin Claim".into(),
            x: 118,
            y: 124,
            radius: 16,
            claimed_tick: 1,
            is_contested: false,
            contested_by: None,
        });
        engine.world.land_claims.push(LandClaim {
            id: claim_b_id,
            actor_id: actor_b,
            name: "South Basin Claim".into(),
            x: 138,
            y: 124,
            radius: 16,
            claimed_tick: 1,
            is_contested: false,
            contested_by: None,
        });
        crate::worldmap_v2::refresh_border_disputes(&mut engine.world, &mut engine.bus, 1);
        assert_eq!(engine.world.border_disputes.len(), 1);
        engine.world.border_disputes[0].opened_tick = 0;

        // Seed divergent ideology profiles & low war weariness across owned regions so tick 192 triggers organic muster
        for rid in engine.world.graph.actor_regions(actor_a) {
            engine.world.region_ideologies.insert(
                rid,
                RegionIdeologyState {
                    region_id: rid,
                    profile: IdeologyProfile {
                        commons_vs_guild: -90,
                        ecology_vs_industry: -90,
                        open_vs_secret: -90,
                        autonomy_vs_state: -90,
                    },
                    dominant_ethos: "Ecological Commons".into(),
                    drift_summary: "Test polar A".into(),
                    war_weariness: 0,
                    tension_score: 90,
                },
            );
        }
        for rid in engine.world.graph.actor_regions(actor_b) {
            engine.world.region_ideologies.insert(
                rid,
                RegionIdeologyState {
                    region_id: rid,
                    profile: IdeologyProfile {
                        commons_vs_guild: 90,
                        ecology_vs_industry: 90,
                        open_vs_secret: 90,
                        autonomy_vs_state: 90,
                    },
                    dominant_ethos: "Industrial State".into(),
                    drift_summary: "Test polar B".into(),
                    war_weariness: 0,
                    tension_score: 90,
                },
            );
        }

        // Advance to tick 192 (divisible by 48, dispute age 192 >= 96)
        engine.world.tick = 191;
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "border_militia_mustered"
            }),
            "expected Historic border_militia_mustered milestone on festering dispute"
        );
        let active_militias: Vec<usize> = engine
            .world
            .levies
            .iter()
            .enumerate()
            .filter(|(_, l)| l.status != LevyStatus::Demobilized)
            .map(|(i, _)| i)
            .collect();
        assert!(
            !active_militias.is_empty(),
            "expected organic frontier militia(s) to be mustered"
        );
        let victor_idx = active_militias[0];
        let victor_actor = engine.world.levies[victor_idx].actor_id;
        let rival_claim_id = if victor_actor == actor_a {
            claim_b_id
        } else {
            claim_a_id
        };
        assert!(
            (4..=6).contains(&engine.world.levies[victor_idx].member_person_ids.len()),
            "expected organic militia size in 4..=6"
        );

        // Move the victor uncontested onto the dispute midpoint (128, 124) & demobilize any rival militia
        for (idx, lv) in engine.world.levies.iter_mut().enumerate() {
            if idx == victor_idx {
                lv.x = 128.0;
                lv.y = 124.0;
                lv.status = LevyStatus::HoldingChokepoint;
                lv.route_tiles = vec![(128, 124)];
                lv.route_idx = 0;
            } else {
                lv.status = LevyStatus::Demobilized;
            }
        }

        engine.step_n(1);

        let seized = engine
            .world
            .land_claims
            .iter()
            .find(|c| c.id == rival_claim_id)
            .expect("rival claim should still exist under new owner");
        assert_eq!(
            seized.actor_id, victor_actor,
            "expected uncontested militia holding border to seize rival frontier claim"
        );
        assert!(
            engine.world.border_disputes.is_empty(),
            "expected border dispute to resolve after frontier claim seizure"
        );
        assert_eq!(
            engine.world.levies[victor_idx].status,
            LevyStatus::Demobilized,
            "expected victorious militia to demobilize cleanly after securing border"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "border_claim_seized"
            }),
            "expected Historic border_claim_seized milestone"
        );
    }

    #[test]
    fn renounce_claim_withdraws_frontier_claim_and_clears_dispute() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v26_p2_renounce", 92603, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let cap_b = engine.world.graph.actor_capital_region(actor_b).unwrap();

        if let Some(c) = engine.world.currencies.get_mut(&actor_a) {
            c.treasury_coin = 300.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_b) {
            c.treasury_coin = 300.0;
        }
        engine.world.record_first_contact(
            actor_a,
            actor_b,
            0,
            128,
            124,
            cap_b,
            "Diplomatic frontier contact".into(),
        );
        engine.world.land_claims.retain(|c| {
            let dx = c.x as i32 - 128;
            let dy = c.y as i32 - 124;
            dx * dx + dy * dy > 45 * 45
        });
        engine.world.border_disputes.clear();

        let mut claim_a = BTreeMap::new();
        claim_a.insert("x".into(), FieldValue::Int(122));
        claim_a.insert("y".into(), FieldValue::Int(124));
        claim_a.insert("radius".into(), FieldValue::Int(16));
        claim_a.insert("name".into(), FieldValue::Text("Saltmark Claim".into()));
        engine.submit_order(actor_a, "claim_land", claim_a);

        let mut claim_b = BTreeMap::new();
        claim_b.insert("x".into(), FieldValue::Int(136));
        claim_b.insert("y".into(), FieldValue::Int(124));
        claim_b.insert("radius".into(), FieldValue::Int(16));
        claim_b.insert("name".into(), FieldValue::Text("Duskstep Claim".into()));
        engine.submit_order(actor_b, "claim_land", claim_b);
        engine.step_n(1);

        assert!(
            !engine.world.border_disputes.is_empty(),
            "expected overlapping claims to create a border dispute"
        );
        let frontier_b_id = engine
            .world
            .land_claims
            .iter()
            .find(|c| c.actor_id == actor_b && c.name == "Duskstep Claim")
            .map(|c| c.id)
            .expect("expected Duskstep Claim to exist");

        // Attempting to renounce actor_b's capital charter should be rejected
        if let Some(cap_anc) = engine.world.worldmap.settlement_anchor(cap_b) {
            if let Some(cap_claim_id) = engine
                .world
                .land_claims
                .iter()
                .find(|c| {
                    c.actor_id == actor_b
                        && (c.x as i32 - cap_anc.x as i32).pow(2)
                            + (c.y as i32 - cap_anc.y as i32).pow(2)
                            <= 8 * 8
                })
                .map(|c| c.id)
            {
                let mut bad_renounce = BTreeMap::new();
                bad_renounce.insert("claim_id".into(), FieldValue::Int(cap_claim_id as i64));
                engine.submit_order(actor_b, "renounce_claim", bad_renounce);
                engine.step_n(1);
                assert!(
                    engine.world.land_claims.iter().any(|c| c.id == cap_claim_id),
                    "capital founding charter must not be renounced"
                );
            }
        }

        // Peacefully renounce the non-capital frontier claim
        let mut renounce = BTreeMap::new();
        renounce.insert("claim_id".into(), FieldValue::Int(frontier_b_id as i64));
        engine.submit_order(actor_b, "renounce_claim", renounce);
        engine.step_n(1);

        assert!(
            engine
                .world
                .land_claims
                .iter()
                .all(|c| c.id != frontier_b_id),
            "expected Duskstep Claim to be removed after renounce_claim"
        );
        assert!(
            engine.world.border_disputes.is_empty(),
            "expected border dispute to clear after renouncing overlapping frontier claim"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "claim_renounced"
            }),
            "expected Notable claim_renounced milestone"
        );
    }

    #[test]
    fn citizen_levy_siege_captures_city_and_transitions_last_city_sovereign_to_exile() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("p3b_city_capture", 93010, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let attacker_id = sovereigns[0];
        let defender_id = sovereigns[1];
        let att_cap = engine.world.graph.actor_capital_region(attacker_id).unwrap();
        let def_cap = engine.world.graph.actor_capital_region(defender_id).unwrap();

        // Strip defender down to a single last city (def_cap) so conquering it triggers Playable Exile
        for rid in engine.world.graph.actor_regions(defender_id) {
            if rid != def_cap {
                engine.world.graph.region_controller.insert(rid, None);
                if let Some(reg) = engine.world.graph.regions.get(&rid) {
                    for sid in reg.site_ids.clone() {
                        engine.world.graph.site_controller.insert(sid, None);
                    }
                }
                if let Some(sa) = engine
                    .world
                    .worldmap
                    .settlements
                    .iter_mut()
                    .find(|s| s.region_id == rid)
                {
                    sa.controller_actor = None;
                }
            }
        }
        assert_eq!(
            engine.world.graph.actor_regions(defender_id),
            vec![def_cap],
            "defender should hold exactly one last city before siege"
        );

        let def_anchor = engine
            .world
            .worldmap
            .settlement_anchor(def_cap)
            .cloned()
            .expect("expected settlement anchor for defender capital");

        // Raise an attacking CitizenLevy from attacker's capital
        let mut raise_p = BTreeMap::new();
        raise_p.insert("region".into(), FieldValue::Entity(att_cap));
        raise_p.insert("target".into(), FieldValue::Entity(def_cap));
        raise_p.insert("count".into(), FieldValue::Int(8));
        engine.submit_order(attacker_id, "raise_levy", raise_p);
        engine.step_n(1);

        let levy_idx = engine
            .world
            .levies
            .iter()
            .position(|l| l.actor_id == attacker_id && l.status != LevyStatus::Demobilized)
            .expect("expected attacking levy to be raised");

        // Place attacking levy in siege position within 10 tiles of defender's settlement anchor
        {
            let lv = &mut engine.world.levies[levy_idx];
            lv.x = def_anchor.x as f32;
            lv.y = def_anchor.y as f32;
            lv.route_tiles = vec![(def_anchor.x, def_anchor.y)];
            lv.route_idx = 0;
            lv.status = LevyStatus::HoldingChokepoint;
            lv.supply_rations = 90;
        }

        // Step 15 ticks (10 capital siege ticks + up to 3 high-ground elevation ticks)
        engine.step_n(15);

        assert_eq!(
            engine
                .world
                .graph
                .region_controller
                .get(&def_cap)
                .copied()
                .flatten(),
            Some(attacker_id),
            "expected CitizenLevy siege to flip region_controller to attacker"
        );
        assert_eq!(
            engine
                .world
                .worldmap
                .settlement_anchor(def_cap)
                .and_then(|s| s.controller_actor),
            Some(attacker_id),
            "expected worldmap settlement controller_actor updated to attacker"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::RegionCaptured
                    && e.primary_entity == def_cap
                    && e.payload["new_owner"].as_u64() == Some(attacker_id.0)
            }),
            "expected Historic RegionCaptured event on city conquest"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ArchiveCaptured
                    && e.secondary_entities.contains(&def_cap)
            }),
            "expected archives_v1 to emit ArchiveCaptured upon RegionCaptured"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "city_captured"
                    && e.primary_entity == def_cap
            }),
            "expected Historic city_captured CitizenMilestone"
        );

        let def_actor = &engine.world.graph.actors[&defender_id];
        assert_eq!(
            def_actor.actor_kind,
            ActorKind::Exile,
            "expected defeated last-city sovereign to transition to ActorKind::Exile"
        );
        assert!(
            def_actor.active,
            "expected defeated last-city sovereign to remain active as a Playable Exile"
        );
        assert!(
            def_actor.capital_site_id.is_none(),
            "expected exiled actor capital_site_id cleared"
        );
        assert!(
            engine.world.graph.actor_regions(defender_id).is_empty(),
            "expected exiled actor to own 0 regions"
        );
        assert_eq!(
            engine.world.levies[levy_idx].status,
            LevyStatus::Demobilized,
            "expected victorious siege levy to demobilize cleanly after conquest"
        );
    }

    #[test]
    fn upstream_rival_river_effluent_raises_downstream_tension_and_tenure_persists() {
        let cfg = LegendsConfig::default();
        let (mut world, _bus) = LegendsGenerator::generate("p4b_water_tenure", 93011, &cfg);

        let sovereigns: Vec<ActorId> = world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let up_rid = world.graph.actor_capital_region(actor_a).unwrap();
        let down_rid = world.graph.actor_capital_region(actor_b).unwrap();

        world.first_contacts.clear();
        world.border_disputes.clear();
        world.region_river_metrics.clear();
        world.region_river_metrics.insert(
            up_rid,
            RegionRiverMetrics {
                region_id: up_rid,
                river_id: 1,
                river_name: "Silt Reach".into(),
                river_pos_pct: 20,
                water_flow: 1.0,
                effluent: 0.05,
                upstream_draw: 0.0,
                pathogen_inflow: 0.0,
            },
        );
        world.region_river_metrics.insert(
            down_rid,
            RegionRiverMetrics {
                region_id: down_rid,
                river_id: 1,
                river_name: "Silt Reach".into(),
                river_pos_pct: 80,
                water_flow: 1.0,
                effluent: 0.05,
                upstream_draw: 0.0,
                pathogen_inflow: 0.0,
            },
        );

        update_ideologies(&mut world, 1);
        let baseline_tension = world.region_ideologies[&down_rid].tension_score;

        // Upstream rival actor pollutes & drains the shared river
        if let Some(rm) = world.region_river_metrics.get_mut(&down_rid) {
            rm.effluent = 0.50;
            rm.water_flow = 0.55;
        }
        update_ideologies(&mut world, 24);
        let polluted_tension = world.region_ideologies[&down_rid].tension_score;
        assert!(
            polluted_tension >= baseline_tension + 14,
            "expected severe upstream rival river effluent/drain to raise downstream tension sharply ({baseline_tension} -> {polluted_tension})"
        );
        assert!(
            world.region_ideologies[&down_rid]
                .drift_summary
                .contains("water-rights"),
            "expected severe river grievance recorded in downstream drift_summary, got '{}'",
            world.region_ideologies[&down_rid].drift_summary
        );

        // Verify region_tenure persists across 24-tick ideological drift cycles
        world.region_tenure.insert(up_rid, LandTenure::GuildCharter);
        for t in [48u64, 72, 96, 120] {
            update_ideologies(&mut world, t);
        }
        let cg_guild = world.region_ideologies[&up_rid].profile.commons_vs_guild;

        world.region_tenure.insert(up_rid, LandTenure::Commons);
        for t in [144u64, 168, 192, 216] {
            update_ideologies(&mut world, t);
        }
        let cg_commons = world.region_ideologies[&up_rid].profile.commons_vs_guild;
        assert!(
            cg_guild > cg_commons + 10,
            "expected region_tenure to persist across 24-tick drift cycles (GuildCharter={cg_guild} vs Commons={cg_commons})"
        );
    }

    #[test]
    fn organic_frontier_militia_cannot_siege_capital_or_seize_seams() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v271_militia_guard", 93101, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let attacker_id = sovereigns[0];
        let defender_id = sovereigns[1];
        let att_cap = engine.world.graph.actor_capital_region(attacker_id).unwrap();
        let def_cap = engine.world.graph.actor_capital_region(defender_id).unwrap();
        let def_anchor = engine
            .world
            .worldmap
            .settlement_anchor(def_cap)
            .cloned()
            .expect("defender capital anchor");

        // Place a rival-claimed seam right at defender's capital
        let test_seam_id = engine
            .world
            .worldmap
            .seams
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            + 1;
        engine.world.worldmap.seams.push(ResourceSeam {
            id: test_seam_id,
            name: "Protected Iron Seam".into(),
            kind: DEPOSIT_IRON_ORE,
            x: def_anchor.x,
            y: def_anchor.y,
            tiles: 4,
            richness_total: 1200,
            nearest_region: Some(def_cap),
            claimed_by_actor: Some(defender_id),
            claimed_region: Some(def_cap),
            deep_prospects: 0,
        });

        let members: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == att_cap)
            .take(4)
            .map(|p| p.id)
            .collect();
        assert_eq!(members.len(), 4);

        engine.world.levies.push(CitizenLevy {
            id: 777,
            name: "Ashmark Frontier Militia #777".into(),
            actor_id: attacker_id,
            home_region_id: att_cap,
            target_region_id: def_cap,
            x: def_anchor.x as f32,
            y: def_anchor.y as f32,
            route_tiles: vec![(def_anchor.x, def_anchor.y)],
            route_idx: 0,
            member_person_ids: members,
            former_workplaces: Vec::new(),
            gear_tier: GearTier::Improvised,
            gear_label: GearTier::Improvised.label().to_string(),
            gear_units_crafted: 0,
            supply_rations: 90,
            morale: 80,
            strength_score: 40,
            status: LevyStatus::HoldingChokepoint,
            chokepoint_tile: None,
            created_tick: 0,
        });

        engine.step_n(15);

        assert_eq!(
            engine
                .world
                .graph
                .region_controller
                .get(&def_cap)
                .copied()
                .flatten(),
            Some(defender_id),
            "organic Frontier Militia must NEVER conquer a sovereign capital"
        );
        assert!(
            engine.world.active_sieges.is_empty(),
            "organic Frontier Militia must NEVER register in active_sieges"
        );
        let seam = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == test_seam_id)
            .expect("test seam exists");
        assert_eq!(
            seam.claimed_by_actor,
            Some(defender_id),
            "organic Frontier Militia must NEVER seize a rival seam"
        );
    }

    #[test]
    fn city_capture_clears_governor_transfers_seams_updates_convoys_and_wakes_exile() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v271_capture_clean", 93102, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let attacker_id = sovereigns[0];
        let defender_id = sovereigns[1];
        let att_cap = engine.world.graph.actor_capital_region(attacker_id).unwrap();
        let def_cap = engine.world.graph.actor_capital_region(defender_id).unwrap();

        // Strip defender down to single last city so capture triggers Exile
        for rid in engine.world.graph.actor_regions(defender_id) {
            if rid != def_cap {
                engine.world.graph.region_controller.insert(rid, None);
                if let Some(reg) = engine.world.graph.regions.get(&rid) {
                    for sid in reg.site_ids.clone() {
                        engine.world.graph.site_controller.insert(sid, None);
                    }
                }
                if let Some(sa) = engine
                    .world
                    .worldmap
                    .settlements
                    .iter_mut()
                    .find(|s| s.region_id == rid)
                {
                    sa.controller_actor = None;
                }
            }
        }

        // Ensure defender has a Governor assigned at def_cap
        let gov_id = engine.world.graph.alloc_id();
        engine.world.graph.characters.insert(
            gov_id,
            Character {
                id: gov_id,
                name: "Old Warden".into(),
                home_actor_id: defender_id,
                estate_id: None,
                office: OfficeKind::Governor,
                location_region_id: def_cap,
                alive: true,
                loyalty: 0.7,
                greed: 0.2,
                ambition: 0.3,
                self_preservation: 0.4,
                honor: 0.6,
                audit_fear: 0.1,
                plotting_coup: false,
                secret_food_stash: 0,
                secret_coin_stash: 0.0,
                memories: Vec::new(),
                person_id: None,
            },
        );
        engine
            .world
            .graph
            .office_assignment
            .insert((def_cap, OfficeKind::Governor), gov_id);

        let def_anchor = engine
            .world
            .worldmap
            .settlement_anchor(def_cap)
            .cloned()
            .expect("defender capital anchor");

        // Add a defender seam within 24 tiles of def_cap
        let local_seam_id = engine
            .world
            .worldmap
            .seams
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            + 1;
        engine.world.worldmap.seams.push(ResourceSeam {
            id: local_seam_id,
            name: "Capital Coal Seam".into(),
            kind: DEPOSIT_COAL_SEAM,
            x: def_anchor.x.saturating_add(4),
            y: def_anchor.y,
            tiles: 4,
            richness_total: 1000,
            nearest_region: Some(def_cap),
            claimed_by_actor: Some(defender_id),
            claimed_region: Some(def_cap),
            deep_prospects: 0,
        });

        // Raise an attacking levy targeting def_cap
        let mut raise_p = BTreeMap::new();
        raise_p.insert("region".into(), FieldValue::Entity(att_cap));
        raise_p.insert("target".into(), FieldValue::Entity(def_cap));
        raise_p.insert("count".into(), FieldValue::Int(8));
        engine.submit_order(attacker_id, "raise_levy", raise_p);
        engine.step_n(1);

        let levy_idx = engine
            .world
            .levies
            .iter()
            .position(|l| l.actor_id == attacker_id && l.status != LevyStatus::Demobilized)
            .expect("attacking levy raised");
        {
            let lv = &mut engine.world.levies[levy_idx];
            lv.x = def_anchor.x as f32;
            lv.y = def_anchor.y as f32;
            lv.route_tiles = vec![(def_anchor.x, def_anchor.y)];
            lv.route_idx = 0;
            lv.status = LevyStatus::HoldingChokepoint;
            lv.supply_rations = 90;
        }

        // Step 5 ticks -> siege should be active and visible in world.active_sieges
        engine.step_n(5);
        assert!(
            engine
                .world
                .active_sieges
                .iter()
                .any(|s| s.region_id == def_cap && s.attacker_actor_id == attacker_id && s.ticks > 0),
            "expected active siege tracked in world.active_sieges mid-siege"
        );

        // Add an in-flight trade convoy heading to def_cap (long route at attacker capital so it stays in-flight past capture)
        let att_anchor = engine
            .world
            .worldmap
            .settlement_anchor(att_cap)
            .cloned()
            .expect("attacker capital anchor");
        let convoy_id = 9901u32;
        engine.world.trade_convoys.push(TradeConvoy {
            id: convoy_id,
            origin_region_id: att_cap,
            dest_region_id: def_cap,
            seller_actor_id: attacker_id,
            buyer_actor_id: defender_id,
            commodity: CommodityKind::Timber,
            qty: 10,
            unit_price: 2.0,
            tariff_paid: 0.0,
            mode: SupplyMode::PackBearers,
            x: att_anchor.x as f32,
            y: att_anchor.y as f32,
            route_tiles: vec![(att_anchor.x, att_anchor.y); 40],
            route_idx: 0,
            is_state_caravan: false,
            intercepted: false,
            is_bullion_settlement: false,
        });

        // Finish the siege
        engine.step_n(12);

        assert_eq!(
            engine
                .world
                .graph
                .region_controller
                .get(&def_cap)
                .copied()
                .flatten(),
            Some(attacker_id),
            "def_cap should be captured by attacker"
        );
        assert!(
            !engine
                .world
                .graph
                .office_assignment
                .contains_key(&(def_cap, OfficeKind::Governor)),
            "old Governor assignment must be cleared on city capture"
        );
        let seam = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == local_seam_id)
            .expect("local seam exists");
        assert_eq!(
            seam.claimed_by_actor,
            Some(attacker_id),
            "defender's local seam must transfer to conqueror on city capture"
        );
        let convoy = engine
            .world
            .trade_convoys
            .iter()
            .find(|c| c.id == convoy_id)
            .expect("in-flight convoy should still exist");
        assert_eq!(
            convoy.buyer_actor_id, attacker_id,
            "in-flight convoy bound for captured city must re-target buyer_actor_id to conqueror"
        );

        // Newly exiled defender must receive High sovereign_exiled alert and exactly ONE city_captured alert
        let def_ledger = engine
            .world
            .ledgers
            .get(&defender_id)
            .expect("exiled defender ledger");
        assert!(
            def_ledger
                .pending_alerts
                .iter()
                .any(|a| a.tag == "sovereign_exiled" && a.severity == AlertSeverity::High),
            "exiled defender must receive High sovereign_exiled WakeAlert"
        );
        let def_cap_alerts = def_ledger
            .pending_alerts
            .iter()
            .filter(|a| a.tag == "city_captured")
            .count();
        assert_eq!(
            def_cap_alerts, 1,
            "city_captured WakeAlert must be deduplicated (got {def_cap_alerts})"
        );
        let att_cap_alerts = engine
            .world
            .ledgers
            .get(&attacker_id)
            .map(|l| {
                l.pending_alerts
                    .iter()
                    .filter(|a| a.tag == "city_captured")
                    .count()
            })
            .unwrap_or(0);
        assert_eq!(
            att_cap_alerts, 1,
            "attacker city_captured WakeAlert must be deduplicated (got {att_cap_alerts})"
        );
    }
}
