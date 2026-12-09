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
    match c {
        CommodityKind::SalvageAlloy => 25.0,
        CommodityKind::CopperWire => 12.0,
        CommodityKind::IronIngot => 10.0,
        _ => c.base_price(),
    }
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
        if rec.actor_a == aid {
            net += rec.net_balance_a;
        } else if rec.actor_b == aid {
            net -= rec.net_balance_a;
        }
    }
    net
}

fn compute_bop_fx(curr: &CurrencyState, net_bal: f64) -> f64 {
    let backing = (curr.salvage_reserves / (curr.money_supply / 20.0).max(1.0)) * curr.purity;
    let bop_shift = ((net_bal / (1800.0 + net_bal.abs() * 0.75)) * 0.60).clamp(-0.45, 0.65);
    let bop_factor = 1.0 + bop_shift;
    round2((backing * bop_factor).clamp(0.15, 2.50))
}

fn compute_monetary_inflation(curr: &CurrencyState) -> f64 {
    let liquidity_ratio = curr.treasury_coin.max(0.0) / curr.money_supply.max(600.0);
    round2(((liquidity_ratio - 0.50).max(0.0) * 0.35).clamp(0.0, 1.20))
}

fn refresh_monetary_inflation(world: &mut WorldState) {
    for curr in world.currencies.values_mut() {
        curr.inflation_rate = compute_monetary_inflation(curr);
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

        let pop_count = world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .count() as u32;
        let baseline_food_dem = (pop_count / 6).max(2);

        // Hume Price-Specie-Flow: domestic monetary price level rises smoothly with owner's
        // liquid treasury hoard so cash-rich nations become expensive exporters & lucrative import markets.
        let price_level = match world
            .graph
            .region_controller
            .get(&rid)
            .copied()
            .flatten()
            .and_then(|aid| world.currencies.get(&aid))
            .map(|c| c.treasury_coin.max(0.0))
        {
            Some(owner_treasury) => (0.72 + 0.28 * (owner_treasury / 800.0).sqrt()).clamp(0.72, 2.35),
            None => 1.0,
        };

        let mut next_quotes: BTreeMap<CommodityKind, CommodityQuote> = BTreeMap::new();
        for &c in CommodityKind::all() {
            let stock = inv.get(c);
            let target_buf = target_buffer_for(c);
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

            let supply_per_cycle = supply_map.get(&(rid, c)).copied().unwrap_or(0);
            let mut demand_per_cycle = demand_map.get(&(rid, c)).copied().unwrap_or(0);
            if matches!(c, CommodityKind::Grain | CommodityKind::Bread) {
                demand_per_cycle = demand_per_cycle.saturating_add(baseline_food_dem);
            } else if c.is_fuel() && season == Season::StaticCold {
                demand_per_cycle = demand_per_cycle.saturating_add(4);
            }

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

fn refresh_bop_fx_rates(world: &mut WorldState) {
    let tick = world.tick;
    let actor_ids: Vec<ActorId> = world.graph.actors.keys().copied().collect();
    let defaulted_debtors: BTreeSet<ActorId> = world
        .bilateral_credits
        .iter()
        .filter(|cl| cl.defaulted)
        .map(|cl| cl.debtor_actor_id)
        .collect();
    for aid in actor_ids {
        let net_bal = actor_net_trade_balance(world, aid);
        let curr = ensure_currency(world, aid);
        let mut fx = compute_bop_fx(curr, net_bal);
        if curr.credit_frozen_until > tick {
            fx = round2((fx * 0.60).clamp(0.15, 2.50));
        }
        if defaulted_debtors.contains(&aid) {
            fx = round2((fx * 0.80).clamp(0.15, 2.50));
        }
        curr.fx_vs_salvage = fx;
        curr.inflation_rate = compute_monetary_inflation(curr);
    }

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
                if let Some(curr) = world.currencies.get_mut(&paid) {
                    curr.fx_vs_salvage = round2((curr.fx_vs_salvage - 0.05).max(0.15));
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
                let score =
                    curr.fx_vs_salvage * curr.purity * (1.0 + curr.salvage_reserves / 2000.0);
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
        .map(|(&aid, c)| (aid, c.fx_vs_salvage.max(0.15)))
        .collect();

    for rec in world.clearing_houses.values_mut() {
        let fx_a = fx_snapshot.get(&rec.actor_a).copied().unwrap_or(1.0);
        let fx_b = fx_snapshot.get(&rec.actor_b).copied().unwrap_or(1.0);
        rec.fx_a_per_b = round2((fx_a / fx_b).clamp(0.06, 16.0));
    }
}

/// Silt & Seal v2.2 Trade, Metal-Backed Minting, Balance-of-Payments FX,
/// Bilateral Clearing Houses, Autonomous Merchant Convoys & Commodity Futures module.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct TradeV2Module {
    #[serde(default)]
    pub next_convoy_id: u32,
    #[serde(default)]
    pub next_future_id: u32,
    #[serde(default)]
    pub next_credit_id: u32,
}

impl TradeV2Module {
    pub fn new() -> Self {
        Self {
            next_convoy_id: 1,
            next_future_id: 1,
            next_credit_id: 1,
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
        if world.trade_convoys.len() >= 18 {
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

        for (orig, dest) in pairs {
            if world.trade_convoys.len() >= 18 {
                break;
            }
            let Some(seller) = world.graph.region_controller.get(&orig).copied().flatten() else {
                continue;
            };
            let Some(buyer) = world.graph.region_controller.get(&dest).copied().flatten() else {
                continue;
            };
            if seller != buyer && !world.actor_knows_actor(seller, buyer) {
                continue;
            }
            let (buyer_treasury, credit_room, clearing_offset_room) = if seller != buyer {
                let (treas, reserves) = world
                    .currencies
                    .get(&buyer)
                    .map(|c| (c.treasury_coin, c.salvage_reserves))
                    .unwrap_or((0.0, 0.0));
                let room = world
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
                    net_bal_vs_seller
                } else {
                    0.0
                };
                if treas < 12.0 && room <= 0.0 && clearing_room <= 0.0 {
                    continue;
                }
                (treas, room, clearing_room)
            } else {
                (f64::INFINITY, 0.0, 0.0)
            };

            let mode = best_supply_mode(world, orig);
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
                .max(0.15);
            let dest_fx = world
                .currencies
                .get(&buyer)
                .map(|c| c.fx_vs_salvage)
                .unwrap_or(1.0)
                .max(0.15);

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
                    let qty = ((orig_stock - floor) / 3).clamp(4, 24);
                    if seller != buyer && buyer_treasury < 12.0 {
                        let est_gross = round2(dest_bid * (qty as f64));
                        if est_gross > credit_room + clearing_offset_room {
                            continue;
                        }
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
            let mut step = cv.mode.tiles_per_tick().max(1);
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

                // Bullion Settlement Convoy Arrival: reduce clearing imbalance & bilateral credit principal
                if cv.is_bullion_settlement {
                    let settlement_val =
                        round2((cv.qty as f64) * bullion_unit_value(cv.commodity));
                    let (_actor_a, _actor_b, pair_key) =
                        canonical_pair_key(cv.seller_actor_id, cv.buyer_actor_id);
                    if let Some(rec) = world.clearing_houses.get_mut(&pair_key) {
                        if rec.net_balance_a > 0.0 {
                            rec.net_balance_a =
                                round2((rec.net_balance_a - settlement_val).max(0.0));
                        } else if rec.net_balance_a < 0.0 {
                            rec.net_balance_a =
                                round2((rec.net_balance_a + settlement_val).min(0.0));
                        }
                        rec.total_shipments = rec.total_shipments.saturating_add(1);
                        rec.last_settlement_tick = tick;
                    }
                    let mut rem_credit_apply = settlement_val;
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
                    // than the buyer actually has in treasury.
                    let buyer_avail = ensure_currency(world, cv.buyer_actor_id)
                        .treasury_coin
                        .max(0.0);
                    let actual_paid = round2(gross.min(buyer_avail));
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

                    // Settle through bilateral ClearingHouseRecord (record full gross so unpaid
                    // trade arrears visibly depress debtor FX; update net_balance_a incrementally
                    // so prior bullion/coin clearing settlements are preserved).
                    let (actor_a, actor_b, pair_key) =
                        canonical_pair_key(cv.seller_actor_id, cv.buyer_actor_id);
                    let fx_a = world
                        .currencies
                        .get(&actor_a)
                        .map(|c| c.fx_vs_salvage)
                        .unwrap_or(1.0)
                        .max(0.15);
                    let fx_b = world
                        .currencies
                        .get(&actor_b)
                        .map(|c| c.fx_vs_salvage)
                        .unwrap_or(1.0)
                        .max(0.15);
                    let fx_a_per_b = round2((fx_a / fx_b).clamp(0.06, 16.0));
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
                        rec.net_balance_a = round2(rec.net_balance_a + gross);
                    } else {
                        rec.gross_b_to_a = round2(rec.gross_b_to_a + gross);
                        rec.net_balance_a = round2(rec.net_balance_a - gross);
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

            let c = match next_season {
                Season::StaticCold => {
                    if offset % 2 == 0 {
                        CommodityKind::Coal
                    } else {
                        CommodityKind::Timber
                    }
                }
                Season::Dry => CommodityKind::Grain,
                _ => {
                    let copper_stock = inv.map(|i| i.get(CommodityKind::CopperOre)).unwrap_or(20);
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

            let spot = spot_price_for(world, rid, c);
            let strike_price = round2(spot * 1.02);
            let id = self.alloc_future_id(world);
            let qty = (8 + (((tick / 36) + (offset as u64 * 3)) % 9)) as u32;

            world.futures_contracts.push(FuturesContract {
                id,
                actor_id,
                region_id: rid,
                commodity: c,
                is_long: true,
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

        let mut treasury_deltas: Vec<(ActorId, f64)> = Vec::new();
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
            let pnl = round2(raw_pnl.clamp(-400.0, 400.0));

            let fc_mut = &mut world.futures_contracts[i];
            fc_mut.settled = true;
            fc_mut.settlement_pnl = pnl;

            if !fc_mut.is_speculative_npc {
                treasury_deltas.push((fc_mut.actor_id, pnl));
            }
            if pnl.abs() >= 75.0 {
                notable_events.push((
                    fc_mut.id,
                    fc_mut.actor_id,
                    fc_mut.region_id,
                    fc_mut.commodity,
                    fc_mut.is_long,
                    fc_mut.qty,
                    fc_mut.strike_price,
                    spot,
                    pnl,
                ));
            }
        }

        for (aid, pnl) in treasury_deltas {
            let curr = ensure_currency(world, aid);
            curr.treasury_coin = round2((curr.treasury_coin + pnl).max(0.0));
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

    fn accrue_credit_interest_and_auto_settle(&mut self, world: &mut WorldState) {
        // 1. Accrue seasonal interest on active bilateral credit lines
        for cl in &mut world.bilateral_credits {
            if cl.defaulted || cl.principal <= 0.0 {
                continue;
            }
            let cap = (cl.credit_limit * 2.0).max(10_000.0);
            let interest = round2(cl.principal * cl.interest_rate_per_season);
            cl.principal = round2((cl.principal + interest).min(cap));
        }

        // 2. Auto-dispatch up to 2 physical bullion settlement convoys for large clearing imbalances
        let candidates: Vec<(ActorId, ActorId, f64)> = world
            .clearing_houses
            .values()
            .filter(|rec| rec.net_balance_a.abs() >= 250.0)
            .map(|rec| {
                if rec.net_balance_a > 0.0 {
                    (rec.actor_b, rec.actor_a, rec.net_balance_a)
                } else {
                    (rec.actor_a, rec.actor_b, -rec.net_balance_a)
                }
            })
            .collect();

        let mut dispatched = 0usize;
        const BULLION_METALS: [CommodityKind; 3] = [
            CommodityKind::SalvageAlloy,
            CommodityKind::CopperWire,
            CommodityKind::IronIngot,
        ];
        for (debtor, creditor, owed) in candidates {
            if dispatched >= 2 || world.trade_convoys.len() >= 24 {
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
                    unit_price: bullion_unit_value(metal),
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
                    summary: "Set sovereign import tariff rate (0.0..=0.75) for a commodity".into(),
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
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        refresh_commodity_markets(ctx.world);
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;

        // 1. Commodity Market Price Discovery (tick 1 seed + every 12 ticks)
        if tick == 1 || (tick > 0 && tick % 12 == 0) {
            refresh_commodity_markets(ctx.world);
        }

        // 2. Conserved Empire Upkeep & Balance-of-Payments FX refresh (tick 1 FX seed + every 24 ticks)
        if tick > 0 && tick % 24 == 0 {
            apply_conserved_empire_upkeep(ctx.world);
        }
        if tick == 1 || (tick > 0 && tick % 24 == 0) {
            refresh_bop_fx_rates(ctx.world);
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

        // 5. Periodic Bilateral Credit Interest & Clearing-House Bullion Auto-Settlement (every 60 ticks)
        if tick > 0 && tick % 60 == 0 {
            self.accrue_credit_interest_and_auto_settle(ctx.world);
        }

        // 6. Keep monetary inflation synced against treasury liquidity overhang in closed-loop worlds
        if !ctx.world.region_inventories.is_empty() {
            refresh_monetary_inflation(ctx.world);
        }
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
                let net_bal = actor_net_trade_balance(ctx.world, order.actor_id);
                let (purity_after, fx_after) = {
                    let curr = ensure_currency(ctx.world, order.actor_id);
                    curr.treasury_coin = round2(curr.treasury_coin + coins);
                    curr.money_supply = round2(curr.money_supply + coins);
                    curr.salvage_reserves = round2(curr.salvage_reserves + coins * 0.16);
                    curr.purity = (curr.purity + (amount as f64 * 0.004)).clamp(0.25, 1.0);
                    curr.fx_vs_salvage = compute_bop_fx(curr, net_bal);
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
                    .clamp(0.0, 0.75);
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
                let id = self.alloc_future_id(ctx.world);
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
                let rate = round2(
                    order
                        .params
                        .get("rate")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.06)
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
                }
                let remaining_principal = round2((principal_before - paid).max(0.0));
                ctx.world.bilateral_credits[cidx].principal = remaining_principal;

                if remaining_principal > 1.0 {
                    ctx.world.bilateral_credits[cidx].defaulted = true;
                    ctx.world.bilateral_credits[cidx].frozen = true;
                    let fx_after = {
                        let d_curr = ensure_currency(ctx.world, debtor);
                        d_curr.fx_vs_salvage =
                            round2((d_curr.fx_vs_salvage * 0.80).max(0.15));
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

                // Prefer physical bullion convoy (SalvageAlloy @ 25, CopperWire @ 12, IronIngot @ 10)
                const BULLION_METALS: [CommodityKind; 3] = [
                    CommodityKind::SalvageAlloy,
                    CommodityKind::CopperWire,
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

                    let mode = best_supply_mode(ctx.world, from_rid);
                    let route_tiles = build_convoy_route(ctx.world, from_rid, to_rid);
                    let (sx, sy) = route_tiles
                        .first()
                        .copied()
                        .unwrap_or_else(|| settlement_coords(ctx.world, from_rid));
                    let id = self.alloc_convoy_id(ctx.world);
                    let unit_val = bullion_unit_value(metal);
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
                if let Some(ch) = ctx.world.clearing_houses.get_mut(&pair_key) {
                    if ch.net_balance_a > 0.0 {
                        ch.net_balance_a = round2((ch.net_balance_a - direct_pay).max(0.0));
                    } else if ch.net_balance_a < 0.0 {
                        ch.net_balance_a = round2((ch.net_balance_a + direct_pay).min(0.0));
                    }
                    ch.last_settlement_tick = ctx.tick;
                }
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Settled {:.2} coin directly in clearing house between {} and {}",
                        direct_pay, debtor, creditor
                    ),
                })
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
        round2(treasuries + savings)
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
        assert!((0.15..=2.50).contains(&fx_neg_large));
        assert!((0.15..=2.50).contains(&fx_pos_10000));

        curr.treasury_coin = 100.0;
        assert_eq!(compute_monetary_inflation(&curr), 0.0);
        curr.treasury_coin = 12_000.0;
        let inf = compute_monetary_inflation(&curr);
        assert!(
            inf > 0.50 && inf <= 1.20,
            "expected elevated monetary inflation on large treasury hoard, got {inf}"
        );
    }
}
