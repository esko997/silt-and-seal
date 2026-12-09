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

#[inline]
fn dist_sq(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x1 - x2;
    let dy = y1 - y2;
    dx * dx + dy * dy
}

fn ensure_currency(world: &mut WorldState, actor_id: ActorId) -> &mut CurrencyState {
    world
        .currencies
        .entry(actor_id)
        .or_insert_with(|| CurrencyState::new(actor_id, format!("C{}", actor_id.0)))
}

fn target_buffer_for(c: CommodityKind) -> f64 {
    match c {
        CommodityKind::Grain
        | CommodityKind::Bread
        | CommodityKind::Timber
        | CommodityKind::Coal => 28.0,
        CommodityKind::IronOre
        | CommodityKind::IronIngot
        | CommodityKind::CopperOre
        | CommodityKind::CopperWire
        | CommodityKind::CrudeOil
        | CommodityKind::Tools => 18.0,
        CommodityKind::SalvageAlloy | CommodityKind::RefinedFuel => 12.0,
        _ => 20.0,
    }
}

/// Flow-sensitive target inventory buffer scaling with regional population and active
/// workplace/household demand per cycle so booming cities bid up inputs before hitting 0 stock.
fn dynamic_target_buffer(
    c: CommodityKind,
    pop_count: u32,
    supply_per_cycle: u32,
    demand_per_cycle: u32,
) -> f64 {
    let base_buf = target_buffer_for(c);
    let pop_mult = (0.85 + (pop_count as f64) / 140.0).clamp(0.85, 2.00);
    let net_flow_dem = (demand_per_cycle as f64) * 2.8 - (supply_per_cycle as f64) * 0.45;
    let flow_buf = (base_buf * pop_mult).max(base_buf * 0.75 + net_flow_dem.max(0.0));
    flow_buf.clamp(base_buf * 0.75, base_buf * 4.0)
}

fn actor_has_bullion_metal(world: &WorldState, aid: ActorId) -> bool {
    world.graph.actor_regions(aid).into_iter().any(|brid| {
        world
            .region_inventories
            .get(&brid)
            .map(|inv| {
                inv.get(CommodityKind::SalvageAlloy) >= 6
                    || inv.get(CommodityKind::CopperWire) >= 6
                    || inv.get(CommodityKind::IronIngot) >= 6
            })
            .unwrap_or(false)
    })
}

fn convoy_qty_bounds_for_mode(mode: SupplyMode) -> (u32, u32) {
    match mode {
        SupplyMode::PackBearers => (4, 16),
        SupplyMode::FreightCarts => (6, 28),
        SupplyMode::SteamConvoy => (8, 48),
        SupplyMode::CombustionTruck => (10, 72),
    }
}

fn seasonal_demand_multiplier(season: Season, c: CommodityKind) -> f64 {
    match (season, c) {
        (
            Season::StaticCold,
            CommodityKind::Coal | CommodityKind::Timber | CommodityKind::RefinedFuel,
        ) => 1.35,
        (Season::Dry, CommodityKind::Grain | CommodityKind::Bread) => 1.25,
        (Season::SporeRains, CommodityKind::HerbalTonic | CommodityKind::Salt) => 1.25,
        _ => 1.0,
    }
}

fn transport_cost_for_mode(mode: SupplyMode) -> f64 {
    match mode {
        SupplyMode::PackBearers => 0.45,
        SupplyMode::FreightCarts => 0.24,
        SupplyMode::SteamConvoy => 0.14,
        SupplyMode::CombustionTruck => 0.08,
    }
}

fn bullion_unit_value(c: CommodityKind) -> f64 {
    c.mint_coins_per_unit().unwrap_or_else(|| c.base_price())
}

fn find_bullion_route_pair(
    world: &WorldState,
    debtor: ActorId,
    creditor: ActorId,
    metal: CommodityKind,
    min_stock: u32,
    require_corridor: bool,
) -> Option<(RegionId, RegionId, u32)> {
    let debtor_regions = world.graph.actor_regions(debtor);
    let creditor_regions = world.graph.actor_regions(creditor);
    if debtor_regions.is_empty() || creditor_regions.is_empty() {
        return None;
    }

    let mut corridor_pairs: BTreeSet<(RegionId, RegionId)> = BTreeSet::new();
    for &(a, b) in &world.built_corridors {
        if a != b {
            corridor_pairs.insert((a, b));
            corridor_pairs.insert((b, a));
        }
    }
    for corr in &world.worldmap.corridors {
        if corr.from_region != corr.to_region {
            corridor_pairs.insert((corr.from_region, corr.to_region));
            corridor_pairs.insert((corr.to_region, corr.from_region));
        }
    }

    // Prefer a direct corridor between debtor's best-stocked region and a creditor region
    let mut best_corr: Option<(u32, RegionId, RegionId)> = None;
    for &from_rid in &debtor_regions {
        let stock = world
            .region_inventories
            .get(&from_rid)
            .map(|inv| inv.get(metal))
            .unwrap_or(0);
        if stock < min_stock {
            continue;
        }
        for &to_rid in &creditor_regions {
            if !corridor_pairs.contains(&(from_rid, to_rid)) {
                continue;
            }
            let better = match best_corr {
                None => true,
                Some((bs, bf, bt)) => {
                    stock > bs || (stock == bs && (from_rid, to_rid) < (bf, bt))
                }
            };
            if better {
                best_corr = Some((stock, from_rid, to_rid));
            }
        }
    }
    if let Some((stock, from_rid, to_rid)) = best_corr {
        return Some((from_rid, to_rid, stock));
    }

    if require_corridor {
        return None;
    }

    // Fallback for explicit settle_clearing: best-stocked debtor region to creditor capital
    let mut best_from: Option<(u32, RegionId)> = None;
    for &from_rid in &debtor_regions {
        let stock = world
            .region_inventories
            .get(&from_rid)
            .map(|inv| inv.get(metal))
            .unwrap_or(0);
        if stock < min_stock {
            continue;
        }
        let better = match best_from {
            None => true,
            Some((bs, bf)) => stock > bs || (stock == bs && from_rid < bf),
        };
        if better {
            best_from = Some((stock, from_rid));
        }
    }
    let (stock, from_rid) = best_from?;
    let to_rid = world
        .graph
        .actor_capital_region(creditor)
        .filter(|r| creditor_regions.contains(r))
        .unwrap_or(creditor_regions[0]);
    Some((from_rid, to_rid, stock))
}

/// Determine the fastest transport mode unlocked by a region's active tech blueprints.
pub fn best_supply_mode(world: &WorldState, rid: RegionId) -> SupplyMode {
    let owner = world.graph.region_controller.get(&rid).copied().flatten();
    let active_names: BTreeSet<&str> = world
        .workplaces
        .iter()
        .filter(|wp| wp.region_id == rid)
        .filter_map(|wp| wp.active_tech_name.as_deref())
        .collect();

    let mut domains = BTreeSet::new();
    for bp in &world.tech_blueprints {
        let local = bp.origin_region_id == rid || active_names.contains(bp.name.as_str());
        let known = owner
            .map(|aid| bp.origin_actor_id == Some(aid) || bp.known_by_actors.contains(&aid))
            .unwrap_or(false);
        if local || known {
            domains.insert(bp.domain);
        }
    }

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

fn settlement_coords(world: &WorldState, rid: RegionId) -> (u16, u16) {
    world
        .worldmap
        .settlement_anchor(rid)
        .map(|a| (a.x, a.y))
        .unwrap_or((128, 128))
}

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

fn append_corridor_hop(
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
        let mut pts = corr.tiles.clone();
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

fn build_convoy_route(world: &WorldState, from_rid: RegionId, to_rid: RegionId) -> Vec<(u16, u16)> {
    let start_pos = settlement_coords(world, from_rid);
    if from_rid == to_rid {
        return vec![start_pos];
    }

    let mut route = Vec::new();
    let has_direct = world.worldmap.corridors.iter().any(|c| {
        (c.from_region == from_rid && c.to_region == to_rid)
            || (c.from_region == to_rid && c.to_region == from_rid)
    });
    if has_direct {
        append_corridor_hop(world, from_rid, to_rid, &mut route);
        if !route.is_empty() {
            return route;
        }
    }

    if let Some(hops) = world.graph.shortest_path(from_rid, to_rid) {
        if !hops.is_empty() {
            let mut prev = from_rid;
            for next in hops {
                append_corridor_hop(world, prev, next, &mut route);
                prev = next;
            }
            if !route.is_empty() {
                return route;
            }
        }
    }

    append_corridor_hop(world, from_rid, to_rid, &mut route);
    if route.is_empty() {
        route.push(start_pos);
    }
    route
}

fn canonical_pair_key(a: ActorId, b: ActorId) -> (ActorId, ActorId, String) {
    if a <= b {
        (a, b, format!("{}:{}", a.0, b.0))
    } else {
        (b, a, format!("{}:{}", b.0, a.0))
    }
}

fn actor_net_trade_balance(world: &WorldState, aid: ActorId) -> f64 {
    let mut net = 0.0;
    for rec in world.clearing_houses.values() {
        // Cumulative trade flow (`gross_a_to_b - gross_b_to_a`) drives BoP FX smoothly
        // while unsettled clearing arrears (`net_balance_a`) add extra pressure until cleared.
        let trade_flow_a = rec.gross_a_to_b - rec.gross_b_to_a;
        let combined_a = trade_flow_a + rec.net_balance_a * 0.50;
        if rec.actor_a == aid {
            net += combined_a;
        } else if rec.actor_b == aid {
            net -= combined_a;
        }
    }
    net
}

/// Reduce unsettled clearing arrear (`net_balance_a`) in the direction `debtor` owes `creditor`
/// without flipping sign past zero, preventing double-debiting between loans and clearing house.
fn reduce_clearing_arrear(
    world: &mut WorldState,
    debtor: ActorId,
    creditor: ActorId,
    amount: f64,
    tick: u64,
) {
    if amount <= 0.0 {
        return;
    }
    let (_actor_a, _actor_b, pair_key) = canonical_pair_key(debtor, creditor);
    if let Some(rec) = world.clearing_houses.get_mut(&pair_key) {
        if rec.actor_a == creditor && rec.net_balance_a > 0.0 {
            rec.net_balance_a = round2((rec.net_balance_a - amount).max(0.0));
            rec.last_settlement_tick = tick;
        } else if rec.actor_b == creditor && rec.net_balance_a < 0.0 {
            rec.net_balance_a = round2((rec.net_balance_a + amount).min(0.0));
            rec.last_settlement_tick = tick;
        }
    }
}

/// Dynamic circulating coin = sovereign treasury + alive citizens' pocket savings + exchange reserves across owned regions.
fn actor_circulating_coin(world: &WorldState, aid: ActorId) -> f64 {
    let treasury = world
        .currencies
        .get(&aid)
        .map(|c| c.treasury_coin.max(0.0))
        .unwrap_or(0.0);
    let owned: BTreeSet<RegionId> = world.graph.actor_regions(aid).into_iter().collect();
    if owned.is_empty() {
        return round2(treasury);
    }
    let citizen_savings: f64 = world
        .people
        .iter()
        .filter(|p| p.alive && owned.contains(&p.region_id))
        .map(|p| p.coin_savings.max(0.0))
        .sum();
    let exchange_reserves: f64 = world
        .exchange_houses
        .iter()
        .filter(|(rid, _)| owned.contains(rid))
        .map(|(_, h)| h.reserve_coin.max(0.0))
        .sum();
    round2(treasury + citizen_savings + exchange_reserves)
}

fn compute_bop_fx_with_supply(
    curr: &CurrencyState,
    circulating_opt: Option<f64>,
    net_bal: f64,
) -> f64 {
    let base_supply = curr.money_supply.max(600.0);
    let effective_supply = match circulating_opt {
        Some(circ) => {
            let ratio = (circ.max(0.0) / base_supply).sqrt();
            base_supply * (0.85 + 0.15 * ratio)
        }
        None => base_supply,
    };
    let raw_ratio = curr.salvage_reserves / (effective_supply / 20.0).max(1.0);
    // Concave marginal backing above 1.0 prevents repeated minting from saturating FX at ceiling
    // while keeping dilution linear below parity.
    let eff_ratio = if raw_ratio <= 1.0 {
        raw_ratio
    } else {
        1.0 + (raw_ratio - 1.0).powf(0.65) * 0.65
    };
    let backing = eff_ratio * curr.purity;
    let bop_shift = ((net_bal / (1800.0 + net_bal.abs() * 0.75)) * 0.60).clamp(-0.45, 0.65);
    let bop_factor = 1.0 + bop_shift;
    round2((backing * bop_factor).clamp(0.10, 3.50))
}

#[cfg_attr(not(test), allow(dead_code))]
fn compute_bop_fx(curr: &CurrencyState, net_bal: f64) -> f64 {
    compute_bop_fx_with_supply(curr, None, net_bal)
}

#[cfg_attr(not(test), allow(dead_code))]
fn compute_monetary_inflation(curr: &CurrencyState) -> f64 {
    let liquidity_ratio = curr.treasury_coin.max(0.0) / curr.money_supply.max(600.0);
    round2(((liquidity_ratio - 0.50).max(0.0) * 0.35).clamp(0.0, 1.20))
}

/// Real CPI basket inflation across staple/present commodities (`stock > 0 || supply_per_cycle > 0`,
/// using the cheapest available food staple across Bread/Grain/Livestock) blended with dynamic
/// circulating coin overhang normalized for normal household working capital, so isolated corners
/// with abundant Grain or 1 unit of Tools never report fake +114% hyperinflation.
fn compute_actor_inflation(world: &WorldState, aid: ActorId) -> f64 {
    let Some(curr) = world.currencies.get(&aid) else {
        return 0.0;
    };
    let owned = world.graph.actor_regions(aid);
    let owned_set: BTreeSet<RegionId> = owned.iter().copied().collect();
    let owned_pop = world
        .people
        .iter()
        .filter(|p| p.alive && owned_set.contains(&p.region_id))
        .count();
    let circulating = actor_circulating_coin(world, aid);
    let expected_money = curr.money_supply.max(600.0) + (owned_pop as f64) * 18.0;
    let liquidity_ratio = circulating / expected_money.max(600.0);
    let monetary_inf = ((liquidity_ratio - 0.85).max(0.0) * 0.40).clamp(0.0, 1.00);

    const NON_FOOD_CPI: [(CommodityKind, f64); 3] = [
        (CommodityKind::Timber, 0.20),
        (CommodityKind::Coal, 0.25),
        (CommodityKind::Tools, 0.20),
    ];
    const FOOD_STAPLES: [CommodityKind; 3] = [
        CommodityKind::Bread,
        CommodityKind::Grain,
        CommodityKind::Livestock,
    ];

    let mut cpi_sum = 0.0;
    let mut cpi_regions = 0u32;
    for rid in owned {
        if let Some(mkt) = world.commodity_markets.get(&rid) {
            let has_imports = world
                .region_inventories
                .get(&rid)
                .map(|inv| inv.imported_total > 0)
                .unwrap_or(false);
            let mut weighted_rel = 0.0;
            let mut weight_sum = 0.0;

            // Food component (0.35 weight): households substitute to the cheapest available staple
            let mut best_food_rel: Option<f64> = None;
            for c in FOOD_STAPLES {
                if let Some(q) = mkt.get(&c) {
                    let present = q.stock > 0
                        || q.supply_per_cycle > 0
                        || (c == CommodityKind::Bread && has_imports);
                    if present {
                        let rel = (q.spot_price / c.base_price()).clamp(0.40, 3.50);
                        best_food_rel = Some(best_food_rel.map_or(rel, |cur| cur.min(rel)));
                    }
                }
            }
            if let Some(food_rel) = best_food_rel {
                weighted_rel += 0.35 * food_rel;
                weight_sum += 0.35;
            }

            for (c, w) in NON_FOOD_CPI {
                if let Some(q) = mkt.get(&c) {
                    if q.stock > 0 || q.supply_per_cycle > 0 {
                        let rel = (q.spot_price / c.base_price()).clamp(0.40, 3.50);
                        weighted_rel += w * rel;
                        weight_sum += w;
                    }
                }
            }
            if weight_sum > 0.0 {
                let basket = weighted_rel / weight_sum;
                cpi_sum += basket - 1.0;
                cpi_regions += 1;
            }
        }
    }

    if cpi_regions > 0 {
        let cpi_inf = (cpi_sum / (cpi_regions as f64)).clamp(-0.35, 1.50);
        round2((cpi_inf * 0.55 + monetary_inf * 0.45).clamp(-0.35, 1.80))
    } else {
        round2(monetary_inf)
    }
}

fn refresh_monetary_inflation(world: &mut WorldState) {
    let aids: Vec<ActorId> = world.currencies.keys().copied().collect();
    for aid in aids {
        let inf = compute_actor_inflation(world, aid);
        if let Some(curr) = world.currencies.get_mut(&aid) {
            curr.inflation_rate = inf;
        }
    }
}

/// Strictly conserved coin distributor for empire upkeep / civic dividends into alive citizens'
/// `coin_savings` (capped at 500.0). Returns the exact amount absorbed so unabsorbed overflow is
/// never deducted from `treasury_coin`.
fn distribute_upkeep_to_citizens(
    people: &mut [Person],
    recipient_indices: &[usize],
    pool: f64,
) -> f64 {
    let mut remaining_cents = (pool.max(0.0) * 100.0).round() as i64;
    if remaining_cents <= 0 || recipient_indices.is_empty() {
        return 0.0;
    }

    const CAP_CENTS: i64 = 50_000;
    let mut eligible_count: i64 = 0;
    for &pi in recipient_indices {
        if let Some(p) = people.get(pi) {
            if p.alive {
                let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                if cur_cents < CAP_CENTS {
                    eligible_count += 1;
                }
            }
        }
    }
    if eligible_count == 0 {
        return 0.0;
    }

    let equal_share = remaining_cents / eligible_count;
    let mut absorbed_cents: i64 = 0;

    if equal_share > 0 {
        for &pi in recipient_indices {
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
            let pay = equal_share.min(remaining_cents).min(room_cents);
            if pay > 0 {
                p.coin_savings = round2(((cur_cents + pay) as f64) / 100.0);
                remaining_cents -= pay;
                absorbed_cents += pay;
            }
        }
    }

    if remaining_cents > 0 {
        for &pi in recipient_indices {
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

/// Conserved scaling empire upkeep & civic hoard dividend (every 24 ticks in closed-loop worlds).
/// Every coin deducted from `treasury_coin` is paid directly into alive citizens' `coin_savings`
/// across the sovereign's owned regions (any overflow above the 500.0 pocket cap stays in treasury).
fn apply_conserved_empire_upkeep(world: &mut WorldState) {
    if world.region_inventories.is_empty() {
        return;
    }

    let sovereigns: Vec<ActorId> = world
        .graph
        .actors
        .iter()
        .filter(|(_, act)| act.active && act.actor_kind == ActorKind::Sovereign)
        .map(|(&aid, _)| aid)
        .collect();

    for aid in sovereigns {
        let owned_regions = world.graph.actor_regions(aid);
        if owned_regions.is_empty() {
            continue;
        }
        let Some(owner_treasury) = world.currencies.get(&aid).map(|c| c.treasury_coin.max(0.0))
        else {
            continue;
        };

        let has_tax = owned_regions
            .iter()
            .any(|rid| world.region_taxes.get(rid).copied().unwrap_or(0.15) > 0.0);
        if !has_tax && owner_treasury <= 600.0 {
            continue;
        }

        // Preserve a modest 150-coin emergency operating buffer so upkeep never bleeds lean states to 0
        let payable = (owner_treasury - 150.0).max(0.0);
        if payable <= 0.0 {
            continue;
        }

        let owned_set: BTreeSet<RegionId> = owned_regions.iter().copied().collect();
        let extra_cities = owned_regions.len().saturating_sub(1) as f64;
        let extra_claims = world
            .land_claims
            .iter()
            .filter(|lc| lc.actor_id == aid)
            .count()
            .saturating_sub(1) as f64;
        let active_grids = owned_regions
            .iter()
            .filter(|rid| {
                world
                    .power_grids
                    .get(rid)
                    .map(|g| g.generated_watts > 0)
                    .unwrap_or(false)
            })
            .count() as f64;

        let mut unique_corridors: BTreeSet<(RegionId, RegionId)> = BTreeSet::new();
        for &(a, b) in &world.built_corridors {
            if a != b && (owned_set.contains(&a) || owned_set.contains(&b)) {
                unique_corridors.insert((a.min(b), a.max(b)));
            }
        }
        let corridor_upkeep = (unique_corridors.len() as f64) * 2.0;

        let hoard_dividend = if owner_treasury > 2500.0 {
            round2((owner_treasury - 2500.0) * 0.015)
        } else {
            0.0
        };

        let total_upkeep = round2(
            extra_cities * 10.0
                + extra_claims * 5.0
                + active_grids * 4.0
                + corridor_upkeep
                + hoard_dividend,
        );
        let actual_target = round2(total_upkeep.min(payable));
        if actual_target <= 0.0 {
            continue;
        }

        let mut recipients: Vec<(u32, usize)> = world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && owned_set.contains(&p.region_id))
            .map(|(pi, p)| (p.id, pi))
            .collect();
        recipients.sort_by_key(|&(pid, _)| pid);
        let recipient_indices: Vec<usize> = recipients.into_iter().map(|(_, pi)| pi).collect();

        let absorbed =
            distribute_upkeep_to_citizens(&mut world.people, &recipient_indices, actual_target);
        if absorbed > 0.0 {
            if let Some(curr) = world.currencies.get_mut(&aid) {
                curr.treasury_coin = round2((curr.treasury_coin - absorbed).max(0.0));
            }
        }
    }
}

/// Phase 3/4.1 fiscal calibration: conserved Wealth/Estate Tithe + Low-Treasury Civic Hearth Levy
/// (every 24 ticks in closed-loop worlds). Collects 1.8% per 24t on alive citizens' `coin_savings`
/// above 90.0 (capped at 3.50 coin/citizen/cycle, scaled by regional tax rate relative to 15%), plus
/// a gentle 0.6% hearth levy on savings above 30.0 (capped at 0.50/citizen) whenever a sovereign's
/// treasury dips below 250.0 coin. Every cent is conserved strictly between `coin_savings` and `treasury_coin`.
fn apply_conserved_wealth_tithe(world: &mut WorldState) {
    if world.region_inventories.is_empty() {
        return;
    }

    const THRESHOLD_CENTS: i64 = 9_000; // 90.00 coin estate threshold
    const MAX_TITHE_CENTS: i64 = 350; // 3.50 coin / citizen / 24-tick cycle
    const HEARTH_THRESHOLD_CENTS: i64 = 3_000; // 30.00 coin hearth floor
    const MAX_HEARTH_CENTS: i64 = 50; // 0.50 coin / citizen when treasury < 250.0

    let mut collected_cents: BTreeMap<ActorId, i64> = BTreeMap::new();
    for p in &mut world.people {
        if !p.alive || p.coin_savings <= 30.0 {
            continue;
        }
        let Some(owner) = world
            .graph
            .region_controller
            .get(&p.region_id)
            .copied()
            .flatten()
        else {
            continue;
        };
        let is_active_sovereign = world
            .graph
            .actors
            .get(&owner)
            .map(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .unwrap_or(false);
        if !is_active_sovereign {
            continue;
        }
        let Some(owner_treas) = world.currencies.get(&owner).map(|c| c.treasury_coin) else {
            continue;
        };

        let tax_rate = world
            .region_taxes
            .get(&p.region_id)
            .copied()
            .unwrap_or(0.15)
            .clamp(0.0, 0.50);
        if tax_rate <= 0.0 {
            continue;
        }

        let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
        let tax_scale = (tax_rate / 0.15).clamp(0.0, 2.5);
        let mut total_levy_cents: i64 = 0;

        if cur_cents > THRESHOLD_CENTS {
            let excess_coin = ((cur_cents - THRESHOLD_CENTS) as f64) / 100.0;
            let raw_tithe_cents = (excess_coin * 0.018 * tax_scale * 100.0).floor() as i64;
            total_levy_cents += raw_tithe_cents
                .clamp(0, MAX_TITHE_CENTS)
                .min(cur_cents - THRESHOLD_CENTS);
        }

        let rem_cents = cur_cents - total_levy_cents;
        if owner_treas < 250.0 && rem_cents > HEARTH_THRESHOLD_CENTS {
            let hearth_excess = ((rem_cents - HEARTH_THRESHOLD_CENTS) as f64) / 100.0;
            let raw_hearth_cents = (hearth_excess * 0.006 * tax_scale * 100.0).floor() as i64;
            total_levy_cents += raw_hearth_cents
                .clamp(0, MAX_HEARTH_CENTS)
                .min(rem_cents - HEARTH_THRESHOLD_CENTS);
        }

        if total_levy_cents > 0 {
            p.coin_savings = round2(((cur_cents - total_levy_cents) as f64) / 100.0);
            *collected_cents.entry(owner).or_insert(0) += total_levy_cents;
        }
    }

    for (aid, cents) in collected_cents {
        if cents <= 0 {
            continue;
        }
        if let Some(curr) = world.currencies.get_mut(&aid) {
            let cur_t_cents = (curr.treasury_coin.max(0.0) * 100.0).round() as i64;
            curr.treasury_coin = round2(((cur_t_cents + cents) as f64) / 100.0);
        }
    }
}

/// Phase 4 (A4): Strictly conserved AB-SFC Chartered Houses of Exchange & Guild Working Capital.
/// Every coin moved between sovereign treasuries, citizen `coin_savings`, and `exchange_houses.reserve_coin`
/// is accounted in exact integer cents so `total_world_coin` is conserved cent-for-cent.
fn step_exchange_houses(world: &mut WorldState, bus: &mut EventBus, tick: u64) {
    // 1. Count living citizens per region for organic charter eligibility
    let mut alive_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
    for p in &world.people {
        if p.alive {
            *alive_by_region.entry(p.region_id).or_insert(0) += 1;
        }
    }

    // 2. Organic founding: owned region with >= 180 living citizens, treasury >= 120.0, no ExchangeHouse
    const CHARTER_SEED_CENTS: i64 = 4_000; // 40.00 coin
    let all_rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
    for rid in all_rids {
        if world.exchange_houses.contains_key(&rid) {
            continue;
        }
        if alive_by_region.get(&rid).copied().unwrap_or(0) < 180 {
            continue;
        }
        let Some(owner) = world
            .graph
            .region_controller
            .get(&rid)
            .copied()
            .flatten()
        else {
            continue;
        };
        let is_active_sovereign = world
            .graph
            .actors
            .get(&owner)
            .map(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .unwrap_or(false);
        if !is_active_sovereign {
            continue;
        }
        let can_fund = world
            .currencies
            .get(&owner)
            .map(|c| (c.treasury_coin.max(0.0) * 100.0).round() as i64 >= 18_000)
            .unwrap_or(false);
        if !can_fund {
            continue;
        }
        if let Some(curr) = world.currencies.get_mut(&owner) {
            let cur_t_cents = (curr.treasury_coin.max(0.0) * 100.0).round() as i64;
            if cur_t_cents < CHARTER_SEED_CENTS {
                continue;
            }
            curr.treasury_coin = round2(((cur_t_cents - CHARTER_SEED_CENTS) as f64) / 100.0);
        }
        world.exchange_houses.insert(
            rid,
            ExchangeHouse {
                region_id: rid,
                owner_actor: owner,
                founded_tick: tick,
                reserve_coin: 40.0,
                deposits_coin: 0.0,
                loans_outstanding: 0.0,
                interest_rate: 0.04,
                run_active: false,
                last_run_tick: 0,
            },
        );
        let rname = world
            .graph
            .regions
            .get(&rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| rid.to_string());
        bus.emit(
            tick,
            "trade_v2",
            EventKind::CitizenMilestone,
            rid,
            vec![owner],
            serde_json::json!({
                "kind": "exchange_house_chartered",
                "region_id": rid,
                "owner_actor": owner,
                "seed_coin": 40.0,
                "summary": format!("Chartered House of Exchange opened in {rname} with 40.00 conserved reserve coin"),
            }),
            ChronicleTier::Notable,
        );
    }

    // 3. Sync house ownership after any regional conquest and tick each ExchangeHouse
    let house_rids: Vec<RegionId> = world.exchange_houses.keys().copied().collect();
    for rid in house_rids {
        if let Some(new_owner) = world.graph.region_controller.get(&rid).copied().flatten() {
            if let Some(h) = world.exchange_houses.get_mut(&rid) {
                h.owner_actor = new_owner;
            }
        }
        let Some(house_snap) = world.exchange_houses.get(&rid).cloned() else {
            continue;
        };
        let owner = house_snap.owner_actor;
        let purity = world
            .currencies
            .get(&owner)
            .map(|c| c.purity)
            .unwrap_or(1.0);
        let psi = world
            .cliodynamics
            .get(&owner)
            .map(|c| c.political_stress_index)
            .unwrap_or(0.0);

        let low_reserve_ratio = house_snap.deposits_coin > 40.0
            && (house_snap.reserve_coin / house_snap.deposits_coin) < 0.28;
        let run_triggered = purity < 0.78 || low_reserve_ratio || psi >= 75.0;

        if run_triggered {
            let was_active = house_snap.run_active;
            let reserve_cents = (house_snap.reserve_coin.max(0.0) * 100.0).round() as i64;
            let mut returned_cents: i64 = 0;

            if reserve_cents > 0 {
                // Collect local living citizens sorted deterministically by person ID
                let mut locals: Vec<(u32, usize, i64)> = world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && p.region_id == rid)
                    .map(|(idx, p)| {
                        let w = ((p.coin_savings.max(1.0)) * 100.0).round() as i64;
                        (p.id, idx, w.max(1))
                    })
                    .collect();
                locals.sort_by_key(|&(pid, _, _)| pid);

                if !locals.is_empty() {
                    let total_w: i128 = locals.iter().map(|&(_, _, w)| w as i128).sum();
                    let mut allocated: i64 = 0;
                    let mut shares: Vec<(usize, i64)> = Vec::with_capacity(locals.len());
                    for &(_, idx, w) in &locals {
                        let sh = ((reserve_cents as i128 * w as i128) / total_w.max(1)) as i64;
                        shares.push((idx, sh));
                        allocated += sh;
                    }
                    let mut rem = reserve_cents - allocated;
                    for entry in &mut shares {
                        if rem <= 0 {
                            break;
                        }
                        entry.1 += 1;
                        rem -= 1;
                    }
                    for (idx, sh) in shares {
                        if sh > 0 {
                            let cur_c = (world.people[idx].coin_savings.max(0.0) * 100.0).round()
                                as i64;
                            world.people[idx].coin_savings =
                                round2(((cur_c + sh) as f64) / 100.0);
                            returned_cents += sh;
                        }
                    }
                } else if let Some(curr) = world.currencies.get_mut(&owner) {
                    let cur_t = (curr.treasury_coin.max(0.0) * 100.0).round() as i64;
                    curr.treasury_coin = round2(((cur_t + reserve_cents) as f64) / 100.0);
                    returned_cents = reserve_cents;
                }
            }

            if let Some(h) = world.exchange_houses.get_mut(&rid) {
                h.run_active = true;
                h.last_run_tick = tick;
                let prev_res = (h.reserve_coin.max(0.0) * 100.0).round() as i64;
                let prev_dep = (h.deposits_coin.max(0.0) * 100.0).round() as i64;
                h.reserve_coin = round2(((prev_res - returned_cents).max(0) as f64) / 100.0);
                h.deposits_coin = round2(((prev_dep - returned_cents).max(0) as f64) / 100.0);
            }

            if !was_active || returned_cents > 0 {
                let rname = world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());
                let returned_coin = round2((returned_cents as f64) / 100.0);
                bus.emit(
                    tick,
                    "trade_v2",
                    EventKind::CurrencyDebased,
                    rid,
                    vec![owner],
                    serde_json::json!({
                        "kind": "bank_run",
                        "region_id": rid,
                        "owner_actor": owner,
                        "purity": round2(purity),
                        "psi": round2(psi),
                        "returned_coin": returned_coin,
                        "summary": format!(
                            "Bank run struck Exchange House in {rname}! Returned {returned_coin:.2} conserved coin to depositors (purity={purity:.2}, PSI={psi:.1})"
                        ),
                    }),
                    ChronicleTier::Notable,
                );
            }
            continue;
        }

        // Recovery check when a prior bank run has calmed down for 48+ ticks
        if house_snap.run_active {
            if purity >= 0.85
                && psi < 60.0
                && tick.saturating_sub(house_snap.last_run_tick) >= 48
            {
                if let Some(h) = world.exchange_houses.get_mut(&rid) {
                    h.run_active = false;
                }
            } else {
                continue;
            }
        }

        // 4. Conserved citizen deposits: citizens with coin_savings > 260.0 deposit 10% of surplus (cap 12.0)
        const DEP_THRESH_CENTS: i64 = 26_000;
        const DEP_CAP_CENTS: i64 = 1_200;
        let mut deposited_cents: i64 = 0;
        for p in &mut world.people {
            if !p.alive || p.region_id != rid || p.coin_savings <= 260.0 {
                continue;
            }
            let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
            if cur_cents <= DEP_THRESH_CENTS {
                continue;
            }
            let surplus = cur_cents - DEP_THRESH_CENTS;
            let dep = ((surplus as f64 * 0.10).floor() as i64)
                .clamp(0, DEP_CAP_CENTS)
                .min(surplus);
            if dep > 0 {
                p.coin_savings = round2(((cur_cents - dep) as f64) / 100.0);
                deposited_cents += dep;
            }
        }
        if deposited_cents > 0 {
            if let Some(h) = world.exchange_houses.get_mut(&rid) {
                let prev_res = (h.reserve_coin.max(0.0) * 100.0).round() as i64;
                let prev_dep = (h.deposits_coin.max(0.0) * 100.0).round() as i64;
                h.reserve_coin = round2(((prev_res + deposited_cents) as f64) / 100.0);
                h.deposits_coin = round2(((prev_dep + deposited_cents) as f64) / 100.0);
            }
        }

        // 5. Conserved working-capital credit advance / repayment with sovereign treasury
        if !world.currencies.contains_key(&owner) {
            continue;
        }
        let treasury_cents = (world.currencies[&owner].treasury_coin.max(0.0) * 100.0).round() as i64;
        let (res_cents, loans_cents, rate) = match world.exchange_houses.get(&rid) {
            Some(h) => (
                (h.reserve_coin.max(0.0) * 100.0).round() as i64,
                (h.loans_outstanding.max(0.0) * 100.0).round() as i64,
                h.interest_rate.clamp(0.0, 0.25),
            ),
            None => continue,
        };

        if treasury_cents >= 1_000 && treasury_cents < 4_500 && res_cents > 3_000 {
            let excess = res_cents - 3_000;
            let adv_cents = ((excess as f64 * 0.25).floor() as i64)
                .clamp(0, 2_500)
                .min(excess);
            if adv_cents > 0 {
                if let Some(h) = world.exchange_houses.get_mut(&rid) {
                    h.reserve_coin = round2(((res_cents - adv_cents) as f64) / 100.0);
                    h.loans_outstanding = round2(((loans_cents + adv_cents) as f64) / 100.0);
                }
                if let Some(curr) = world.currencies.get_mut(&owner) {
                    curr.treasury_coin = round2(((treasury_cents + adv_cents) as f64) / 100.0);
                }
            }
        } else if treasury_cents > 14_000 && loans_cents > 0 {
            let principal_cents = loans_cents.min(1_500);
            let interest_cents = ((principal_cents as f64) * rate).round() as i64;
            let avail_above_floor = (treasury_cents - 14_000).max(0);
            let total_pay_cents = (principal_cents + interest_cents).min(avail_above_floor);
            let actual_principal_cents = principal_cents.min(total_pay_cents);
            if total_pay_cents > 0 {
                if let Some(curr) = world.currencies.get_mut(&owner) {
                    curr.treasury_coin =
                        round2(((treasury_cents - total_pay_cents).max(0) as f64) / 100.0);
                }
                if let Some(h) = world.exchange_houses.get_mut(&rid) {
                    h.reserve_coin = round2(((res_cents + total_pay_cents) as f64) / 100.0);
                    h.loans_outstanding =
                        round2(((loans_cents - actual_principal_cents).max(0) as f64) / 100.0);
                }
            }
        }
    }
}

fn spot_price_for(world: &WorldState, rid: RegionId, c: CommodityKind) -> f64 {
    world
        .commodity_markets
        .get(&rid)
        .and_then(|m| m.get(&c))
        .map(|q| q.spot_price)
        .unwrap_or_else(|| round2(c.base_price()))
}

pub fn refresh_commodity_markets(world: &mut WorldState) {
    let season = world.season();
    let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
    if region_ids.is_empty() {
        return;
    }

    // Aggregate active futures open interest per (region, commodity)
    let mut open_interest: BTreeMap<(RegionId, CommodityKind), (i64, i64)> = BTreeMap::new();
    for fc in &world.futures_contracts {
        if fc.settled {
            continue;
        }
        let entry = open_interest
            .entry((fc.region_id, fc.commodity))
            .or_insert((0, 0));
        if fc.is_long {
            entry.0 += fc.qty as i64;
        } else {
            entry.1 += fc.qty as i64;
        }
    }

    // Estimate per-region workplace supply and demand per 12-tick cycle
    let mut supply_map: BTreeMap<(RegionId, CommodityKind), u32> = BTreeMap::new();
    let mut demand_map: BTreeMap<(RegionId, CommodityKind), u32> = BTreeMap::new();
    for wp in &world.workplaces {
        if wp.worker_ids.is_empty() {
            continue;
        }
        let rate = wp.output_per_shift.max(2);
        if let Some(out_c) = CommodityKind::parse(&wp.output_item) {
            let e = supply_map.entry((wp.region_id, out_c)).or_insert(0);
            *e = e.saturating_add(rate);
        }
        if let Some(in_str) = wp.input_item.as_deref() {
            if let Some(in_c) = CommodityKind::parse(in_str) {
                let e = demand_map.entry((wp.region_id, in_c)).or_insert(0);
                *e = e.saturating_add(rate);
            }
        }
    }

    for &rid in &region_ids {
        let prev_quotes = world
            .commodity_markets
            .get(&rid)
            .cloned()
            .unwrap_or_default();
        let inv = world
            .region_inventories
            .get(&rid)
            .cloned()
            .unwrap_or_default();

        let mut pop_count = 0u32;
        let mut local_savings = 0.0f64;
        for p in &world.people {
            if p.alive && p.region_id == rid {
                pop_count += 1;
                local_savings += p.coin_savings.max(0.0);
            }
        }
        let baseline_food_dem = (pop_count / 18).clamp(2, 32);
        let bread_stock = inv.get(CommodityKind::Bread);

        // Hume Price-Specie-Flow: domestic monetary price level rises smoothly with owner's
        // liquid treasury + local household savings so cash-rich nations become expensive
        // exporters & lucrative import markets.
        let price_level = match world
            .graph
            .region_controller
            .get(&rid)
            .copied()
            .flatten()
            .and_then(|aid| world.currencies.get(&aid))
            .map(|c| c.treasury_coin.max(0.0) + local_savings * 0.30)
        {
            Some(owner_liquidity) => {
                (0.65 + 0.35 * (owner_liquidity / 800.0).sqrt()).clamp(0.60, 3.00)
            }
            None => 1.0,
        };

        let mut next_quotes: BTreeMap<CommodityKind, CommodityQuote> = BTreeMap::new();
        for &c in CommodityKind::all() {
            let stock = inv.get(c);
            let supply_per_cycle = supply_map.get(&(rid, c)).copied().unwrap_or(0);
            let mut demand_per_cycle = demand_map.get(&(rid, c)).copied().unwrap_or(0);
            if c == CommodityKind::Bread {
                demand_per_cycle = demand_per_cycle.saturating_add(baseline_food_dem);
            } else if c == CommodityKind::Grain {
                if bread_stock < 15 {
                    let fallback = ((baseline_food_dem as f64) * 0.35).round().max(1.0) as u32;
                    demand_per_cycle = demand_per_cycle.saturating_add(fallback);
                }
            } else if c.is_fuel() && season == Season::StaticCold {
                demand_per_cycle = demand_per_cycle.saturating_add(4);
            }

            let target_buf =
                dynamic_target_buffer(c, pop_count, supply_per_cycle, demand_per_cycle);
            let seasonal = seasonal_demand_multiplier(season, c);
            let (long_qty, short_qty) = open_interest.get(&(rid, c)).copied().unwrap_or((0, 0));
            let net_oi = (long_qty - short_qty) as f64;
            let spec_mult = 1.0 + (net_oi / 120.0).clamp(-0.15, 0.15);

            let base = c.base_price();
            let raw_spot = base
                * seasonal
                * spec_mult
                * price_level
                * (target_buf / (stock.max(1) as f64)).powf(0.62);
            let spot = round2(raw_spot.clamp(base * 0.25, base * 14.0));
            let bid = round2(spot * 0.96);
            let ask = round2(spot * 1.04);

            let prev_spot = prev_quotes
                .get(&c)
                .map(|q| q.spot_price)
                .unwrap_or(spot);
            let trend = if prev_spot > 0.0 {
                round2(((spot - prev_spot) / prev_spot) * 100.0)
            } else {
                0.0
            };

            next_quotes.insert(
                c,
                CommodityQuote {
                    commodity: c,
                    stock,
                    spot_price: spot,
                    bid_price: bid,
                    ask_price: ask,
                    supply_per_cycle,
                    demand_per_cycle,
                    price_trend_pct: trend,
                },
            );
        }

        world.commodity_markets.insert(rid, next_quotes);
    }
}

fn default_futures_escrow() -> f64 {
    500.0
}

/// Silt & Seal v2.2 Trade, Metal-Backed Minting, Balance-of-Payments FX,
/// Bilateral Clearing Houses, Autonomous Merchant Convoys & Commodity Futures module.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeV2Module {
    #[serde(default)]
    pub next_convoy_id: u32,
    #[serde(default)]
    pub next_future_id: u32,
    #[serde(default)]
    pub next_credit_id: u32,
    /// Conserved merchant/clearing escrow pool backing sovereign commodity futures settlement.
    #[serde(default = "default_futures_escrow")]
    pub futures_escrow_coin: f64,
    /// Upfront 25% collateral margin held inside `futures_escrow_coin` per open sovereign futures contract ID.
    #[serde(default)]
    pub futures_margins: BTreeMap<u32, f64>,
    /// Persisted decaying FX confidence shock from reserve currency crashes (decays 20% per 24t).
    #[serde(default)]
    pub reserve_shock_fx: BTreeMap<ActorId, f64>,
}

impl Default for TradeV2Module {
    fn default() -> Self {
        Self::new()
    }
}

impl TradeV2Module {
    pub fn new() -> Self {
        Self {
            next_convoy_id: 1,
            next_future_id: 1,
            next_credit_id: 1,
            futures_escrow_coin: default_futures_escrow(),
            futures_margins: BTreeMap::new(),
            reserve_shock_fx: BTreeMap::new(),
        }
    }

    fn refresh_bop_fx_rates(&mut self, world: &mut WorldState) {
        let tick = world.tick;
        let actor_ids: Vec<ActorId> = world.graph.actors.keys().copied().collect();
        let defaulted_debtors: BTreeSet<ActorId> = world
            .bilateral_credits
            .iter()
            .filter(|cl| cl.defaulted)
            .map(|cl| cl.debtor_actor_id)
            .collect();
        let current_reserve = world.reserve_currency_actor;

        for aid in actor_ids {
            let net_bal = actor_net_trade_balance(world, aid);
            let circulating = actor_circulating_coin(world, aid);
            let inflation = compute_actor_inflation(world, aid);
            let shock = self.reserve_shock_fx.get(&aid).copied().unwrap_or(0.0);
            let curr = ensure_currency(world, aid);
            curr.salvage_reserves = round2(curr.salvage_reserves.clamp(5.0, 25_000.0));
            let mut fx = compute_bop_fx_with_supply(curr, Some(circulating), net_bal);
            if curr.credit_frozen_until > tick {
                fx = round2((fx * 0.60).clamp(0.10, 3.50));
            }
            if defaulted_debtors.contains(&aid) {
                // Reserve currency hegemony cushions default FX shock (-10% vs -20%)
                let default_mult = if current_reserve == Some(aid) { 0.90 } else { 0.80 };
                fx = round2((fx * default_mult).clamp(0.10, 3.50));
            }
            if shock < 0.0 {
                fx = round2((fx + shock).clamp(0.10, 3.50));
            }
            curr.fx_vs_salvage = fx;
            curr.inflation_rate = inflation;
        }

        // Decay existing reserve-crash confidence shocks smoothly across 24-tick cycles
        // instead of wiping them on the next FX refresh.
        let mut next_shocks: BTreeMap<ActorId, f64> = BTreeMap::new();
        for (&aid, &shock) in &self.reserve_shock_fx {
            let decayed = round2(shock * 0.80);
            if decayed.abs() >= 0.01 {
                next_shocks.insert(aid, decayed);
            }
        }
        self.reserve_shock_fx = next_shocks;

        // Reserve Currency Hegemony: detect crash/contagion on previous issuer & crown strongest reserve currency
        let prev_reserve = world.reserve_currency_actor;
        let mut reserve_crashed = false;
        if let Some(prev_aid) = prev_reserve {
            let prev_fx = world
                .currencies
                .get(&prev_aid)
                .map(|c| c.fx_vs_salvage)
                .unwrap_or(0.0);
            let prev_active = world
                .graph
                .actors
                .get(&prev_aid)
                .map(|a| a.active && a.actor_kind == ActorKind::Sovereign)
                .unwrap_or(false);
            if !prev_active || prev_fx < 0.90 {
                reserve_crashed = true;
                // Record decaying confidence shock on crashed issuer and its known/clearing partners
                let issuer_shock = self.reserve_shock_fx.entry(prev_aid).or_insert(0.0);
                *issuer_shock = round2((*issuer_shock - 0.12).clamp(-0.35, 0.0));
                if let Some(curr) = world.currencies.get_mut(&prev_aid) {
                    curr.fx_vs_salvage = round2((curr.fx_vs_salvage - 0.12).clamp(0.10, 3.50));
                }

                let partners: Vec<ActorId> = world
                    .graph
                    .actors
                    .iter()
                    .filter(|(aid, act)| {
                        let aid = **aid;
                        aid != prev_aid
                            && act.active
                            && (world.actor_knows_actor(prev_aid, aid)
                                || world.clearing_houses.values().any(|ch| {
                                    (ch.actor_a == prev_aid && ch.actor_b == aid)
                                        || (ch.actor_b == prev_aid && ch.actor_a == aid)
                                }))
                    })
                    .map(|(&aid, _)| aid)
                    .collect();
                for paid in partners {
                    let partner_shock = self.reserve_shock_fx.entry(paid).or_insert(0.0);
                    *partner_shock = round2((*partner_shock - 0.08).clamp(-0.35, 0.0));
                    if let Some(curr) = world.currencies.get_mut(&paid) {
                        curr.fx_vs_salvage = round2((curr.fx_vs_salvage - 0.08).clamp(0.10, 3.50));
                    }
                }
                world.reserve_currency_actor = None;
            }
        }

        let mut best_reserve: Option<(f64, ActorId)> = None;
        for (&aid, act) in &world.graph.actors {
            if !act.active || act.actor_kind != ActorKind::Sovereign {
                continue;
            }
            if let Some(curr) = world.currencies.get(&aid) {
                if curr.fx_vs_salvage >= 1.25 && curr.purity >= 0.90 {
                    // Reward strong backing & penalize elevated CPI/monetary inflation
                    let inflation_factor = 1.0 / (1.0 + curr.inflation_rate.max(0.0) * 0.80);
                    let score = curr.fx_vs_salvage
                        * curr.purity
                        * (1.0 + curr.salvage_reserves / 2000.0)
                        * inflation_factor;
                    let is_better = match best_reserve {
                        None => true,
                        Some((bs, ba)) => score > bs || ((score - bs).abs() < 1e-9 && aid < ba),
                    };
                    if is_better {
                        best_reserve = Some((score, aid));
                    }
                }
            }
        }
        if let Some((_, best_aid)) = best_reserve {
            world.reserve_currency_actor = Some(best_aid);
        } else if reserve_crashed {
            world.reserve_currency_actor = None;
        }

        let fx_snapshot: BTreeMap<ActorId, f64> = world
            .currencies
            .iter()
            .map(|(&aid, c)| (aid, c.fx_vs_salvage.max(0.10)))
            .collect();

        for rec in world.clearing_houses.values_mut() {
            let fx_a = fx_snapshot.get(&rec.actor_a).copied().unwrap_or(1.0);
            let fx_b = fx_snapshot.get(&rec.actor_b).copied().unwrap_or(1.0);
            rec.fx_a_per_b = round2((fx_a / fx_b).clamp(0.03, 35.0));
        }
    }

    fn alloc_credit_id(&mut self, world: &WorldState) -> u32 {
        let existing_max = world
            .bilateral_credits
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0);
        if self.next_credit_id <= existing_max {
            self.next_credit_id = existing_max.saturating_add(1);
        }
        if self.next_credit_id == 0 {
            self.next_credit_id = 1;
        }
        let id = self.next_credit_id;
        self.next_credit_id = self.next_credit_id.saturating_add(1);
        id
    }

    fn alloc_convoy_id(&mut self, world: &WorldState) -> u32 {
        let existing_max = world.trade_convoys.iter().map(|c| c.id).max().unwrap_or(0);
        if self.next_convoy_id <= existing_max {
            self.next_convoy_id = existing_max.saturating_add(1);
        }
        if self.next_convoy_id == 0 {
            self.next_convoy_id = 1;
        }
        let id = self.next_convoy_id;
        self.next_convoy_id = self.next_convoy_id.saturating_add(1);
        id
    }

    fn alloc_future_id(&mut self, world: &WorldState) -> u32 {
        let existing_max = world
            .futures_contracts
            .iter()
            .map(|f| f.id)
            .max()
            .unwrap_or(0);
        if self.next_future_id <= existing_max {
            self.next_future_id = existing_max.saturating_add(1);
        }
        if self.next_future_id == 0 {
            self.next_future_id = 1;
        }
        let id = self.next_future_id;
        self.next_future_id = self.next_future_id.saturating_add(1);
        id
    }

    fn dispatch_autonomous_convoys(&mut self, world: &mut WorldState, bus: &mut EventBus) {
        let convoy_cap = (world.graph.regions.len() * 3).clamp(18, 48);
        if world.trade_convoys.len() >= convoy_cap {
            return;
        }

        // Collect all connected directed settlement pairs from built_corridors and worldmap.corridors
        let mut pairs: BTreeSet<(RegionId, RegionId)> = BTreeSet::new();
        for &(a, b) in &world.built_corridors {
            if a != b {
                pairs.insert((a, b));
                pairs.insert((b, a));
            }
        }
        for corr in &world.worldmap.corridors {
            if corr.from_region != corr.to_region {
                pairs.insert((corr.from_region, corr.to_region));
                pairs.insert((corr.to_region, corr.from_region));
            }
        }
        if pairs.is_empty() {
            return;
        }
        let pair_vec: Vec<(RegionId, RegionId)> = pairs.into_iter().collect();
        let start_idx = ((world.tick / 12) as usize) % pair_vec.len();
        let reserve_actor = world.reserve_currency_actor;

        for offset in 0..pair_vec.len() {
            if world.trade_convoys.len() >= convoy_cap {
                break;
            }
            let (orig, dest) = pair_vec[(start_idx + offset) % pair_vec.len()];
            let Some(seller) = world.graph.region_controller.get(&orig).copied().flatten() else {
                continue;
            };
            let Some(buyer) = world.graph.region_controller.get(&dest).copied().flatten() else {
                continue;
            };
            if seller != buyer && !world.actor_knows_actor(seller, buyer) {
                continue;
            }
            let reserve_bonus =
                if reserve_actor == Some(buyer) || reserve_actor == Some(seller) {
                    1.10
                } else {
                    1.0
                };
            let (buyer_treasury, credit_room, clearing_offset_room, bullion_overdraft_room) =
                if seller != buyer {
                    let (treas, reserves) = world
                        .currencies
                        .get(&buyer)
                        .map(|c| (c.treasury_coin, c.salvage_reserves))
                        .unwrap_or((0.0, 0.0));
                    let raw_room = world
                        .bilateral_credits
                        .iter()
                        .filter(|cl| {
                            cl.creditor_actor_id == seller
                                && cl.debtor_actor_id == buyer
                                && !cl.frozen
                                && !cl.defaulted
                        })
                        .map(|cl| (cl.credit_limit - cl.principal).max(0.0))
                        .fold(0.0_f64, f64::max);
                    let room = round2(raw_room * reserve_bonus);
                    let (_, _, pair_key) = canonical_pair_key(seller, buyer);
                    let net_bal_vs_seller = world
                        .clearing_houses
                        .get(&pair_key)
                        .map(|rec| {
                            if rec.actor_a == buyer {
                                rec.net_balance_a
                            } else if rec.actor_b == buyer {
                                -rec.net_balance_a
                            } else {
                                0.0
                            }
                        })
                        .unwrap_or(0.0);
                    let clearing_room = if reserves >= 200.0 && net_bal_vs_seller > 0.0 {
                        round2(net_bal_vs_seller * reserve_bonus)
                    } else {
                        0.0
                    };
                    // Short-term clearing overdraft (up to 300.0 coin) when a solvent buyer's
                    // treasury dips below 120.0 (while still >= 25.0) AND they hold physical
                    // bullion metal in warehouse, enabling lively 60-tick bullion settlements
                    // without bypassing the insolvent-buyer (< 25 coin) gate.
                    let overdraft_room =
                        if treas >= 25.0 && treas < 120.0 && actor_has_bullion_metal(world, buyer) {
                            let existing_arrear = (-net_bal_vs_seller).max(0.0);
                            round2((300.0 - existing_arrear).max(0.0))
                        } else {
                            0.0
                        };
                    if treas < 25.0 && room <= 0.0 && clearing_room <= 0.0 && overdraft_room <= 0.0
                    {
                        continue;
                    }
                    (treas, room, clearing_room, overdraft_room)
                } else {
                    (f64::INFINITY, 0.0, 0.0, 0.0)
                };

            let mode = best_supply_mode(world, orig);
            let (min_qty, max_qty) = convoy_qty_bounds_for_mode(mode);
            let slope_surcharge = if world.worldmap.is_initialized() {
                let mw = world.worldmap.width.saturating_sub(1);
                let mh = world.worldmap.height.saturating_sub(1);
                let (ox, oy) = settlement_coords(world, orig);
                let (dx, dy) = settlement_coords(world, dest);
                let mx = ((ox as u32 + dx as u32) / 2) as u16;
                let my = ((oy as u32 + dy as u32) / 2) as u16;
                let e_orig = world.worldmap.get_elevation(ox.min(mw), oy.min(mh)) as f64;
                let e_dest = world.worldmap.get_elevation(dx.min(mw), dy.min(mh)) as f64;
                let e_mid = world.worldmap.get_elevation(mx.min(mw), my.min(mh)) as f64;
                let avg_elev = (e_orig + e_dest + e_mid) / 3.0;
                if avg_elev > 130.0 {
                    round2((avg_elev - 130.0) * 0.008)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let transport_cost = round2(transport_cost_for_mode(mode) + slope_surcharge);
            let orig_fx = world
                .currencies
                .get(&seller)
                .map(|c| c.fx_vs_salvage)
                .unwrap_or(1.0)
                .max(0.10);
            let dest_fx = world
                .currencies
                .get(&buyer)
                .map(|c| c.fx_vs_salvage)
                .unwrap_or(1.0)
                .max(0.10);

            let seller_pol = world
                .trade_policies
                .get(&seller)
                .cloned()
                .unwrap_or_default();
            let buyer_pol = world
                .trade_policies
                .get(&buyer)
                .cloned()
                .unwrap_or_default();

            let mut best: Option<(f64, CommodityKind, u32, f64, f64, bool)> = None;
            for &c in CommodityKind::all() {
                if seller != buyer
                    && (seller_pol.is_embargoed(buyer, c) || buyer_pol.is_embargoed(seller, c))
                {
                    continue;
                }
                let orig_stock = world
                    .region_inventories
                    .get(&orig)
                    .map(|inv| inv.get(c))
                    .unwrap_or(0);
                let floor = seller_pol.export_floor_for(orig, c);
                if orig_stock <= floor.saturating_add(6) {
                    continue;
                }

                let orig_ask = world
                    .commodity_markets
                    .get(&orig)
                    .and_then(|m| m.get(&c))
                    .map(|q| q.ask_price)
                    .unwrap_or_else(|| round2(c.base_price() * 1.04));
                let dest_bid = world
                    .commodity_markets
                    .get(&dest)
                    .and_then(|m| m.get(&c))
                    .map(|q| q.bid_price)
                    .unwrap_or_else(|| round2(c.base_price() * 0.96));
                let tariff = if seller != buyer {
                    buyer_pol.tariff_for(c)
                } else {
                    0.0
                };
                let is_smuggler = seller != buyer
                    && tariff > 0.15
                    && ((world.tick + orig.0 + dest.0 + c as u64) % 4 == 0);
                let effective_tariff = if is_smuggler { 0.0 } else { tariff };

                let margin = (dest_bid * (dest_fx / orig_fx))
                    - orig_ask
                    - transport_cost
                    - (dest_bid * effective_tariff);
                if margin > 0.20 {
                    let exportable = orig_stock.saturating_sub(floor);
                    let mut qty = (exportable / 3).clamp(min_qty, max_qty).min(exportable);
                    if seller != buyer && buyer_treasury < 12.0 {
                        let avail_credit =
                            credit_room + clearing_offset_room + bullion_overdraft_room;
                        let est_gross = round2(dest_bid * (qty as f64));
                        if est_gross > avail_credit {
                            let max_affordable = (avail_credit / dest_bid.max(0.25)).floor() as u32;
                            qty = qty.min(max_affordable);
                        }
                    }
                    if qty < 2 {
                        continue;
                    }
                    let better = match best {
                        None => true,
                        Some((bm, _, _, _, _, _)) => margin > bm,
                    };
                    if better {
                        best = Some((margin, c, qty, dest_bid, tariff, is_smuggler));
                    }
                }
            }

            if let Some((_, c, qty, dest_bid, tariff, is_smuggler)) = best {
                let took = world
                    .region_inventories
                    .entry(orig)
                    .or_default()
                    .try_take(c, qty);
                if !took {
                    continue;
                }
                if let Some(orig_inv) = world.region_inventories.get_mut(&orig) {
                    orig_inv.exported_total = orig_inv.exported_total.saturating_add(qty as u64);
                }
                world.global_conservation.in_transit = world
                    .global_conservation
                    .in_transit
                    .saturating_add(qty as u64);

                let route_tiles = build_convoy_route(world, orig, dest);
                let (sx, sy) = route_tiles
                    .first()
                    .copied()
                    .unwrap_or_else(|| settlement_coords(world, orig));
                let id = self.alloc_convoy_id(world);
                let tariff_paid = if is_smuggler {
                    0.0
                } else {
                    round2(dest_bid * (qty as f64) * tariff)
                };

                if is_smuggler {
                    world.smuggling_incidents = world.smuggling_incidents.saturating_add(1);
                    bus.emit(
                        world.tick,
                        "trade_v2",
                        EventKind::CitizenMilestone,
                        orig,
                        vec![dest, seller, buyer],
                        serde_json::json!({
                            "kind": "smuggling_caravan",
                            "convoy_id": id,
                            "commodity": c.code(),
                            "qty": qty,
                            "evaded_tariff_rate": tariff,
                            "summary": format!(
                                "Smuggling caravan #{} slipped {} {} from {} to {} evading {:.0}% tariff",
                                id, qty, c.label(), orig, dest, tariff * 100.0
                            ),
                        }),
                        ChronicleTier::Minor,
                    );
                }

                world.trade_convoys.push(TradeConvoy {
                    id,
                    origin_region_id: orig,
                    dest_region_id: dest,
                    seller_actor_id: seller,
                    buyer_actor_id: buyer,
                    commodity: c,
                    qty,
                    unit_price: dest_bid,
                    tariff_paid,
                    mode,
                    x: sx as f32,
                    y: sy as f32,
                    route_tiles,
                    route_idx: 0,
                    is_state_caravan: false,
                    intercepted: false,
                    is_bullion_settlement: false,
                });
            }
        }
    }

    fn step_convoys(&mut self, world: &mut WorldState, bus: &mut EventBus, tick: u64) {
        if world.trade_convoys.is_empty() {
            return;
        }

        // Snapshot active levies for interception checks
        let active_levies: Vec<(u32, ActorId, f32, f32, String)> = world
            .levies
            .iter()
            .filter(|lv| lv.status != LevyStatus::Demobilized && !lv.member_person_ids.is_empty())
            .map(|lv| (lv.id, lv.actor_id, lv.x, lv.y, lv.name.clone()))
            .collect();

        let mut remaining: Vec<TradeConvoy> = Vec::with_capacity(world.trade_convoys.len());
        let convoys = std::mem::take(&mut world.trade_convoys);

        for mut cv in convoys {
            if cv.intercepted {
                continue;
            }
            if cv.route_tiles.is_empty() {
                cv.route_tiles = build_convoy_route(world, cv.origin_region_id, cv.dest_region_id);
            }

            let last_idx = cv.route_tiles.len().saturating_sub(1);
            let prev_idx = cv.route_idx.min(last_idx);
            let corridor_tier = world
                .worldmap
                .corridors
                .iter()
                .find(|c| {
                    (c.from_region == cv.origin_region_id && c.to_region == cv.dest_region_id)
                        || (c.from_region == cv.dest_region_id
                            && c.to_region == cv.origin_region_id)
                })
                .map(|c| c.tier)
                .unwrap_or(0);
            let base_step = cv.mode.tiles_per_tick().max(1);
            let mut step = ((base_step as f64) * corridor_tier_speed_mult(corridor_tier))
                .round()
                .max(1.0) as usize;
            if step > 1 && world.worldmap.is_initialized() && prev_idx < last_idx {
                let mw = world.worldmap.width.saturating_sub(1);
                let mh = world.worldmap.height.saturating_sub(1);
                let (cx, cy) = cv.route_tiles[prev_idx];
                let cur_elev = world.worldmap.get_elevation(cx.min(mw), cy.min(mh));
                let next_tile_idx = (prev_idx + 1).min(last_idx);
                let (nx, ny) = cv.route_tiles[next_tile_idx];
                let next_elev = world.worldmap.get_elevation(nx.min(mw), ny.min(mh));
                let peek_idx = (prev_idx + step).min(last_idx);
                let (px, py) = cv.route_tiles[peek_idx];
                let peek_elev = world.worldmap.get_elevation(px.min(mw), py.min(mh));
                if next_elev.saturating_sub(cur_elev) >= 14
                    || peek_elev.saturating_sub(cur_elev) >= 14
                {
                    step = (step - 1).max(1);
                }
            }
            cv.route_idx = (prev_idx + step).min(last_idx);
            let (tx, ty) = cv.route_tiles[cv.route_idx];
            cv.x = tx as f32;
            cv.y = ty as f32;

            // Check interception by an opposing active CitizenLevy within 4.5 tiles of a cross-faction convoy
            if cv.seller_actor_id != cv.buyer_actor_id {
                let mut raider: Option<(u32, ActorId, String)> = None;
                for (lid, l_actor, lx, ly, lname) in &active_levies {
                    if *l_actor != cv.seller_actor_id
                        && dist_sq(cv.x, cv.y, *lx, *ly) <= 4.5 * 4.5
                    {
                        raider = Some((*lid, *l_actor, lname.clone()));
                        break;
                    }
                }
                if let Some((lid, l_actor, lname)) = raider {
                    cv.intercepted = true;
                    world.global_conservation.in_transit = world
                        .global_conservation
                        .in_transit
                        .saturating_sub(cv.qty as u64);
                    bus.emit(
                        tick,
                        "trade_v2",
                        EventKind::CitizenMilestone,
                        cv.origin_region_id,
                        vec![cv.dest_region_id, l_actor, cv.seller_actor_id],
                        serde_json::json!({
                            "kind": "convoy_intercepted",
                            "convoy_id": cv.id,
                            "levy_id": lid,
                            "levy_name": lname,
                            "commodity": cv.commodity.code(),
                            "qty": cv.qty,
                            "x": tx,
                            "y": ty,
                            "summary": format!(
                                "{} intercepted trade convoy #{} carrying {} {}",
                                lname, cv.id, cv.qty, cv.commodity.label()
                            ),
                        }),
                        ChronicleTier::Notable,
                    );
                    continue;
                }
            }

            // Third-party territory & bridge transit tolls (strictly conserved coin transfer)
            if cv.seller_actor_id != cv.buyer_actor_id && world.worldmap.is_initialized() {
                let mut toll_collector: Option<ActorId> = None;
                // Check any bridge crossed during this tick's step first so fast convoys never skip a bridge
                let start_check = prev_idx.saturating_add(1).min(cv.route_idx);
                for &(bx, by) in &cv.route_tiles[start_check..=cv.route_idx] {
                    if world.worldmap.get_structure(bx, by) == STRUCT_BRIDGE {
                        let owner = world.worldmap.get_owner_actor(bx, by);
                        if owner > 0 {
                            let third = EntityId(owner as u64);
                            if third != cv.seller_actor_id
                                && third != cv.buyer_actor_id
                                && world.graph.actors.contains_key(&third)
                            {
                                toll_collector = Some(third);
                                break;
                            }
                        }
                    }
                }
                if toll_collector.is_none() && cv.route_idx % 24 < step {
                    let tile_owner = world.worldmap.get_owner_actor(tx, ty);
                    if tile_owner > 0 {
                        let third = EntityId(tile_owner as u64);
                        if third != cv.seller_actor_id
                            && third != cv.buyer_actor_id
                            && world.graph.actors.contains_key(&third)
                        {
                            toll_collector = Some(third);
                        }
                    }
                }
                if let Some(third) = toll_collector {
                    let toll = round2(((cv.qty as f64) * cv.unit_price * 0.03).clamp(0.5, 8.0));
                    let buyer_avail = ensure_currency(world, cv.buyer_actor_id)
                        .treasury_coin
                        .max(0.0);
                    let paid_toll = round2(toll.min(buyer_avail));
                    if paid_toll > 0.0 {
                        {
                            let buyer_curr = ensure_currency(world, cv.buyer_actor_id);
                            buyer_curr.treasury_coin =
                                round2((buyer_curr.treasury_coin - paid_toll).max(0.0));
                        }
                        {
                            let third_curr = ensure_currency(world, third);
                            third_curr.treasury_coin =
                                round2(third_curr.treasury_coin + paid_toll);
                        }
                        let entry = world.transit_tolls_collected.entry(third).or_insert(0.0);
                        *entry = round2(*entry + paid_toll);
                    }
                }
            }

            // Check arrival at destination
            if cv.route_idx >= last_idx {
                {
                    let dest_inv = world
                        .region_inventories
                        .entry(cv.dest_region_id)
                        .or_default();
                    dest_inv.add(cv.commodity, cv.qty);
                    dest_inv.imported_total =
                        dest_inv.imported_total.saturating_add(cv.qty as u64);
                }
                world.global_conservation.in_transit = world
                    .global_conservation
                    .in_transit
                    .saturating_sub(cv.qty as u64);

                // Bullion Settlement Convoy Arrival: credit physical reserve inflow,
                // reduce unsettled clearing arrear & bilateral credit principal.
                if cv.is_bullion_settlement {
                    let settlement_val =
                        round2((cv.qty as f64) * bullion_unit_value(cv.commodity));
                    let reserve_inflow = round2(settlement_val * 0.05);
                    if reserve_inflow > 0.0 {
                        let cred_curr = ensure_currency(world, cv.buyer_actor_id);
                        cred_curr.salvage_reserves =
                            round2((cred_curr.salvage_reserves + reserve_inflow).clamp(5.0, 25_000.0));
                    }
                    let is_reserve_pair = world.reserve_currency_actor == Some(cv.seller_actor_id)
                        || world.reserve_currency_actor == Some(cv.buyer_actor_id);
                    let effective_clear = if is_reserve_pair {
                        round2(settlement_val * 1.10)
                    } else {
                        settlement_val
                    };
                    let (_actor_a, _actor_b, pair_key) =
                        canonical_pair_key(cv.seller_actor_id, cv.buyer_actor_id);
                    if let Some(rec) = world.clearing_houses.get_mut(&pair_key) {
                        // Match reduce_clearing_arrear direction: cv.seller_actor_id is the debtor
                        // shipping bullion to cv.buyer_actor_id (the creditor).
                        if rec.actor_a == cv.buyer_actor_id && rec.net_balance_a > 0.0 {
                            rec.net_balance_a =
                                round2((rec.net_balance_a - effective_clear).max(0.0));
                        } else if rec.actor_b == cv.buyer_actor_id && rec.net_balance_a < 0.0 {
                            rec.net_balance_a =
                                round2((rec.net_balance_a + effective_clear).min(0.0));
                        }
                        rec.total_shipments = rec.total_shipments.saturating_add(1);
                        rec.last_settlement_tick = tick;
                    }
                    let mut rem_credit_apply = effective_clear;
                    for cl in &mut world.bilateral_credits {
                        if rem_credit_apply <= 0.0 {
                            break;
                        }
                        if cl.creditor_actor_id == cv.buyer_actor_id
                            && cl.debtor_actor_id == cv.seller_actor_id
                            && cl.principal > 0.0
                        {
                            let cut = round2(cl.principal.min(rem_credit_apply));
                            cl.principal = round2((cl.principal - cut).max(0.0));
                            rem_credit_apply = round2((rem_credit_apply - cut).max(0.0));
                        }
                    }
                    world.bullion_settlements_total =
                        world.bullion_settlements_total.saturating_add(1);
                    bus.emit(
                        tick,
                        "trade_v2",
                        EventKind::CitizenMilestone,
                        cv.dest_region_id,
                        vec![cv.origin_region_id, cv.seller_actor_id, cv.buyer_actor_id],
                        serde_json::json!({
                            "kind": "bullion_settled",
                            "convoy_id": cv.id,
                            "debtor": cv.seller_actor_id,
                            "creditor": cv.buyer_actor_id,
                            "commodity": cv.commodity.code(),
                            "qty": cv.qty,
                            "settlement_value": settlement_val,
                            "summary": format!(
                                "Bullion convoy #{} delivered {} {} ({:.2} coin value) from {} to {} to settle clearing balance",
                                cv.id,
                                cv.qty,
                                cv.commodity.label(),
                                settlement_val,
                                cv.origin_region_id,
                                cv.dest_region_id
                            ),
                        }),
                        ChronicleTier::Notable,
                    );
                    continue;
                }

                let gross = round2((cv.qty as f64) * cv.unit_price);
                let tariff_rate = if cv.seller_actor_id != cv.buyer_actor_id {
                    world
                        .trade_policies
                        .get(&cv.buyer_actor_id)
                        .map(|p| p.tariff_for(cv.commodity))
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                let evaded_smuggler =
                    cv.tariff_paid == 0.0 && tariff_rate > 0.15 && !cv.is_state_caravan;
                let tariff = if evaded_smuggler {
                    0.0
                } else {
                    round2(gross * tariff_rate)
                };

                if cv.seller_actor_id != cv.buyer_actor_id {
                    // Strict monetary conservation: never pay the seller or customs more coin
                    // than the buyer actually has in treasury. When a cash-lean buyer (< 120.0 coin)
                    // holds physical bullion metal in warehouse, preserve a 40.0 operating cash
                    // floor and book up to 300.0 coin onto short-term clearing overdraft (`unpaid`),
                    // letting 60-tick bullion convoys settle organically without double-charging cash trades.
                    let buyer_avail = ensure_currency(world, cv.buyer_actor_id)
                        .treasury_coin
                        .max(0.0);
                    let actual_paid = if buyer_avail < 120.0
                        && actor_has_bullion_metal(world, cv.buyer_actor_id)
                    {
                        let (_, _, od_pair_key) =
                            canonical_pair_key(cv.seller_actor_id, cv.buyer_actor_id);
                        let existing_arrear = world
                            .clearing_houses
                            .get(&od_pair_key)
                            .map(|rec| {
                                if rec.actor_a == cv.seller_actor_id {
                                    rec.net_balance_a.max(0.0)
                                } else if rec.actor_b == cv.seller_actor_id {
                                    (-rec.net_balance_a).max(0.0)
                                } else {
                                    0.0
                                }
                            })
                            .unwrap_or(0.0);
                        let overdraft_room = round2((300.0 - existing_arrear).max(0.0));
                        if overdraft_room > 0.0 {
                            let cash_cap = (buyer_avail - 40.0).max(0.0);
                            let min_cash_required = (gross - overdraft_room).max(0.0);
                            round2(gross.min(cash_cap).max(min_cash_required).min(buyer_avail))
                        } else {
                            round2(gross.min(buyer_avail))
                        }
                    } else {
                        round2(gross.min(buyer_avail))
                    };
                    let actual_tariff = round2(tariff.min(actual_paid));
                    let actual_seller = round2((actual_paid - actual_tariff).max(0.0));
                    {
                        let buyer_curr = ensure_currency(world, cv.buyer_actor_id);
                        buyer_curr.treasury_coin =
                            round2((buyer_curr.treasury_coin - actual_paid).max(0.0));
                    }
                    if actual_tariff > 0.0 {
                        let customs_owner = world
                            .seized_customs
                            .get(&cv.dest_region_id)
                            .copied()
                            .unwrap_or(cv.buyer_actor_id);
                        let c_curr = ensure_currency(world, customs_owner);
                        c_curr.treasury_coin = round2(c_curr.treasury_coin + actual_tariff);
                    }
                    if actual_seller > 0.0 {
                        let seller_curr = ensure_currency(world, cv.seller_actor_id);
                        seller_curr.treasury_coin =
                            round2(seller_curr.treasury_coin + actual_seller);
                    }

                    // If buyer could not cover full gross in cash, first offset any existing
                    // clearing surplus owed by the seller (drawn down in the clearing record below),
                    // then book any remaining unpaid balance onto an active bilateral credit line.
                    let unpaid = round2((gross - actual_paid).max(0.0));
                    if unpaid > 0.0 {
                        let (_, _, pre_pair_key) =
                            canonical_pair_key(cv.seller_actor_id, cv.buyer_actor_id);
                        let buyer_clearing_surplus = world
                            .clearing_houses
                            .get(&pre_pair_key)
                            .map(|rec| {
                                if rec.actor_a == cv.buyer_actor_id {
                                    rec.net_balance_a.max(0.0)
                                } else if rec.actor_b == cv.buyer_actor_id {
                                    (-rec.net_balance_a).max(0.0)
                                } else {
                                    0.0
                                }
                            })
                            .unwrap_or(0.0);
                        let settled_via_clearing = round2(unpaid.min(buyer_clearing_surplus));
                        let remaining_unpaid = round2((unpaid - settled_via_clearing).max(0.0));
                        if remaining_unpaid > 0.0 {
                            if let Some(cl) = world.bilateral_credits.iter_mut().find(|cl| {
                                cl.creditor_actor_id == cv.seller_actor_id
                                    && cl.debtor_actor_id == cv.buyer_actor_id
                                    && !cl.frozen
                                    && !cl.defaulted
                            }) {
                                let room = (cl.credit_limit - cl.principal).max(0.0);
                                let booked = round2(remaining_unpaid.min(room));
                                if booked > 0.0 {
                                    cl.principal = round2(cl.principal + booked);
                                }
                            }
                        }
                    }

                    // Record cumulative trade flow (`gross_a_to_b` / `gross_b_to_a`) for BoP FX,
                    // while ONLY adding genuine unpaid arrears (`unpaid = gross - actual_paid`)
                    // to `net_balance_a` so cash-paid convoys never trigger double-charged bullion seizures.
                    let (actor_a, actor_b, pair_key) =
                        canonical_pair_key(cv.seller_actor_id, cv.buyer_actor_id);
                    let fx_a = world
                        .currencies
                        .get(&actor_a)
                        .map(|c| c.fx_vs_salvage)
                        .unwrap_or(1.0)
                        .max(0.10);
                    let fx_b = world
                        .currencies
                        .get(&actor_b)
                        .map(|c| c.fx_vs_salvage)
                        .unwrap_or(1.0)
                        .max(0.10);
                    let fx_a_per_b = round2((fx_a / fx_b).clamp(0.03, 35.0));
                    let (region_a, region_b) = if cv.seller_actor_id == actor_a {
                        (cv.origin_region_id, cv.dest_region_id)
                    } else {
                        (cv.dest_region_id, cv.origin_region_id)
                    };

                    let rec = world
                        .clearing_houses
                        .entry(pair_key.clone())
                        .or_insert_with(|| ClearingHouseRecord {
                            pair_key,
                            actor_a,
                            actor_b,
                            region_a,
                            region_b,
                            gross_a_to_b: 0.0,
                            gross_b_to_a: 0.0,
                            net_balance_a: 0.0,
                            fx_a_per_b,
                            total_shipments: 0,
                            total_tariffs: 0.0,
                            last_settlement_tick: tick,
                        });
                    if cv.seller_actor_id == rec.actor_a {
                        rec.gross_a_to_b = round2(rec.gross_a_to_b + gross);
                        if unpaid > 0.0 {
                            rec.net_balance_a = round2(rec.net_balance_a + unpaid);
                        }
                    } else {
                        rec.gross_b_to_a = round2(rec.gross_b_to_a + gross);
                        if unpaid > 0.0 {
                            rec.net_balance_a = round2(rec.net_balance_a - unpaid);
                        }
                    }
                    rec.fx_a_per_b = fx_a_per_b;
                    rec.total_shipments = rec.total_shipments.saturating_add(1);
                    rec.total_tariffs = round2(rec.total_tariffs + actual_tariff);
                    rec.last_settlement_tick = tick;
                }
                continue;
            }

            remaining.push(cv);
        }

        world.trade_convoys = remaining;
    }

    fn spawn_npc_speculators(&mut self, world: &mut WorldState, tick: u64) {
        let open_count = world
            .futures_contracts
            .iter()
            .filter(|f| !f.settled)
            .count();
        if open_count >= 16 {
            return;
        }

        let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        if region_ids.is_empty() {
            return;
        }

        const SPEC_COMMODITIES: [CommodityKind; 11] = [
            CommodityKind::Grain,
            CommodityKind::Bread,
            CommodityKind::Timber,
            CommodityKind::Stone,
            CommodityKind::Coal,
            CommodityKind::IronOre,
            CommodityKind::IronIngot,
            CommodityKind::CopperOre,
            CommodityKind::CrudeOil,
            CommodityKind::SalvageAlloy,
            CommodityKind::Tools,
        ];

        let next_season = Season::for_tick(tick + 30);
        let mut opened = 0usize;
        let max_to_open = (16 - open_count).min(2);
        let start = ((tick / 36) as usize) % region_ids.len();

        for offset in 0..region_ids.len() {
            if opened >= max_to_open {
                break;
            }
            let rid = region_ids[(start + offset) % region_ids.len()];
            let Some(actor_id) = world.graph.region_controller.get(&rid).copied().flatten() else {
                continue;
            };
            let inv = world.region_inventories.get(&rid);
            let mkt = world.commodity_markets.get(&rid);
            let pop_count = world
                .people
                .iter()
                .filter(|p| p.alive && p.region_id == rid)
                .count() as u32;

            // Two-sided NPC speculation:
            // 1. SHORT when regional stock > 2.0 * dynamic_target_buffer (overstocked glut).
            // 2. LONG on regional deficits (< 0.65 * target_buffer) or approaching demand seasons.
            let mut best_short: Option<(f64, CommodityKind)> = None;
            let mut best_long_deficit: Option<(f64, CommodityKind)> = None;

            for &cand in &SPEC_COMMODITIES {
                let stock = inv.map(|i| i.get(cand)).unwrap_or(0);
                let (sup, dem) = mkt
                    .and_then(|m| m.get(&cand))
                    .map(|q| (q.supply_per_cycle, q.demand_per_cycle))
                    .unwrap_or((0, 0));
                let target_buf = dynamic_target_buffer(cand, pop_count, sup, dem);
                let ratio = (stock as f64) / target_buf.max(1.0);
                if ratio > 2.0 {
                    if best_short.map(|(br, _)| ratio > br).unwrap_or(true) {
                        best_short = Some((ratio, cand));
                    }
                } else if ratio < 0.65 {
                    if best_long_deficit.map(|(br, _)| ratio < br).unwrap_or(true) {
                        best_long_deficit = Some((ratio, cand));
                    }
                }
            }

            let (c, is_long) = if let Some((_, short_c)) = best_short {
                (short_c, false)
            } else if let Some((_, deficit_c)) = best_long_deficit {
                (deficit_c, true)
            } else {
                let seasonal_c = match next_season {
                    Season::StaticCold => {
                        if offset % 2 == 0 {
                            CommodityKind::Coal
                        } else {
                            CommodityKind::Timber
                        }
                    }
                    Season::Dry => CommodityKind::Grain,
                    Season::SporeRains => CommodityKind::HerbalTonic,
                    _ => {
                        let copper_stock =
                            inv.map(|i| i.get(CommodityKind::CopperOre)).unwrap_or(20);
                        let oil_stock = inv.map(|i| i.get(CommodityKind::CrudeOil)).unwrap_or(20);
                        if copper_stock < 14 {
                            CommodityKind::CopperOre
                        } else if oil_stock < 14 {
                            CommodityKind::CrudeOil
                        } else {
                            CommodityKind::Coal
                        }
                    }
                };
                (seasonal_c, true)
            };

            let spot = spot_price_for(world, rid, c);
            let strike_price = round2(spot * if is_long { 1.02 } else { 0.98 });
            let id = self.alloc_future_id(world);
            let qty = (8 + (((tick / 36) + (offset as u64 * 3)) % 9)) as u32;

            world.futures_contracts.push(FuturesContract {
                id,
                actor_id,
                region_id: rid,
                commodity: c,
                is_long,
                qty,
                strike_price,
                created_tick: tick,
                maturity_tick: tick + 36,
                settled: false,
                settlement_pnl: 0.0,
                is_speculative_npc: true,
            });
            opened += 1;
        }
    }

    fn settle_matured_futures(&mut self, world: &mut WorldState, bus: &mut EventBus, tick: u64) {
        if world.futures_contracts.is_empty() {
            return;
        }

        let mut notable_events: Vec<(u32, ActorId, RegionId, CommodityKind, bool, u32, f64, f64, f64)> =
            Vec::new();

        for i in 0..world.futures_contracts.len() {
            let fc = &world.futures_contracts[i];
            if fc.settled || tick < fc.maturity_tick {
                continue;
            }
            let spot = spot_price_for(world, fc.region_id, fc.commodity);
            let dir = if fc.is_long { 1.0 } else { -1.0 };
            let raw_pnl = (spot - fc.strike_price) * (fc.qty as f64) * dir;
            let requested_pnl = round2(raw_pnl.clamp(-400.0, 400.0));
            let fc_id = fc.id;
            let is_npc = fc.is_speculative_npc;
            let actor_id = fc.actor_id;

            // Conserved escrow + collateral margin settlement for sovereign contracts:
            // refund upfront margin + profit from `futures_escrow_coin`, or deduct losses
            // from held margin first (returning leftover margin, or collecting excess loss
            // from treasury into `futures_escrow_coin`) so total coin is strictly conserved.
            let settled_pnl = if !is_npc {
                let margin = self.futures_margins.remove(&fc_id).unwrap_or(0.0).max(0.0);
                if requested_pnl >= 0.0 {
                    let refund_margin = round2(margin.min(self.futures_escrow_coin.max(0.0)));
                    let profit_pool = round2((self.futures_escrow_coin - refund_margin).max(0.0));
                    let profit_payout = round2(requested_pnl.min(profit_pool));
                    let total_transfer = round2(refund_margin + profit_payout);
                    if total_transfer > 0.0 {
                        self.futures_escrow_coin =
                            round2((self.futures_escrow_coin - total_transfer).max(0.0));
                        let curr = ensure_currency(world, actor_id);
                        curr.treasury_coin = round2(curr.treasury_coin + total_transfer);
                    }
                    profit_payout
                } else {
                    let loss_wanted = round2(-requested_pnl);
                    let loss_from_margin = round2(loss_wanted.min(margin));
                    let margin_refund = round2((margin - loss_from_margin).max(0.0));
                    let extra_loss_needed = round2((loss_wanted - loss_from_margin).max(0.0));
                    if margin_refund > 0.0 {
                        let actual_refund =
                            round2(margin_refund.min(self.futures_escrow_coin.max(0.0)));
                        if actual_refund > 0.0 {
                            self.futures_escrow_coin =
                                round2((self.futures_escrow_coin - actual_refund).max(0.0));
                            let curr = ensure_currency(world, actor_id);
                            curr.treasury_coin = round2(curr.treasury_coin + actual_refund);
                        }
                        -loss_from_margin
                    } else if extra_loss_needed > 0.0 {
                        let avail = ensure_currency(world, actor_id).treasury_coin.max(0.0);
                        let extra_loss = round2(extra_loss_needed.min(avail));
                        if extra_loss > 0.0 {
                            let curr = ensure_currency(world, actor_id);
                            curr.treasury_coin = round2((curr.treasury_coin - extra_loss).max(0.0));
                            self.futures_escrow_coin = round2(self.futures_escrow_coin + extra_loss);
                        }
                        -round2(loss_from_margin + extra_loss)
                    } else {
                        -loss_from_margin
                    }
                }
            } else {
                requested_pnl
            };
            world.futures_escrow_coin = self.futures_escrow_coin;

            let fc_mut = &mut world.futures_contracts[i];
            fc_mut.settled = true;
            fc_mut.settlement_pnl = settled_pnl;

            if settled_pnl.abs() >= 75.0 {
                notable_events.push((
                    fc_mut.id,
                    fc_mut.actor_id,
                    fc_mut.region_id,
                    fc_mut.commodity,
                    fc_mut.is_long,
                    fc_mut.qty,
                    fc_mut.strike_price,
                    spot,
                    settled_pnl,
                ));
            }
        }

        for (id, aid, rid, c, is_long, qty, strike, spot, pnl) in notable_events {
            let side = if is_long { "LONG" } else { "SHORT" };
            bus.emit(
                tick,
                "trade_v2",
                EventKind::CitizenMilestone,
                rid,
                vec![aid],
                serde_json::json!({
                    "kind": "futures_settled",
                    "contract_id": id,
                    "commodity": c.code(),
                    "side": side,
                    "qty": qty,
                    "strike_price": strike,
                    "spot_price": spot,
                    "pnl": pnl,
                    "summary": format!(
                        "Futures #{} ({} {} {}) settled at {:.2} vs {:.2} strike ({:+.2} coin)",
                        id, side, qty, c.label(), spot, strike, pnl
                    ),
                }),
                ChronicleTier::Notable,
            );
        }

        // Prune settled contracts beyond latest 40 while preserving all open contracts
        let settled_count = world
            .futures_contracts
            .iter()
            .filter(|f| f.settled)
            .count();
        if settled_count > 40 {
            let mut to_drop = settled_count - 40;
            world.futures_contracts.retain(|f| {
                if f.settled && to_drop > 0 {
                    to_drop -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }

    fn accrue_credit_interest_and_auto_settle(
        &mut self,
        world: &mut WorldState,
        bus: &mut EventBus,
        tick: u64,
    ) {
        let reserve_actor = world.reserve_currency_actor;

        // 1. Accrue seasonal interest (incorporating debtor CPI inflation spread & reserve discount)
        //    and enforce maturity (`tick >= cl.due_tick && cl.principal > 0.0`).
        let mut matured_indices: Vec<usize> = Vec::new();
        for idx in 0..world.bilateral_credits.len() {
            let (defaulted, principal, debtor, creditor, base_rate, credit_limit, due_tick) = {
                let cl = &world.bilateral_credits[idx];
                (
                    cl.defaulted,
                    cl.principal,
                    cl.debtor_actor_id,
                    cl.creditor_actor_id,
                    cl.interest_rate_per_season,
                    cl.credit_limit,
                    cl.due_tick,
                )
            };
            if defaulted || principal <= 0.0 {
                continue;
            }
            let debtor_inf = world
                .currencies
                .get(&debtor)
                .map(|c| c.inflation_rate)
                .unwrap_or(0.0);
            let inf_spread = (debtor_inf.max(0.0) * 0.15).clamp(0.0, 0.10);
            let reserve_mult =
                if reserve_actor == Some(creditor) || reserve_actor == Some(debtor) {
                    0.90
                } else {
                    1.0
                };
            let eff_rate = ((base_rate + inf_spread) * reserve_mult).clamp(0.01, 0.35);
            let cap = (credit_limit * 2.0).max(10_000.0);
            let interest = round2(principal * eff_rate);
            world.bilateral_credits[idx].principal = round2((principal + interest).min(cap));

            if tick >= due_tick && world.bilateral_credits[idx].principal > 0.0 {
                matured_indices.push(idx);
            }
        }

        // Auto-settle matured bilateral credit lines from debtor treasury or trigger default/freeze
        for idx in matured_indices {
            let (credit_id, creditor, debtor, principal_due, credit_limit) = {
                let cl = &world.bilateral_credits[idx];
                (
                    cl.id,
                    cl.creditor_actor_id,
                    cl.debtor_actor_id,
                    cl.principal,
                    cl.credit_limit,
                )
            };
            let debtor_treasury = ensure_currency(world, debtor).treasury_coin.max(0.0);
            let paid = round2(principal_due.min(debtor_treasury));
            if paid > 0.0 {
                {
                    let d_curr = ensure_currency(world, debtor);
                    d_curr.treasury_coin = round2((d_curr.treasury_coin - paid).max(0.0));
                }
                {
                    let c_curr = ensure_currency(world, creditor);
                    c_curr.treasury_coin = round2(c_curr.treasury_coin + paid);
                }
                reduce_clearing_arrear(world, debtor, creditor, paid, tick);
            }
            let remaining = round2((principal_due - paid).max(0.0));
            let default_threshold = if reserve_actor == Some(debtor) {
                (credit_limit * 0.10).max(1.0)
            } else {
                1.0
            };

            if remaining > default_threshold {
                world.bilateral_credits[idx].principal = remaining;
                world.bilateral_credits[idx].defaulted = true;
                world.bilateral_credits[idx].frozen = true;
                let fx_mult = if reserve_actor == Some(debtor) {
                    0.90
                } else {
                    0.80
                };
                let fx_after = {
                    let d_curr = ensure_currency(world, debtor);
                    d_curr.credit_frozen_until =
                        d_curr.credit_frozen_until.max(tick.saturating_add(96));
                    d_curr.fx_vs_salvage = round2((d_curr.fx_vs_salvage * fx_mult).max(0.10));
                    d_curr.fx_vs_salvage
                };
                bus.emit(
                    tick,
                    "trade_v2",
                    EventKind::CitizenMilestone,
                    creditor,
                    vec![debtor],
                    serde_json::json!({
                        "kind": "credit_defaulted",
                        "credit_id": credit_id,
                        "creditor": creditor,
                        "debtor": debtor,
                        "paid": paid,
                        "remaining_principal": remaining,
                        "fx_after": fx_after,
                        "summary": format!(
                            "Matured loan #{} defaulted by {} (paid {:.2}, unpaid {:.2}, credit frozen until t{})",
                            credit_id,
                            debtor,
                            paid,
                            remaining,
                            tick.saturating_add(96)
                        ),
                    }),
                    ChronicleTier::Notable,
                );
            } else {
                world.bilateral_credits[idx].principal =
                    if remaining <= 0.01 { 0.0 } else { remaining };
                world.bilateral_credits[idx].due_tick = tick.saturating_add(180);
                bus.emit(
                    tick,
                    "trade_v2",
                    EventKind::CitizenMilestone,
                    creditor,
                    vec![debtor],
                    serde_json::json!({
                        "kind": "loan_repaid",
                        "credit_id": credit_id,
                        "creditor": creditor,
                        "debtor": debtor,
                        "paid": paid,
                        "remaining_principal": world.bilateral_credits[idx].principal,
                        "summary": format!(
                            "Matured loan #{} auto-settled by {} ({:.2} coin transferred)",
                            credit_id, debtor, paid
                        ),
                    }),
                    ChronicleTier::Minor,
                );
            }
        }

        // 2. Auto-dispatch up to 2 physical bullion settlement convoys for genuine unsettled arrears
        let bullion_convoy_cap = ((world.graph.regions.len() * 3).clamp(18, 48)) + 6;
        let candidates: Vec<(ActorId, ActorId, f64)> = world
            .clearing_houses
            .values()
            .filter(|rec| rec.net_balance_a.abs() >= 150.0)
            .map(|rec| {
                if rec.net_balance_a > 0.0 {
                    (rec.actor_b, rec.actor_a, rec.net_balance_a)
                } else {
                    (rec.actor_a, rec.actor_b, -rec.net_balance_a)
                }
            })
            .collect();

        let mut dispatched = 0usize;
        const BULLION_METALS: [CommodityKind; 4] = [
            CommodityKind::SalvageAlloy,
            CommodityKind::CopperWire,
            CommodityKind::CopperOre,
            CommodityKind::IronIngot,
        ];
        for (debtor, creditor, owed) in candidates {
            if dispatched >= 2 || world.trade_convoys.len() >= bullion_convoy_cap {
                break;
            }
            if !world.actor_knows_actor(debtor, creditor) {
                continue;
            }
            let already_in_flight = world.trade_convoys.iter().any(|cv| {
                cv.is_bullion_settlement
                    && !cv.intercepted
                    && cv.seller_actor_id == debtor
                    && cv.buyer_actor_id == creditor
            });
            if already_in_flight {
                continue;
            }

            let debtor_pol = world
                .trade_policies
                .get(&debtor)
                .cloned()
                .unwrap_or_default();
            let creditor_pol = world
                .trade_policies
                .get(&creditor)
                .cloned()
                .unwrap_or_default();

            let mut chosen: Option<(CommodityKind, RegionId, RegionId, u32)> = None;
            for &metal in &BULLION_METALS {
                if debtor_pol.is_embargoed(creditor, metal)
                    || creditor_pol.is_embargoed(debtor, metal)
                {
                    continue;
                }
                if let Some((from_rid, to_rid, avail)) =
                    find_bullion_route_pair(world, debtor, creditor, metal, 4, true)
                {
                    let unit_val = bullion_unit_value(metal);
                    let needed = (owed / unit_val).ceil().max(4.0) as u32;
                    let qty = needed.clamp(4, 12).min(avail);
                    if qty >= 4 {
                        chosen = Some((metal, from_rid, to_rid, qty));
                        break;
                    }
                }
            }

            if let Some((metal, from_rid, to_rid, qty)) = chosen {
                let took = world
                    .region_inventories
                    .entry(from_rid)
                    .or_default()
                    .try_take(metal, qty);
                if !took {
                    continue;
                }
                if let Some(orig_inv) = world.region_inventories.get_mut(&from_rid) {
                    orig_inv.exported_total = orig_inv.exported_total.saturating_add(qty as u64);
                }
                world.global_conservation.in_transit = world
                    .global_conservation
                    .in_transit
                    .saturating_add(qty as u64);

                // Physical bullion outflow draws down debtor's sovereign backing reserves (floor 5.0)
                let unit_val = bullion_unit_value(metal);
                let reserve_outflow = round2((qty as f64) * unit_val * 0.05);
                if reserve_outflow > 0.0 {
                    let d_curr = ensure_currency(world, debtor);
                    d_curr.salvage_reserves =
                        round2((d_curr.salvage_reserves - reserve_outflow).max(5.0));
                }

                let mode = best_supply_mode(world, from_rid);
                let route_tiles = build_convoy_route(world, from_rid, to_rid);
                let (sx, sy) = route_tiles
                    .first()
                    .copied()
                    .unwrap_or_else(|| settlement_coords(world, from_rid));
                let id = self.alloc_convoy_id(world);
                world.trade_convoys.push(TradeConvoy {
                    id,
                    origin_region_id: from_rid,
                    dest_region_id: to_rid,
                    seller_actor_id: debtor,
                    buyer_actor_id: creditor,
                    commodity: metal,
                    qty,
                    unit_price: unit_val,
                    tariff_paid: 0.0,
                    mode,
                    x: sx as f32,
                    y: sy as f32,
                    route_tiles,
                    route_idx: 0,
                    is_state_caravan: true,
                    intercepted: false,
                    is_bullion_settlement: true,
                });
                dispatched += 1;
            }
        }
    }
}

impl SimModule for TradeV2Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "trade_v2".to_string(),
            slot: Some("trade_v2".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec!["workplaces_v2".into(), "tech_v2".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "trade.convoys".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "convoys".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "trade.volume".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "mint_coin".into(),
                    summary: "Mint physical metal-backed coin from regional warehouse stocks (region, metal, amount)".into(),
                },
                OrderVerbSpec {
                    verb: "tariff_good".into(),
                    summary: "Set sovereign import tariff rate (0.0..=1.0) for a commodity".into(),
                },
                OrderVerbSpec {
                    verb: "embargo".into(),
                    summary: "Impose or lift a trade embargo on a rival actor (target, commodity?, lift?)".into(),
                },
                OrderVerbSpec {
                    verb: "export_floor".into(),
                    summary: "Set minimum regional warehouse stock below which merchants cannot export (region, commodity, min_stock)".into(),
                },
                OrderVerbSpec {
                    verb: "ship_good".into(),
                    summary: "Dispatch a state trade caravan carrying physical goods along a corridor (from, to, commodity, qty)".into(),
                },
                OrderVerbSpec {
                    verb: "future".into(),
                    summary: "Open a speculative commodity futures contract (side, region, commodity, qty, maturity?)".into(),
                },
                OrderVerbSpec {
                    verb: "extend_credit".into(),
                    summary: "Extend or update a bilateral sovereign credit line to a known actor (debtor, limit, rate?)".into(),
                },
                OrderVerbSpec {
                    verb: "call_loan".into(),
                    summary: "Call in a bilateral sovereign loan from a debtor actor, seizing collateral on default (debtor)".into(),
                },
                OrderVerbSpec {
                    verb: "settle_clearing".into(),
                    summary: "Settle a bilateral clearing-house imbalance via physical bullion convoy or coin transfer (partner)".into(),
                },
                OrderVerbSpec {
                    verb: "charter_bank".into(),
                    summary: "Charter a House of Exchange on an owned region by transferring 40 conserved coin from treasury (region?)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        refresh_commodity_markets(ctx.world);
        ctx.world.futures_escrow_coin = self.futures_escrow_coin;
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;

        // 1. Commodity Market Price Discovery (tick 1 seed + every 12 ticks)
        if tick == 1 || (tick > 0 && tick % 12 == 0) {
            refresh_commodity_markets(ctx.world);
        }

        // 2. Conserved Empire Upkeep, Wealth Tithe, Chartered Exchange Houses & Balance-of-Payments FX refresh
        if tick > 0 && tick % 24 == 0 {
            apply_conserved_empire_upkeep(ctx.world);
            apply_conserved_wealth_tithe(ctx.world);
        }
        if tick > 0 && tick % 12 == 0 {
            step_exchange_houses(ctx.world, ctx.bus, tick);
        }
        if tick == 1 || (tick > 0 && tick % 24 == 0) {
            self.refresh_bop_fx_rates(ctx.world);
        }

        // 3. Autonomous Price-Driven Import/Export Convoys (dispatch every 12 ticks, move every tick)
        if tick > 0 && tick % 12 == 0 {
            self.dispatch_autonomous_convoys(ctx.world, ctx.bus);
        }
        self.step_convoys(ctx.world, ctx.bus, tick);

        // 4. Speculative Commodity Futures (NPC speculators every 36 ticks, settlement every tick)
        if tick > 0 && tick % 36 == 0 {
            self.spawn_npc_speculators(ctx.world, tick);
        }
        self.settle_matured_futures(ctx.world, ctx.bus, tick);

        // 5. Periodic Bilateral Credit Interest, Maturity Auto-Settlement & Bullion Clearing (every 60 ticks)
        if tick > 0 && tick % 60 == 0 {
            self.accrue_credit_interest_and_auto_settle(ctx.world, ctx.bus, tick);
        }

        // 6. Keep monetary inflation synced against treasury liquidity overhang in closed-loop worlds
        if !ctx.world.region_inventories.is_empty() {
            refresh_monetary_inflation(ctx.world);
        }

        // 7. Mirror conserved futures escrow pool onto WorldState for spectator APIs
        ctx.world.futures_escrow_coin = self.futures_escrow_coin;
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "mint_coin" => {
                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "mint_coin requires a valid 'region'".into(),
                    });
                };

                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not own target region for mint_coin".into(),
                    });
                }

                let Some(metal_str) = order.params.get("metal").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "mint_coin requires 'metal' parameter".into(),
                    });
                };
                let Some(metal) = CommodityKind::parse(metal_str) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown metal commodity '{metal_str}'"),
                    });
                };
                let Some(rate) = metal.mint_coins_per_unit() else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "{} cannot be minted into metal-backed coin",
                            metal.label()
                        ),
                    });
                };

                let raw_amount = order
                    .params
                    .get("amount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if raw_amount <= 0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "mint_coin 'amount' must be positive (1..=40)".into(),
                    });
                }
                let amount = raw_amount.clamp(1, 40) as u32;

                let took = ctx
                    .world
                    .region_inventories
                    .entry(rid)
                    .or_default()
                    .try_take(metal, amount);
                if !took {
                    return Some(OrderOutcome::Rejected {
                        reason: "Insufficient physical metal in warehouse — mine or import metal before minting coin".into(),
                    });
                }

                let coins = round2((amount as f64) * rate);
                let reserve_ratio = metal.mint_reserve_ratio().unwrap_or(0.05);
                let net_bal = actor_net_trade_balance(ctx.world, order.actor_id);
                let circulating_after =
                    round2(actor_circulating_coin(ctx.world, order.actor_id) + coins);
                let shock = self.reserve_shock_fx.get(&order.actor_id).copied().unwrap_or(0.0);
                let (purity_after, fx_after) = {
                    let curr = ensure_currency(ctx.world, order.actor_id);
                    curr.treasury_coin = round2(curr.treasury_coin + coins);
                    curr.money_supply = round2(curr.money_supply + coins);
                    curr.salvage_reserves =
                        round2((curr.salvage_reserves + coins * reserve_ratio).clamp(5.0, 25_000.0));
                    if matches!(metal, CommodityKind::SalvageAlloy | CommodityKind::CopperWire) {
                        curr.purity = (curr.purity + (amount as f64 * 0.004)).clamp(0.25, 1.0);
                    }
                    let mut fx =
                        compute_bop_fx_with_supply(curr, Some(circulating_after), net_bal);
                    if shock < 0.0 {
                        fx = round2((fx + shock).clamp(0.10, 3.50));
                    }
                    curr.fx_vs_salvage = fx;
                    (curr.purity, curr.fx_vs_salvage)
                };

                ctx.world.global_conservation.minted_metal = ctx
                    .world
                    .global_conservation
                    .minted_metal
                    .saturating_add(amount as u64);

                ctx.world.minting_ledger.push(MintingLedgerEntry {
                    tick: ctx.tick,
                    actor_id: order.actor_id,
                    region_id: rid,
                    metal,
                    metal_consumed: amount,
                    coins_minted: coins,
                    purity_after,
                    fx_after,
                });
                if ctx.world.minting_ledger.len() > 80 {
                    let excess = ctx.world.minting_ledger.len() - 80;
                    ctx.world.minting_ledger.drain(0..excess);
                }

                let note = format!(
                    "Minted {:.2} coin from {} {} in {} (purity={:.2}, fx={:.2})",
                    coins,
                    amount,
                    metal.label(),
                    rid,
                    purity_after,
                    fx_after
                );
                ctx.bus.emit(
                    ctx.tick,
                    "trade_v2",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "metal_minted",
                        "metal": metal.code(),
                        "metal_consumed": amount,
                        "coins_minted": coins,
                        "purity_after": purity_after,
                        "fx_after": fx_after,
                        "summary": note,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted { note })
            }

            "tariff_good" => {
                let Some(c_str) = order.params.get("commodity").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "tariff_good requires 'commodity'".into(),
                    });
                };
                let Some(c) = CommodityKind::parse(c_str) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown commodity '{c_str}'"),
                    });
                };
                let rate = order
                    .params
                    .get("rate")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                let rate = round2(rate);
                let pol = ctx.world.trade_policies.entry(order.actor_id).or_default();
                if rate <= 0.0 {
                    pol.tariffs.remove(&c);
                } else {
                    pol.tariffs.insert(c, rate);
                }
                Some(OrderOutcome::Accepted {
                    note: format!("Set {} import tariff to {:.0}%", c.label(), rate * 100.0),
                })
            }

            "embargo" => {
                let Some(target) = order.params.get("target").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "embargo requires 'target' actor id".into(),
                    });
                };
                if target == order.actor_id {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot embargo self".into(),
                    });
                }
                let lift = order
                    .params
                    .get("lift")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let comm_param = order
                    .params
                    .get("commodity")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase());

                let pol = ctx.world.trade_policies.entry(order.actor_id).or_default();
                let desc = match comm_param.as_deref() {
                    None | Some("") | Some("all") => {
                        if lift {
                            pol.embargo_all.remove(&target);
                            pol.embargoes.remove(&target);
                            format!("Lifted full trade embargo on {target}")
                        } else {
                            pol.embargo_all.insert(target);
                            format!("Imposed full trade embargo on {target}")
                        }
                    }
                    Some(code) => {
                        let Some(c) = CommodityKind::parse(code) else {
                            return Some(OrderOutcome::Rejected {
                                reason: format!("unknown commodity '{code}' for embargo"),
                            });
                        };
                        if lift {
                            if let Some(set) = pol.embargoes.get_mut(&target) {
                                set.remove(&c);
                                if set.is_empty() {
                                    pol.embargoes.remove(&target);
                                }
                            }
                            format!("Lifted {} embargo on {target}", c.label())
                        } else {
                            pol.embargoes.entry(target).or_default().insert(c);
                            format!("Imposed {} embargo on {target}", c.label())
                        }
                    }
                };

                ctx.bus.emit(
                    ctx.tick,
                    "trade_v2",
                    EventKind::CitizenMilestone,
                    order.actor_id,
                    vec![target],
                    serde_json::json!({
                        "kind": "trade_embargo",
                        "target": target,
                        "commodity": comm_param.unwrap_or_else(|| "all".into()),
                        "lift": lift,
                        "summary": desc,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted { note: desc })
            }

            "export_floor" => {
                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "export_floor requires a valid 'region'".into(),
                    });
                };
                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not own target region for export_floor".into(),
                    });
                }
                let Some(c_str) = order.params.get("commodity").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "export_floor requires 'commodity'".into(),
                    });
                };
                let Some(c) = CommodityKind::parse(c_str) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown commodity '{c_str}'"),
                    });
                };
                let min_stock = order
                    .params
                    .get("min_stock")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .max(0) as u32;
                let pol = ctx.world.trade_policies.entry(order.actor_id).or_default();
                if min_stock == 0 {
                    pol.export_floors.remove(&(rid, c));
                } else {
                    pol.export_floors.insert((rid, c), min_stock);
                }
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Set {} export floor in {} to {} units",
                        c.label(),
                        rid,
                        min_stock
                    ),
                })
            }

            "ship_good" => {
                let Some(to) = order.params.get("to").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "ship_good requires 'to' region".into(),
                    });
                };
                if !ctx.world.graph.regions.contains_key(&to) {
                    return Some(OrderOutcome::Rejected {
                        reason: "ship_good references an unknown region".into(),
                    });
                }
                let Some(c_str) = order.params.get("commodity").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "ship_good requires 'commodity'".into(),
                    });
                };
                let Some(c) = CommodityKind::parse(c_str) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown commodity '{c_str}'"),
                    });
                };
                let from = if let Some(explicit_from) =
                    order.params.get("from").and_then(|v| v.as_entity())
                {
                    explicit_from
                } else {
                    let owned = ctx.world.graph.actor_regions(order.actor_id);
                    let best_owned = owned
                        .iter()
                        .copied()
                        .filter(|&rid| rid != to)
                        .max_by_key(|&rid| {
                            let stock = ctx
                                .world
                                .region_inventories
                                .get(&rid)
                                .map(|inv| inv.get(c))
                                .unwrap_or(0);
                            (stock, std::cmp::Reverse(rid))
                        })
                        .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id));
                    let Some(picked) = best_owned else {
                        return Some(OrderOutcome::Rejected {
                            reason: "ship_good requires a controlled 'from' region".into(),
                        });
                    };
                    picked
                };
                if from == to {
                    return Some(OrderOutcome::Rejected {
                        reason: "ship_good 'from' and 'to' regions must differ".into(),
                    });
                }
                if !ctx.world.graph.regions.contains_key(&from) {
                    return Some(OrderOutcome::Rejected {
                        reason: "ship_good references an unknown region".into(),
                    });
                }
                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&from)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not own origin region for ship_good".into(),
                    });
                }
                if !ctx.world.actor_knows_region(order.actor_id, to) {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot ship goods to an unexplored region before scouting".into(),
                    });
                }
                let raw_qty = order
                    .params
                    .get("qty")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if raw_qty <= 0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "ship_good 'qty' must be positive (1..=120)".into(),
                    });
                }
                let qty = raw_qty.clamp(1, 120) as u32;

                let took = ctx
                    .world
                    .region_inventories
                    .entry(from)
                    .or_default()
                    .try_take(c, qty);
                if !took {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "Insufficient {} in {} warehouse for shipment of {}",
                            c.label(),
                            from,
                            qty
                        ),
                    });
                }

                if let Some(orig_inv) = ctx.world.region_inventories.get_mut(&from) {
                    orig_inv.exported_total = orig_inv.exported_total.saturating_add(qty as u64);
                }
                ctx.world.global_conservation.in_transit = ctx
                    .world
                    .global_conservation
                    .in_transit
                    .saturating_add(qty as u64);

                let buyer = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&to)
                    .copied()
                    .flatten()
                    .unwrap_or(order.actor_id);
                let mode = best_supply_mode(ctx.world, from);
                let route_tiles = build_convoy_route(ctx.world, from, to);
                let (sx, sy) = route_tiles
                    .first()
                    .copied()
                    .unwrap_or_else(|| settlement_coords(ctx.world, from));
                let unit_price = spot_price_for(ctx.world, to, c);
                let tariff_rate = if buyer != order.actor_id {
                    ctx.world
                        .trade_policies
                        .get(&buyer)
                        .map(|p| p.tariff_for(c))
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                let tariff_paid = round2(unit_price * (qty as f64) * tariff_rate);
                let id = self.alloc_convoy_id(ctx.world);

                ctx.world.trade_convoys.push(TradeConvoy {
                    id,
                    origin_region_id: from,
                    dest_region_id: to,
                    seller_actor_id: order.actor_id,
                    buyer_actor_id: buyer,
                    commodity: c,
                    qty,
                    unit_price,
                    tariff_paid,
                    mode,
                    x: sx as f32,
                    y: sy as f32,
                    route_tiles,
                    route_idx: 0,
                    is_state_caravan: true,
                    intercepted: false,
                    is_bullion_settlement: false,
                });

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Dispatched state caravan #{} carrying {} {} from {} to {} via {}",
                        id,
                        qty,
                        c.label(),
                        from,
                        to,
                        mode.label()
                    ),
                })
            }

            "future" => {
                let side_raw = order
                    .params
                    .get("side")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let is_long = match side_raw.as_str() {
                    "buy" | "long" => true,
                    "sell" | "short" => false,
                    _ => {
                        return Some(OrderOutcome::Rejected {
                            reason: "future 'side' must be buy|long or sell|short".into(),
                        });
                    }
                };

                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "future requires a valid 'region'".into(),
                    });
                };
                if !ctx.world.graph.regions.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown region {rid}"),
                    });
                }
                if !ctx.world.actor_knows_region(order.actor_id, rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot trade futures in an unexplored region".into(),
                    });
                }

                let Some(c_str) = order.params.get("commodity").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "future requires 'commodity'".into(),
                    });
                };
                let Some(c) = CommodityKind::parse(c_str) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown commodity '{c_str}'"),
                    });
                };

                let raw_qty = order
                    .params
                    .get("qty")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if raw_qty <= 0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "future 'qty' must be positive (2..=80)".into(),
                    });
                }
                let qty = raw_qty.clamp(2, 80) as u32;

                let maturity_len = order
                    .params
                    .get("maturity")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(48)
                    .clamp(18, 120) as u64;

                if !ctx.world.commodity_markets.contains_key(&rid) {
                    refresh_commodity_markets(ctx.world);
                }
                let spot = spot_price_for(ctx.world, rid, c);
                let strike_price = round2(spot * if is_long { 1.02 } else { 0.98 });
                // Require upfront 25% collateral margin + conserved 2% clearing fee (capped at 10 coin)
                // from sovereign treasury_coin so 0-coin actors cannot open free-option escrow exploits.
                let notional = round2(spot * (qty as f64));
                let margin_req = round2(notional * 0.25);
                let clearing_fee = round2((notional * 0.02).min(10.0));
                let required_upfront = round2(margin_req + clearing_fee);
                let avail = ensure_currency(ctx.world, order.actor_id)
                    .treasury_coin
                    .max(0.0);
                if avail + 1e-6 < required_upfront {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "insufficient treasury coin for 25% futures collateral margin + fee ({avail:.2} < {required_upfront:.2})"
                        ),
                    });
                }
                {
                    let curr = ensure_currency(ctx.world, order.actor_id);
                    curr.treasury_coin = round2((curr.treasury_coin - required_upfront).max(0.0));
                }
                self.futures_escrow_coin = round2(self.futures_escrow_coin + required_upfront);
                ctx.world.futures_escrow_coin = self.futures_escrow_coin;

                let id = self.alloc_future_id(ctx.world);
                self.futures_margins.insert(id, margin_req);
                let maturity_tick = ctx.tick.saturating_add(maturity_len);

                ctx.world.futures_contracts.push(FuturesContract {
                    id,
                    actor_id: order.actor_id,
                    region_id: rid,
                    commodity: c,
                    is_long,
                    qty,
                    strike_price,
                    created_tick: ctx.tick,
                    maturity_tick,
                    settled: false,
                    settlement_pnl: 0.0,
                    is_speculative_npc: false,
                });

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Opened {} futures #{} for {} {} in {} at strike {:.2} (matures t{})",
                        if is_long { "LONG" } else { "SHORT" },
                        id,
                        qty,
                        c.label(),
                        rid,
                        strike_price,
                        maturity_tick
                    ),
                })
            }

            "extend_credit" => {
                let Some(debtor) = order.params.get("debtor").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "extend_credit requires 'debtor' actor id".into(),
                    });
                };
                if debtor == order.actor_id {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot extend bilateral credit to self".into(),
                    });
                }
                if !ctx.world.actor_knows_actor(order.actor_id, debtor) {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot extend credit to an uncontacted actor".into(),
                    });
                }
                let debtor_active = ctx
                    .world
                    .graph
                    .actors
                    .get(&debtor)
                    .map(|a| a.active)
                    .unwrap_or(false);
                if !debtor_active {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot extend credit to an inactive actor".into(),
                    });
                }
                let Some(raw_limit) = order.params.get("limit").and_then(|v| v.as_f64()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "extend_credit requires 'limit' parameter".into(),
                    });
                };
                let limit = round2(raw_limit.clamp(50.0, 5000.0));
                let default_rate = {
                    let (debtor_inf, debtor_purity) = ctx
                        .world
                        .currencies
                        .get(&debtor)
                        .map(|c| (c.inflation_rate, c.purity))
                        .unwrap_or((0.0, 1.0));
                    let reserve_disc = if ctx.world.reserve_currency_actor == Some(order.actor_id)
                        || ctx.world.reserve_currency_actor == Some(debtor)
                    {
                        0.02
                    } else {
                        0.0
                    };
                    (0.06 + debtor_inf.max(0.0) * 0.25 + (1.0 - debtor_purity) * 0.10 - reserve_disc)
                        .clamp(0.02, 0.25)
                };
                let rate = round2(
                    order
                        .params
                        .get("rate")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(default_rate)
                        .clamp(0.02, 0.25),
                );
                let due_tick = ctx.tick.saturating_add(180);

                let credit_id = if let Some(existing) = ctx
                    .world
                    .bilateral_credits
                    .iter_mut()
                    .find(|cl| cl.creditor_actor_id == order.actor_id && cl.debtor_actor_id == debtor)
                {
                    existing.credit_limit = limit;
                    existing.interest_rate_per_season = rate;
                    existing.frozen = false;
                    existing.defaulted = false;
                    existing.due_tick = due_tick;
                    existing.id
                } else {
                    let id = self.alloc_credit_id(ctx.world);
                    ctx.world.bilateral_credits.push(BilateralCreditLine {
                        id,
                        creditor_actor_id: order.actor_id,
                        debtor_actor_id: debtor,
                        principal: 0.0,
                        interest_rate_per_season: rate,
                        credit_limit: limit,
                        issued_tick: ctx.tick,
                        due_tick,
                        frozen: false,
                        defaulted: false,
                    });
                    id
                };

                let note = format!(
                    "Extended bilateral credit line #{} to {} (limit={:.2} coin, rate={:.0}%, due t{})",
                    credit_id,
                    debtor,
                    limit,
                    rate * 100.0,
                    due_tick
                );
                ctx.bus.emit(
                    ctx.tick,
                    "trade_v2",
                    EventKind::CitizenMilestone,
                    order.actor_id,
                    vec![debtor],
                    serde_json::json!({
                        "kind": "credit_extended",
                        "credit_id": credit_id,
                        "creditor": order.actor_id,
                        "debtor": debtor,
                        "credit_limit": limit,
                        "interest_rate_per_season": rate,
                        "due_tick": due_tick,
                        "summary": note,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note })
            }

            "call_loan" => {
                let Some(debtor) = order.params.get("debtor").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "call_loan requires 'debtor' actor id".into(),
                    });
                };
                let Some(cidx) = ctx.world.bilateral_credits.iter().position(|cl| {
                    cl.creditor_actor_id == order.actor_id
                        && cl.debtor_actor_id == debtor
                        && cl.principal > 0.0
                }) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("no active bilateral loan with principal owed by {debtor}"),
                    });
                };

                let credit_id = ctx.world.bilateral_credits[cidx].id;
                let principal_before = ctx.world.bilateral_credits[cidx].principal;
                let credit_limit = ctx.world.bilateral_credits[cidx].credit_limit;
                let debtor_treasury = ensure_currency(ctx.world, debtor).treasury_coin.max(0.0);
                let paid = round2(principal_before.min(debtor_treasury));
                if paid > 0.0 {
                    {
                        let d_curr = ensure_currency(ctx.world, debtor);
                        d_curr.treasury_coin = round2((d_curr.treasury_coin - paid).max(0.0));
                    }
                    {
                        let c_curr = ensure_currency(ctx.world, order.actor_id);
                        c_curr.treasury_coin = round2(c_curr.treasury_coin + paid);
                    }
                    // Keep clearing house unsettled arrear consistent so debtor is never double-debited
                    reduce_clearing_arrear(ctx.world, debtor, order.actor_id, paid, ctx.tick);
                }
                let remaining_principal = round2((principal_before - paid).max(0.0));
                ctx.world.bilateral_credits[cidx].principal = remaining_principal;

                let is_reserve_debtor = ctx.world.reserve_currency_actor == Some(debtor);
                let default_threshold = if is_reserve_debtor {
                    (credit_limit * 0.10).max(1.0)
                } else {
                    1.0
                };

                if remaining_principal > default_threshold {
                    ctx.world.bilateral_credits[cidx].defaulted = true;
                    ctx.world.bilateral_credits[cidx].frozen = true;
                    let fx_mult = if is_reserve_debtor { 0.90 } else { 0.80 };
                    let fx_after = {
                        let d_curr = ensure_currency(ctx.world, debtor);
                        d_curr.fx_vs_salvage =
                            round2((d_curr.fx_vs_salvage * fx_mult).max(0.10));
                        d_curr.fx_vs_salvage
                    };

                    // Seize ONE claimed wilderness ResourceSeam from debtor as collateral if available
                    let creditor_capital = ctx
                        .world
                        .graph
                        .actor_capital_region(order.actor_id)
                        .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());
                    let seized_seam_idx = ctx
                        .world
                        .worldmap
                        .seams
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.claimed_by_actor == Some(debtor))
                        .min_by_key(|(_, s)| s.id)
                        .map(|(idx, _)| idx);

                    let mut seized_seam_info: Option<(u32, String)> = None;
                    if let Some(sidx) = seized_seam_idx {
                        let (sid, sname, sx, sy) = {
                            let seam = &mut ctx.world.worldmap.seams[sidx];
                            seam.claimed_by_actor = Some(order.actor_id);
                            seam.claimed_region = creditor_capital;
                            (seam.id, seam.name.clone(), seam.x, seam.y)
                        };
                        if ctx.world.worldmap.is_initialized() {
                            ctx.world
                                .worldmap
                                .set_owner_actor(sx, sy, order.actor_id.0 as u16);
                        }
                        seized_seam_info = Some((sid, sname));
                    }

                    let note = if let Some((sid, ref sname)) = seized_seam_info {
                        format!(
                            "Loan #{} defaulted by {} (paid {:.2}, unpaid {:.2}, fx->{:.2}); seized collateral seam #{} '{}'",
                            credit_id,
                            debtor,
                            paid,
                            remaining_principal,
                            fx_after,
                            sid,
                            sname
                        )
                    } else {
                        format!(
                            "Loan #{} defaulted by {} (paid {:.2}, unpaid {:.2}, fx->{:.2}); credit line frozen",
                            credit_id, debtor, paid, remaining_principal, fx_after
                        )
                    };
                    ctx.bus.emit(
                        ctx.tick,
                        "trade_v2",
                        EventKind::CitizenMilestone,
                        order.actor_id,
                        vec![debtor],
                        serde_json::json!({
                            "kind": "credit_defaulted",
                            "credit_id": credit_id,
                            "creditor": order.actor_id,
                            "debtor": debtor,
                            "paid": paid,
                            "remaining_principal": remaining_principal,
                            "fx_after": fx_after,
                            "seized_seam_id": seized_seam_info.as_ref().map(|(id, _)| *id),
                            "seized_seam_name": seized_seam_info.as_ref().map(|(_, n)| n.as_str()),
                            "summary": note,
                        }),
                        ChronicleTier::Notable,
                    );
                    Some(OrderOutcome::Accepted { note })
                } else {
                    let note = format!(
                        "Loan #{} repaid by {} ({:.2} coin transferred, remaining {:.2})",
                        credit_id, debtor, paid, remaining_principal
                    );
                    ctx.bus.emit(
                        ctx.tick,
                        "trade_v2",
                        EventKind::CitizenMilestone,
                        order.actor_id,
                        vec![debtor],
                        serde_json::json!({
                            "kind": "loan_repaid",
                            "credit_id": credit_id,
                            "creditor": order.actor_id,
                            "debtor": debtor,
                            "paid": paid,
                            "remaining_principal": remaining_principal,
                            "summary": note,
                        }),
                        ChronicleTier::Notable,
                    );
                    Some(OrderOutcome::Accepted { note })
                }
            }

            "settle_clearing" => {
                let Some(partner) = order.params.get("partner").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "settle_clearing requires 'partner' actor id".into(),
                    });
                };
                if partner == order.actor_id {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot settle clearing house balance with self".into(),
                    });
                }
                let (_actor_a, _actor_b, pair_key) = canonical_pair_key(order.actor_id, partner);
                let Some(rec) = ctx.world.clearing_houses.get(&pair_key).cloned() else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("no bilateral clearing house record with {partner}"),
                    });
                };
                let (debtor, creditor, owed) = if rec.net_balance_a > 0.01 {
                    (rec.actor_b, rec.actor_a, rec.net_balance_a)
                } else if rec.net_balance_a < -0.01 {
                    (rec.actor_a, rec.actor_b, -rec.net_balance_a)
                } else {
                    return Some(OrderOutcome::Rejected {
                        reason: "bilateral clearing house balance is already settled".into(),
                    });
                };

                // Prefer physical bullion convoy aligned with `mint_coins_per_unit`
                const BULLION_METALS: [CommodityKind; 4] = [
                    CommodityKind::SalvageAlloy,
                    CommodityKind::CopperWire,
                    CommodityKind::CopperOre,
                    CommodityKind::IronIngot,
                ];
                let mut bullion_pick: Option<(CommodityKind, RegionId, RegionId, u32)> = None;
                for &metal in &BULLION_METALS {
                    if let Some((from_rid, to_rid, avail)) =
                        find_bullion_route_pair(ctx.world, debtor, creditor, metal, 1, false)
                    {
                        let unit_val = bullion_unit_value(metal);
                        let needed = (owed / unit_val).ceil().max(1.0) as u32;
                        let qty = needed.min(avail).clamp(1, 40);
                        bullion_pick = Some((metal, from_rid, to_rid, qty));
                        break;
                    }
                }

                if let Some((metal, from_rid, to_rid, qty)) = bullion_pick {
                    let took = ctx
                        .world
                        .region_inventories
                        .entry(from_rid)
                        .or_default()
                        .try_take(metal, qty);
                    if !took {
                        return Some(OrderOutcome::Rejected {
                            reason: "failed to withdraw bullion metal from debtor warehouse".into(),
                        });
                    }
                    if let Some(orig_inv) = ctx.world.region_inventories.get_mut(&from_rid) {
                        orig_inv.exported_total = orig_inv.exported_total.saturating_add(qty as u64);
                    }
                    ctx.world.global_conservation.in_transit = ctx
                        .world
                        .global_conservation
                        .in_transit
                        .saturating_add(qty as u64);

                    let unit_val = bullion_unit_value(metal);
                    let reserve_outflow = round2((qty as f64) * unit_val * 0.05);
                    if reserve_outflow > 0.0 {
                        let d_curr = ensure_currency(ctx.world, debtor);
                        d_curr.salvage_reserves =
                            round2((d_curr.salvage_reserves - reserve_outflow).max(5.0));
                    }

                    let mode = best_supply_mode(ctx.world, from_rid);
                    let route_tiles = build_convoy_route(ctx.world, from_rid, to_rid);
                    let (sx, sy) = route_tiles
                        .first()
                        .copied()
                        .unwrap_or_else(|| settlement_coords(ctx.world, from_rid));
                    let id = self.alloc_convoy_id(ctx.world);
                    ctx.world.trade_convoys.push(TradeConvoy {
                        id,
                        origin_region_id: from_rid,
                        dest_region_id: to_rid,
                        seller_actor_id: debtor,
                        buyer_actor_id: creditor,
                        commodity: metal,
                        qty,
                        unit_price: unit_val,
                        tariff_paid: 0.0,
                        mode,
                        x: sx as f32,
                        y: sy as f32,
                        route_tiles,
                        route_idx: 0,
                        is_state_caravan: true,
                        intercepted: false,
                        is_bullion_settlement: true,
                    });
                    return Some(OrderOutcome::Accepted {
                        note: format!(
                            "Dispatched bullion settlement convoy #{} carrying {} {} ({:.2} coin) from {} to {}",
                            id,
                            qty,
                            metal.label(),
                            round2((qty as f64) * unit_val),
                            from_rid,
                            to_rid
                        ),
                    });
                }

                // Fallback: direct conserved coin settlement up to min(owed, debtor_treasury * 0.5)
                let debtor_treasury = ensure_currency(ctx.world, debtor).treasury_coin.max(0.0);
                let direct_pay = round2(owed.min(debtor_treasury * 0.5));
                if direct_pay <= 0.0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "debtor has neither bullion metal nor sufficient treasury coin to settle clearing balance".into(),
                    });
                }
                {
                    let d_curr = ensure_currency(ctx.world, debtor);
                    d_curr.treasury_coin = round2((d_curr.treasury_coin - direct_pay).max(0.0));
                }
                {
                    let c_curr = ensure_currency(ctx.world, creditor);
                    c_curr.treasury_coin = round2(c_curr.treasury_coin + direct_pay);
                }
                let is_reserve_pair = ctx.world.reserve_currency_actor == Some(debtor)
                    || ctx.world.reserve_currency_actor == Some(creditor);
                let clearing_reduction = if is_reserve_pair {
                    round2(direct_pay * 1.10)
                } else {
                    direct_pay
                };
                if let Some(ch) = ctx.world.clearing_houses.get_mut(&pair_key) {
                    if ch.net_balance_a > 0.0 {
                        ch.net_balance_a = round2((ch.net_balance_a - clearing_reduction).max(0.0));
                    } else if ch.net_balance_a < 0.0 {
                        ch.net_balance_a = round2((ch.net_balance_a + clearing_reduction).min(0.0));
                    }
                    ch.last_settlement_tick = ctx.tick;
                }
                // Keep bilateral credit principal consistent with direct clearing settlement
                let mut rem_credit_apply = clearing_reduction;
                for cl in &mut ctx.world.bilateral_credits {
                    if rem_credit_apply <= 0.0 {
                        break;
                    }
                    if cl.creditor_actor_id == creditor
                        && cl.debtor_actor_id == debtor
                        && cl.principal > 0.0
                    {
                        let cut = round2(cl.principal.min(rem_credit_apply));
                        cl.principal = round2((cl.principal - cut).max(0.0));
                        rem_credit_apply = round2((rem_credit_apply - cut).max(0.0));
                    }
                }
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Settled {:.2} coin directly in clearing house between {} and {}",
                        direct_pay, debtor, creditor
                    ),
                })
            }

            "charter_bank" => {
                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "charter_bank requires a valid owned 'region'".into(),
                    });
                };
                if !ctx.world.graph.regions.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown region {rid} for charter_bank"),
                    });
                }
                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control target region for charter_bank".into(),
                    });
                }
                if ctx.world.exchange_houses.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("region {rid} already has a chartered House of Exchange"),
                    });
                }

                const CHARTER_COST_CENTS: i64 = 4_000; // 40.00 conserved coin
                let treas_cents = ctx
                    .world
                    .currencies
                    .get(&order.actor_id)
                    .map(|c| (c.treasury_coin.max(0.0) * 100.0).round() as i64)
                    .unwrap_or(0);
                if treas_cents < CHARTER_COST_CENTS {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "insufficient treasury coin to charter bank (need 40.00, have {:.2})",
                            (treas_cents as f64) / 100.0
                        ),
                    });
                }

                if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                    curr.treasury_coin =
                        round2(((treas_cents - CHARTER_COST_CENTS) as f64) / 100.0);
                }
                ctx.world.exchange_houses.insert(
                    rid,
                    ExchangeHouse {
                        region_id: rid,
                        owner_actor: order.actor_id,
                        founded_tick: ctx.tick,
                        reserve_coin: 40.0,
                        deposits_coin: 0.0,
                        loans_outstanding: 0.0,
                        interest_rate: 0.04,
                        run_active: false,
                        last_run_tick: 0,
                    },
                );
                let rname = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());
                let summary = format!(
                    "Chartered House of Exchange in {rname} ({rid}) with 40.00 conserved reserve coin"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "trade_v2",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "exchange_house_chartered",
                        "region_id": rid,
                        "owner_actor": order.actor_id,
                        "seed_coin": 40.0,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }

            _ => None,
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in region_ids {
            let active_convoys = world
                .trade_convoys
                .iter()
                .filter(|c| {
                    !c.intercepted && (c.origin_region_id == rid || c.dest_region_id == rid)
                })
                .count() as i64;
            let volume: f64 = world
                .clearing_houses
                .values()
                .filter(|ch| ch.region_a == rid || ch.region_b == rid)
                .map(|ch| ch.gross_a_to_b + ch.gross_b_to_a)
                .sum();

            world
                .truth
                .set_measured(rid, "trade.convoys", FieldValue::Int(active_convoys));
            world
                .truth
                .set_measured(rid, "trade.volume", FieldValue::Float(round2(volume)));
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
mod v26_money_tests {
    use super::*;

    fn total_world_coin(world: &WorldState) -> f64 {
        let treasuries: f64 = world.currencies.values().map(|c| c.treasury_coin).sum();
        let savings: f64 = world.people.iter().map(|p| p.coin_savings).sum();
        let exchange_reserves: f64 = world
            .exchange_houses
            .values()
            .map(|h| h.reserve_coin)
            .sum();
        round2(treasuries + savings + exchange_reserves + world.futures_escrow_coin)
    }

    #[test]
    fn v26_strict_total_coin_conservation_across_closed_loop_ticks() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v26_coin_conservation", 92601, &cfg);
        let mut engine = SimEngine::new(
            w,
            b,
            vec![
                Box::new(crate::city_v1::CityV1::default()),
                Box::new(crate::workplaces_v2::WorkplacesV2Module),
                Box::new(TradeV2Module::new()),
            ],
        );

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let hoarder = sovereigns[0];
        let neighbor = sovereigns[1];
        let hoarder_cap = engine.world.graph.actor_capital_region(hoarder).unwrap();
        let neighbor_cap = engine.world.graph.actor_capital_region(neighbor).unwrap();

        engine.world.record_first_contact(
            hoarder,
            neighbor,
            0,
            128,
            64,
            neighbor_cap,
            "v26 conservation contact".into(),
        );
        engine.world.record_region_discovery(hoarder, neighbor_cap);
        engine.world.record_region_discovery(neighbor, hoarder_cap);
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92601,
            hoarder_cap,
            neighbor_cap,
            RouteKind::Road,
        );
        engine.world.built_corridors.insert((hoarder_cap, neighbor_cap));
        engine.world.built_corridors.insert((neighbor_cap, hoarder_cap));

        // Seed tick 1 so every actor's CurrencyState is initialized before snapshotting coin total
        engine.step_n(1);

        if let Some(curr) = engine.world.currencies.get_mut(&hoarder) {
            curr.treasury_coin = 8_000.0;
        }
        let total_before = total_world_coin(&engine.world);
        let hoarder_before = engine.world.currencies[&hoarder].treasury_coin;

        // Step 60 ticks across 12-tick household loops, 15-tick city yields, 24-tick empire upkeep & FX
        engine.step_n(60);

        let total_after = total_world_coin(&engine.world);
        assert!(
            (total_after - total_before).abs() < 0.05,
            "expected strict closed-loop coin conservation across 60 ticks: before={total_before:.2}, after={total_after:.2}"
        );
        assert!(
            engine.world.currencies[&hoarder].treasury_coin < hoarder_before,
            "expected hoarder treasury to circulate coin outward via upkeep & wage stimulus ({hoarder_before:.2} -> {:.2})",
            engine.world.currencies[&hoarder].treasury_coin
        );
        assert!(
            engine.world.currencies[&hoarder].inflation_rate > 0.0,
            "expected hoarder inflation_rate > 0 from liquid cash overhang"
        );
    }

    #[test]
    fn v30_wealth_tithe_recycles_hoarded_savings_and_conserves_total_coin() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v30_wealth_tithe", 93001, &cfg);
        let mut engine = SimEngine::new(
            w,
            b,
            vec![
                Box::new(crate::city_v1::CityV1::default()),
                Box::new(crate::workplaces_v2::WorkplacesV2Module),
                Box::new(TradeV2Module::new()),
            ],
        );

        let aid = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let owned_set: BTreeSet<RegionId> =
            engine.world.graph.actor_regions(aid).into_iter().collect();

        engine.step_n(1);

        // Simulate overnight aquarium5 hoard: drained sovereign treasury, wealthy citizens (> 180 coin)
        if let Some(curr) = engine.world.currencies.get_mut(&aid) {
            curr.treasury_coin = 40.0;
        }
        let mut rich_citizens = 0usize;
        for p in &mut engine.world.people {
            if p.alive && owned_set.contains(&p.region_id) {
                p.coin_savings = 400.0;
                rich_citizens += 1;
            }
        }
        assert!(rich_citizens >= 5, "expected owned living citizens");

        let total_before = total_world_coin(&engine.world);
        let treasury_before = engine.world.currencies[&aid].treasury_coin;
        let savings_before: f64 = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && owned_set.contains(&p.region_id))
            .map(|p| p.coin_savings)
            .sum();

        // Cross the tick-24 conserved wealth tithe cycle
        engine.step_n(24);

        let total_after = total_world_coin(&engine.world);
        let treasury_after = engine.world.currencies[&aid].treasury_coin;
        let savings_after: f64 = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && owned_set.contains(&p.region_id))
            .map(|p| p.coin_savings)
            .sum();

        assert!(
            (total_after - total_before).abs() < 0.05,
            "expected wealth tithe to strictly conserve total_world_coin: before={total_before:.2}, after={total_after:.2}"
        );
        assert!(
            treasury_after > treasury_before + 10.0,
            "expected wealth tithe to replenish drained sovereign treasury ({treasury_before:.2} -> {treasury_after:.2})"
        );
        assert!(
            savings_after < savings_before,
            "expected hoarded citizen savings to transfer into treasury ({savings_before:.2} -> {savings_after:.2})"
        );
    }

    #[test]
    fn v26_hume_price_specie_flow_drains_hoarder_toward_poor_neighbor() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v26_hume_flow", 92602, &cfg);
        let mut engine = SimEngine::new(w, b, vec![Box::new(TradeV2Module::new())]);

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let rich = sovereigns[0];
        let poor = sovereigns[1];
        let rich_rid = engine.world.graph.actor_capital_region(rich).unwrap();
        let poor_rid = engine.world.graph.actor_capital_region(poor).unwrap();

        engine.world.record_first_contact(
            rich,
            poor,
            0,
            128,
            64,
            poor_rid,
            "v26 Hume contact".into(),
        );
        engine.world.record_region_discovery(rich, poor_rid);
        engine.world.record_region_discovery(poor, rich_rid);

        // Isolate a single road corridor between rich_rid and poor_rid
        engine.world.worldmap.corridors.clear();
        engine.world.built_corridors.clear();
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92602,
            poor_rid,
            rich_rid,
            RouteKind::Road,
        );
        engine.world.built_corridors.insert((poor_rid, rich_rid));
        engine.world.built_corridors.insert((rich_rid, poor_rid));
        engine.world.trade_policies.clear();
        engine.world.levies.clear();
        engine.world.clearing_houses.clear();
        engine.world.bilateral_credits.clear();
        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        // Equal physical stocks, equal FX backing, stark treasury coin gap (15,000 vs 100)
        for inv in engine.world.region_inventories.values_mut() {
            inv.stocks.clear();
        }
        engine
            .world
            .region_inventories
            .entry(rich_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 40);
        engine
            .world
            .region_inventories
            .entry(poor_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 40);

        for (aid, coin) in [(rich, 15_000.0), (poor, 100.0)] {
            let curr = ensure_currency(&mut engine.world, aid);
            curr.treasury_coin = coin;
            curr.salvage_reserves = 120.0;
            curr.money_supply = 2400.0;
            curr.purity = 1.0;
            curr.fx_vs_salvage = 1.0;
            curr.credit_frozen_until = 0;
        }

        refresh_commodity_markets(&mut engine.world);
        let rich_spot = engine.world.commodity_markets[&rich_rid][&CommodityKind::SalvageAlloy].spot_price;
        let poor_spot = engine.world.commodity_markets[&poor_rid][&CommodityKind::SalvageAlloy].spot_price;
        assert!(
            rich_spot > poor_spot * 1.5,
            "expected Hume monetary price level to make hoarder domestic prices >1.5x lean neighbor (rich={rich_spot:.2}, poor={poor_spot:.2})"
        );

        let rich_before = engine.world.currencies[&rich].treasury_coin;
        let poor_before = engine.world.currencies[&poor].treasury_coin;

        // Tick 12 dispatches an autonomous export convoy from cash-lean poor -> inflated rich
        engine.step_n(12);
        let poor_to_rich = engine.world.trade_convoys.iter().any(|c| {
            !c.is_state_caravan
                && c.seller_actor_id == poor
                && c.buyer_actor_id == rich
                && c.commodity == CommodityKind::SalvageAlloy
        });
        let rich_to_poor = engine.world.trade_convoys.iter().any(|c| {
            !c.is_state_caravan && c.seller_actor_id == rich && c.buyer_actor_id == poor
        });
        assert!(
            poor_to_rich,
            "expected cash-lean neighbor to export SalvageAlloy into inflated hoarder market"
        );
        assert!(
            !rich_to_poor,
            "expected inflated hoarder not to export identical stock into cheaper neighbor"
        );

        // Step until the convoy arrives and transfers coin from rich -> poor
        for _ in 0..240 {
            engine.step_n(1);
            if engine.world.currencies[&poor].treasury_coin > poor_before + 20.0 {
                break;
            }
        }

        let rich_after = engine.world.currencies[&rich].treasury_coin;
        let poor_after = engine.world.currencies[&poor].treasury_coin;
        assert!(
            poor_after > poor_before + 20.0,
            "expected Hume price-specie-flow to transfer coin into poor exporter ({poor_before:.2} -> {poor_after:.2})"
        );
        assert!(
            rich_after < rich_before - 20.0,
            "expected hoarder treasury to drain via inflated imports ({rich_before:.2} -> {rich_after:.2})"
        );
    }

    #[test]
    fn v26_non_saturating_bop_fx_responds_across_large_balances() {
        let mut curr = CurrencyState::new(EntityId(1), "SLT");
        curr.salvage_reserves = 120.0;
        curr.money_supply = 2400.0;
        curr.purity = 1.0;

        let fx_neg_large = compute_bop_fx(&curr, -10_000.0);
        let fx_neg_mid = compute_bop_fx(&curr, -500.0);
        let fx_zero = compute_bop_fx(&curr, 0.0);
        let fx_pos_500 = compute_bop_fx(&curr, 500.0);
        let fx_pos_2000 = compute_bop_fx(&curr, 2_000.0);
        let fx_pos_10000 = compute_bop_fx(&curr, 10_000.0);

        assert!(
            fx_neg_large < fx_neg_mid
                && fx_neg_mid < fx_zero
                && fx_zero < fx_pos_500
                && fx_pos_500 < fx_pos_2000
                && fx_pos_2000 < fx_pos_10000,
            "expected smooth monotonic BoP FX across large balances: {fx_neg_large} < {fx_neg_mid} < {fx_zero} < {fx_pos_500} < {fx_pos_2000} < {fx_pos_10000}"
        );
        assert!((0.10..=3.50).contains(&fx_neg_large));
        assert!((0.10..=3.50).contains(&fx_pos_10000));

        curr.treasury_coin = 100.0;
        assert_eq!(compute_monetary_inflation(&curr), 0.0);
        curr.treasury_coin = 12_000.0;
        let inf = compute_monetary_inflation(&curr);
        assert!(
            inf > 0.50 && inf <= 1.20,
            "expected elevated monetary inflation on large treasury hoard, got {inf}"
        );
    }

    #[test]
    fn pass2a_round_robin_frontier_fairness_and_mode_scaled_cargo() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("pass2a_rr_cargo", 92701, &cfg);
        let mut engine = SimEngine::new(w, b, vec![Box::new(TradeV2Module::new())]);

        let regions: Vec<RegionId> = engine.world.graph.regions.keys().copied().collect();
        assert!(regions.len() >= 2, "expected at least 2 regions");
        let low_a = regions[0];
        let low_b = regions[1];
        let actor_a = engine.world.graph.region_controller[&low_a].unwrap();

        // Add a high-ID frontier region owned by actor_a to verify round-robin rotation
        let high_frontier = EntityId(99_900);
        engine.world.graph.regions.insert(
            high_frontier,
            Region {
                id: high_frontier,
                name: "High Frontier".into(),
                basin_id: 1,
                biome_tag: "steppe".into(),
                coords: (180, 180),
                site_ids: vec![],
                scars: vec![],
            },
        );
        engine
            .world
            .graph
            .region_controller
            .insert(high_frontier, Some(actor_a));
        engine
            .world
            .graph
            .region_controller
            .insert(low_b, Some(actor_a));

        engine.world.worldmap.corridors.clear();
        engine.world.built_corridors.clear();
        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        // Connect low_a <-> low_b and high_frontier <-> low_a
        engine.world.built_corridors.insert((low_a, low_b));
        engine.world.built_corridors.insert((low_b, low_a));
        engine.world.built_corridors.insert((high_frontier, low_a));
        engine.world.built_corridors.insert((low_a, high_frontier));

        // Give high_frontier abundant SalvageAlloy and low_a zero so high_frontier -> low_a is lucrative
        for inv in engine.world.region_inventories.values_mut() {
            inv.stocks.clear();
        }
        engine
            .world
            .region_inventories
            .entry(high_frontier)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 240);
        engine
            .world
            .region_inventories
            .entry(low_a)
            .or_default()
            .stocks
            .clear();
        engine
            .world
            .region_inventories
            .entry(low_b)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 240);

        // Unlock InternalCombustion tech for actor_a so convoys use CombustionTruck (10..=72 cargo)
        engine.world.tech_blueprints.push(TechBlueprint {
            id: 9001,
            code: "diesel_freight".into(),
            name: "Diesel Freight Engine".into(),
            domain: TechDomain::InternalCombustion,
            couplers: vec![],
            inventor_person_id: None,
            inventor_name: "Test Engineer".into(),
            origin_region_id: high_frontier,
            origin_actor_id: Some(actor_a),
            discovered_tick: 0,
            minted_skill_id: 1,
            minted_skill_name: "Diesel Mechanics".into(),
            power_watts: 400,
            grid_watts: 0,
            efficiency_pct: 125,
            reliability_pct: 95,
            rolling_factor_x10: 15,
            adopted_workplaces: 1,
            codex_archive_id: None,
            known_by_actors: vec![actor_a],
        });
        assert_eq!(
            best_supply_mode(&engine.world, high_frontier),
            SupplyMode::CombustionTruck
        );

        // Even with only 1 free convoy slot under the dynamic cap, round-robin rotation reaches
        // the highest-ID pair (high_frontier -> low_a) at tick 36 (start_idx = 3 % 4 = 3).
        let convoy_cap = (engine.world.graph.regions.len() * 3).clamp(18, 48);
        let mut trade = TradeV2Module::new();
        refresh_commodity_markets(&mut engine.world);
        for d in 0..(convoy_cap.saturating_sub(1)) {
            engine.world.trade_convoys.push(TradeConvoy {
                id: 500 + d as u32,
                origin_region_id: low_a,
                dest_region_id: low_b,
                seller_actor_id: actor_a,
                buyer_actor_id: actor_a,
                commodity: CommodityKind::Timber,
                qty: 4,
                unit_price: 1.4,
                tariff_paid: 0.0,
                mode: SupplyMode::PackBearers,
                x: 10.0,
                y: 10.0,
                route_tiles: vec![(10, 10), (20, 20)],
                route_idx: 0,
                is_state_caravan: false,
                intercepted: false,
                is_bullion_settlement: false,
            });
        }
        engine.world.tick = 36;
        trade.dispatch_autonomous_convoys(&mut engine.world, &mut engine.bus);

        let frontier_cv = engine
            .world
            .trade_convoys
            .iter()
            .find(|cv| cv.origin_region_id == high_frontier && cv.dest_region_id == low_a)
            .expect("expected round-robin scheduler to dispatch high-ID frontier convoy under cap pressure");
        assert!(
            frontier_cv.qty > 24 && frontier_cv.qty <= 72,
            "expected CombustionTruck cargo to scale above legacy 24 cap (got {})",
            frontier_cv.qty
        );
    }

    #[test]
    fn pass2a_flow_demand_pricing_bids_up_inputs_before_zero_stock() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("pass2a_flow_price", 92702, &cfg);
        let mut engine = SimEngine::new(w, b, vec![Box::new(TradeV2Module::new())]);

        let regions: Vec<RegionId> = engine.world.graph.regions.keys().copied().collect();
        assert!(regions.len() >= 2);
        let booming = regions[0];
        let quiet = regions[1];

        // Normalize currency liquidity so price_level is identical in both regions
        for curr in engine.world.currencies.values_mut() {
            curr.treasury_coin = 800.0;
        }
        for p in &mut engine.world.people {
            p.coin_savings = 10.0;
        }

        // Identical non-zero IronOre stock (25 units) in both regions
        for &rid in &[booming, quiet] {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.clear();
            inv.stocks.insert(CommodityKind::IronOre, 25);
        }

        // Give `booming` heavy industrial IronOre demand via staffed Foundries, and `quiet` none
        for wp in &mut engine.world.workplaces {
            if wp.region_id == quiet {
                wp.worker_ids.clear();
            }
        }
        let dummy_worker = engine.world.people.first().map(|p| p.id).unwrap_or(1);
        for i in 0..3u32 {
            engine.world.workplaces.push(Workplace {
                id: 95_000 + i,
                name: format!("Booming Foundry {i}"),
                kind: WorkplaceKind::Foundry,
                region_id: booming,
                x: 10,
                y: 10,
                owner_actor: None,
                primary_skill_id: 1,
                max_workers: 4,
                worker_ids: vec![dummy_worker],
                wage_offer: 20,
                input_item: Some("iron_ore".into()),
                input_stock: 0,
                output_item: "iron_ingot".into(),
                output_stock: 0,
                output_per_shift: 8,
                total_produced: 0,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
        }

        refresh_commodity_markets(&mut engine.world);
        let booming_q = &engine.world.commodity_markets[&booming][&CommodityKind::IronOre];
        let quiet_q = &engine.world.commodity_markets[&quiet][&CommodityKind::IronOre];
        assert!(
            booming_q.demand_per_cycle >= 24 && quiet_q.demand_per_cycle == 0,
            "expected heavy IronOre demand in booming city vs quiet town ({} vs {})",
            booming_q.demand_per_cycle,
            quiet_q.demand_per_cycle
        );
        assert!(
            booming_q.spot_price > quiet_q.spot_price * 1.30,
            "expected booming city with stock=25 to bid up IronOre ahead of stockout (booming={:.2}, quiet={:.2})",
            booming_q.spot_price,
            quiet_q.spot_price
        );
    }

    #[test]
    fn pass2a_two_sided_npc_futures_and_conserved_escrow() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("pass2a_futures_escrow", 92703, &cfg);
        let mut trade = TradeV2Module::new();
        let mut world = w;
        let mut bus = b;

        let regions: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        assert!(regions.len() >= 2);
        let glut_rid = regions[0];
        let deficit_rid = regions[1];
        let actor_a = world.graph.region_controller[&glut_rid].unwrap();

        // 1. Seed a massive Timber glut (> 2.0 * target_buffer) in glut_rid -> NPC opens SHORT
        {
            let inv = world.region_inventories.entry(glut_rid).or_default();
            inv.stocks.clear();
            for &c in CommodityKind::all() {
                inv.stocks.insert(c, 30);
            }
            inv.stocks.insert(CommodityKind::Timber, 250);
        }
        // Seed a severe shortage in deficit_rid -> NPC opens LONG
        {
            let inv = world.region_inventories.entry(deficit_rid).or_default();
            inv.stocks.clear();
            inv.stocks.insert(CommodityKind::Coal, 2);
        }
        refresh_commodity_markets(&mut world);
        world.futures_contracts.clear();

        // Pick a tick aligned to regions.len() so start_idx == 0 visits both glut_rid and deficit_rid
        let spawn_tick = 36 * (regions.len() as u64);
        trade.spawn_npc_speculators(&mut world, spawn_tick);
        let has_short = world
            .futures_contracts
            .iter()
            .any(|f| f.is_speculative_npc && !f.is_long && f.region_id == glut_rid);
        let has_long = world
            .futures_contracts
            .iter()
            .any(|f| f.is_speculative_npc && f.is_long && f.region_id == deficit_rid);
        assert!(
            has_short,
            "expected NPC speculator to open SHORT contract on overstocked glut region: {:?}",
            world.futures_contracts
        );
        assert!(
            has_long,
            "expected NPC speculator to open LONG contract on deficit/seasonal region: {:?}",
            world.futures_contracts
        );

        // 2. Verify sovereign futures settlement strictly conserves treasury + futures_escrow_coin
        ensure_currency(&mut world, actor_a).treasury_coin = 400.0;
        let pool_before = round2(
            world.currencies[&actor_a].treasury_coin + trade.futures_escrow_coin,
        );
        world.futures_contracts.push(FuturesContract {
            id: 900,
            actor_id: actor_a,
            region_id: glut_rid,
            commodity: CommodityKind::Timber,
            is_long: false,
            qty: 40,
            strike_price: 5.0,
            created_tick: spawn_tick,
            maturity_tick: spawn_tick + 24,
            settled: false,
            settlement_pnl: 0.0,
            is_speculative_npc: false,
        });
        trade.settle_matured_futures(&mut world, &mut bus, spawn_tick + 24);
        let pool_after = round2(
            world.currencies[&actor_a].treasury_coin + trade.futures_escrow_coin,
        );
        assert!(
            (pool_after - pool_before).abs() < 0.02,
            "expected sovereign futures settlement to conserve treasury + escrow coin (before={pool_before:.2}, after={pool_after:.2})"
        );
    }

    #[test]
    fn pass2a_clearing_house_no_double_charge_on_cash_and_reserve_shock_persists() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("pass2a_clearing_shock", 92704, &cfg);
        let mut trade = TradeV2Module::new();
        let mut world = w;
        let mut bus = b;

        let sovereigns: Vec<ActorId> = world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let seller = sovereigns[0];
        let buyer = sovereigns[1];
        let seller_cap = world.graph.actor_capital_region(seller).unwrap();
        let buyer_cap = world.graph.actor_capital_region(buyer).unwrap();

        world.record_first_contact(
            seller,
            buyer,
            0,
            128,
            64,
            buyer_cap,
            "Clearing test contact".into(),
        );
        ensure_currency(&mut world, seller).treasury_coin = 500.0;
        ensure_currency(&mut world, buyer).treasury_coin = 500.0;
        world.clearing_houses.clear();
        world.trade_convoys.clear();

        // 1. 100% cash-paid convoy arrives: records gross trade flow, ZERO unsettled net_balance_a
        world.trade_convoys.push(TradeConvoy {
            id: 77,
            origin_region_id: seller_cap,
            dest_region_id: buyer_cap,
            seller_actor_id: seller,
            buyer_actor_id: buyer,
            commodity: CommodityKind::SalvageAlloy,
            qty: 10,
            unit_price: 12.0,
            tariff_paid: 0.0,
            mode: SupplyMode::FreightCarts,
            x: 10.0,
            y: 10.0,
            route_tiles: vec![(10, 10), (11, 10)],
            route_idx: 0,
            is_state_caravan: false,
            intercepted: false,
            is_bullion_settlement: false,
        });
        trade.step_convoys(&mut world, &mut bus, 10);

        let (_, _, pair_key) = canonical_pair_key(seller, buyer);
        let ch = &world.clearing_houses[&pair_key];
        assert!(
            (ch.gross_a_to_b + ch.gross_b_to_a - 120.0).abs() < 0.05,
            "expected cumulative gross flow 120.0 recorded"
        );
        assert!(
            ch.net_balance_a.abs() < 0.01,
            "expected 100% cash-paid convoy to leave net_balance_a == 0.0 (got {:.2})",
            ch.net_balance_a
        );

        // 2. Reserve currency crash records a decaying confidence shock that persists past 24t refresh
        world.reserve_currency_actor = Some(seller);
        if let Some(c) = world.currencies.get_mut(&seller) {
            c.salvage_reserves = 20.0;
            c.money_supply = 2400.0;
            c.purity = 0.50;
        }
        if let Some(c) = world.currencies.get_mut(&buyer) {
            c.salvage_reserves = 120.0;
            c.money_supply = 2400.0;
            c.purity = 1.0;
        }
        world.tick = 24;
        trade.refresh_bop_fx_rates(&mut world);
        let shock_after_crash = trade.reserve_shock_fx.get(&buyer).copied().unwrap_or(0.0);
        assert!(
            shock_after_crash < -0.05,
            "expected partner to receive negative confidence shock on reserve crash (got {shock_after_crash:.2})"
        );
        let fx_baseline_no_shock = compute_bop_fx_with_supply(
            &world.currencies[&buyer],
            Some(actor_circulating_coin(&world, buyer)),
            actor_net_trade_balance(&world, buyer),
        );
        world.tick = 48;
        trade.refresh_bop_fx_rates(&mut world);
        assert!(
            world.currencies[&buyer].fx_vs_salvage < fx_baseline_no_shock,
            "expected decaying reserve confidence shock to persist at tick 48 ({:.2} < {:.2})",
            world.currencies[&buyer].fx_vs_salvage,
            fx_baseline_no_shock
        );
    }

    #[test]
    fn zero_coin_actor_cannot_exploit_futures_escrow_without_margin() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v271_futures_margin", 92705, &cfg);
        let mut engine = SimEngine::new(w, b, vec![Box::new(TradeV2Module::new())]);
        engine.step_n(1);

        let actor_a = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let cap_a = engine.world.graph.actor_capital_region(actor_a).unwrap();

        engine
            .world
            .region_inventories
            .entry(cap_a)
            .or_default()
            .stocks
            .insert(CommodityKind::Coal, 40);
        refresh_commodity_markets(&mut engine.world);

        // 1. 0-coin actor MUST be rejected when trying to open a sovereign futures contract
        ensure_currency(&mut engine.world, actor_a).treasury_coin = 0.0;
        let escrow_before = engine.world.futures_escrow_coin;
        assert!(
            escrow_before >= 499.99,
            "expected TradeV2Module to mirror futures_escrow_coin onto WorldState (got {escrow_before:.2})"
        );

        let mut fut_p = BTreeMap::new();
        fut_p.insert("side".into(), FieldValue::Text("long".into()));
        fut_p.insert("region".into(), FieldValue::Entity(cap_a));
        fut_p.insert("commodity".into(), FieldValue::Text("coal".into()));
        fut_p.insert("qty".into(), FieldValue::Int(40));
        fut_p.insert("maturity".into(), FieldValue::Int(24));
        engine.submit_order(actor_a, "future", fut_p.clone());
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.payload["verb"] == "future"
                    && e.primary_entity == actor_a
                    && e.payload["reason"]
                        .as_str()
                        .map(|r| r.contains("margin"))
                        .unwrap_or(false)
            }),
            "expected 0-coin actor future order rejected for missing collateral margin"
        );
        assert!(
            !engine
                .world
                .futures_contracts
                .iter()
                .any(|f| f.actor_id == actor_a && !f.is_speculative_npc),
            "0-coin actor must not hold an open sovereign futures contract"
        );
        assert!(
            (engine.world.futures_escrow_coin - escrow_before).abs() < 0.01,
            "rejected future must not mutate futures_escrow_coin"
        );

        // 2. Funded actor posts 25% collateral margin + fee and conserves world coin through settlement
        ensure_currency(&mut engine.world, actor_a).treasury_coin = 500.0;
        let total_world_coin = |w: &WorldState| -> f64 {
            let treas: f64 = w.currencies.values().map(|c| c.treasury_coin).sum();
            let sav: f64 = w
                .people
                .iter()
                .filter(|p| p.alive)
                .map(|p| p.coin_savings)
                .sum();
            let bank_res: f64 = w.exchange_houses.values().map(|h| h.reserve_coin).sum();
            round2(treas + sav + bank_res + w.futures_escrow_coin)
        };
        let world_coin_before = total_world_coin(&engine.world);
        let pool_before = round2(500.0 + engine.world.futures_escrow_coin);
        engine.submit_order(actor_a, "future", fut_p);
        engine.step_n(1);

        let treas_after_open = engine.world.currencies[&actor_a].treasury_coin;
        assert!(
            treas_after_open < 500.0,
            "expected upfront 25% margin + clearing fee deducted from treasury on open"
        );
        let pool_after_open = round2(treas_after_open + engine.world.futures_escrow_coin);
        assert!(
            (pool_after_open - pool_before).abs() < 0.02,
            "expected strict conservation of treasury + escrow on open (before={pool_before:.2}, after={pool_after_open:.2})"
        );
        let open_fc_id = engine
            .world
            .futures_contracts
            .iter()
            .find(|f| f.actor_id == actor_a && !f.is_speculative_npc && !f.settled)
            .map(|f| f.id)
            .expect("expected funded actor future contract opened");

        // Advance past maturity and confirm settlement & global coin conservation
        engine.step_n(24);
        assert!(
            engine
                .world
                .futures_contracts
                .iter()
                .any(|f| f.id == open_fc_id && f.settled),
            "expected sovereign futures contract #{open_fc_id} to settle at maturity"
        );
        let world_coin_after_settle = total_world_coin(&engine.world);
        assert!(
            (world_coin_after_settle - world_coin_before).abs() < 0.05,
            "expected strict global coin conservation (treasuries + savings + escrow) at futures settlement (before={world_coin_before:.2}, after={world_coin_after_settle:.2})"
        );
    }

    #[test]
    fn v40_exchange_house_deposit_loan_and_bank_run_strictly_conserve_coin() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v40_exchange_bank_test", 94001, &cfg);
        let mut engine = SimEngine::new(w, b, vec![Box::new(TradeV2Module::new())]);

        let aid = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine
            .world
            .graph
            .actor_capital_region(aid)
            .expect("expected capital region");

        // Seed currencies on tick 1
        engine.step_n(1);
        ensure_currency(&mut engine.world, aid).treasury_coin = 200.0;
        for p in &mut engine.world.people {
            if p.alive && p.region_id == rid {
                p.coin_savings = 380.0;
            }
        }
        let coin_initial = total_world_coin(&engine.world);

        // 1. Charter a House of Exchange via order
        let mut p_charter = BTreeMap::new();
        p_charter.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(aid, "charter_bank", p_charter);
        engine.step_n(1);
        assert!(
            engine.world.exchange_houses.contains_key(&rid),
            "expected ExchangeHouse chartered on {rid}"
        );
        assert!(
            (engine.world.exchange_houses[&rid].reserve_coin - 40.0).abs() < 0.01,
            "expected 40.00 seed reserve coin"
        );
        assert!(
            (total_world_coin(&engine.world) - coin_initial).abs() < 0.01,
            "charter_bank must strictly conserve total_world_coin"
        );

        // 2. Step across tick 12 so wealthy citizens deposit surplus into the ExchangeHouse
        engine.step_n(12);
        let house_after_dep = engine.world.exchange_houses[&rid].clone();
        assert!(
            house_after_dep.deposits_coin > 0.0 && house_after_dep.reserve_coin > 40.0,
            "expected conserved citizen deposits into ExchangeHouse: {house_after_dep:?}"
        );
        assert!(
            (total_world_coin(&engine.world) - coin_initial).abs() < 0.02,
            "deposits must strictly conserve total_world_coin"
        );

        // 3. Advance past tick 24, then tighten treasury below 45.0 so tick 36 (non-tithe cycle)
        //    triggers a conserved working-capital credit advance from the ExchangeHouse.
        engine.step_n(11); // now at tick 25
        let drain = (engine.world.currencies[&aid].treasury_coin - 20.0).max(0.0);
        if drain > 0.0 {
            engine.world.currencies.get_mut(&aid).unwrap().treasury_coin = 20.0;
            if let Some(p) = engine
                .world
                .people
                .iter_mut()
                .find(|p| p.alive && p.region_id == rid)
            {
                p.coin_savings = round2(p.coin_savings + drain);
            }
        }
        let coin_pre_loan = total_world_coin(&engine.world);
        engine.step_n(12); // crosses tick 36
        let house_after_loan = engine.world.exchange_houses[&rid].clone();
        assert!(
            house_after_loan.loans_outstanding > 0.0,
            "expected working-capital credit advance when treasury < 45.0: {house_after_loan:?}"
        );
        assert!(
            (total_world_coin(&engine.world) - coin_pre_loan).abs() < 0.02,
            "working-capital advance must strictly conserve total_world_coin"
        );

        // 4. Trigger a bank run via severe currency debasement (purity < 0.78) across tick 48
        engine.world.currencies.get_mut(&aid).unwrap().purity = 0.65;
        let coin_pre_run = total_world_coin(&engine.world);
        engine.step_n(12); // crosses tick 48
        let house_after_run = engine.world.exchange_houses[&rid].clone();
        assert!(
            house_after_run.run_active,
            "expected bank run triggered when currency purity < 0.78"
        );
        assert!(
            house_after_run.reserve_coin < 0.01,
            "expected available reserve_coin returned pro-rata to depositors during bank run"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CurrencyDebased
                    && e.primary_entity == rid
                    && e.payload["kind"] == "bank_run"
            }),
            "expected Notable bank_run event emitted"
        );
        assert!(
            (total_world_coin(&engine.world) - coin_pre_run).abs() < 0.02,
            "bank run pro-rata payout must strictly conserve total_world_coin (before={coin_pre_run:.2}, after={:.2})",
            total_world_coin(&engine.world)
        );
    }
}
