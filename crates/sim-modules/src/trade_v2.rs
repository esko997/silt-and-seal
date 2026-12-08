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
    let bop_factor = 1.0 + (net_bal / 900.0).clamp(-0.30, 0.40);
    round2((backing * bop_factor).clamp(0.15, 2.50))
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

        let mut next_quotes: BTreeMap<CommodityKind, CommodityQuote> = BTreeMap::new();
        for &c in CommodityKind::all() {
            let stock = inv.get(c);
            let target_buf = target_buffer_for(c);
            let seasonal = seasonal_demand_multiplier(season, c);
            let (long_qty, short_qty) = open_interest.get(&(rid, c)).copied().unwrap_or((0, 0));
            let net_oi = (long_qty - short_qty) as f64;
            let spec_mult = 1.0 + (net_oi / 120.0).clamp(-0.15, 0.15);

            let base = c.base_price();
            let raw_spot =
                base * seasonal * spec_mult * (target_buf / (stock.max(1) as f64)).powf(0.62);
            let spot = round2(raw_spot.clamp(base * 0.30, base * 9.0));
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
    for aid in actor_ids {
        let net_bal = actor_net_trade_balance(world, aid);
        let curr = ensure_currency(world, aid);
        let base_fx = compute_bop_fx(curr, net_bal);
        curr.fx_vs_salvage = if curr.credit_frozen_until > tick {
            round2((base_fx * 0.60).clamp(0.15, 2.50))
        } else {
            base_fx
        };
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
}

impl TradeV2Module {
    pub fn new() -> Self {
        Self {
            next_convoy_id: 1,
            next_future_id: 1,
        }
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

    fn dispatch_autonomous_convoys(&mut self, world: &mut WorldState) {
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
            if seller != buyer {
                let buyer_treasury = world
                    .currencies
                    .get(&buyer)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if buyer_treasury < 25.0 {
                    continue;
                }
            }

            let mode = best_supply_mode(world, orig);
            let transport_cost = transport_cost_for_mode(mode);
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

            let mut best: Option<(f64, CommodityKind, u32, f64, f64)> = None;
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

                let margin = (dest_bid * (dest_fx / orig_fx))
                    - orig_ask
                    - transport_cost
                    - (dest_bid * tariff);
                if margin > 0.20 {
                    let qty = ((orig_stock - floor) / 3).clamp(4, 24);
                    let better = match best {
                        None => true,
                        Some((bm, _, _, _, _)) => margin > bm,
                    };
                    if better {
                        best = Some((margin, c, qty, dest_bid, tariff));
                    }
                }
            }

            if let Some((_, c, qty, dest_bid, tariff)) = best {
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
                let tariff_paid = round2(dest_bid * (qty as f64) * tariff);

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
            let step = cv.mode.tiles_per_tick().max(1);
            cv.route_idx = (cv.route_idx + step).min(last_idx);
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
                let tariff = round2(gross * tariff_rate);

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

                    // Settle through bilateral ClearingHouseRecord (record full gross so unpaid
                    // trade arrears visibly depress debtor FX).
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
                    } else {
                        rec.gross_b_to_a = round2(rec.gross_b_to_a + gross);
                    }
                    rec.net_balance_a = round2(rec.gross_a_to_b - rec.gross_b_to_a);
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

        // 2. Balance-of-Payments FX refresh (tick 1 seed + every 24 ticks)
        if tick == 1 || (tick > 0 && tick % 24 == 0) {
            refresh_bop_fx_rates(ctx.world);
        }

        // 3. Autonomous Price-Driven Import/Export Convoys (dispatch every 12 ticks, move every tick)
        if tick > 0 && tick % 12 == 0 {
            self.dispatch_autonomous_convoys(ctx.world);
        }
        self.step_convoys(ctx.world, ctx.bus, tick);

        // 4. Speculative Commodity Futures (NPC speculators every 36 ticks, settlement every tick)
        if tick > 0 && tick % 36 == 0 {
            self.spawn_npc_speculators(ctx.world, tick);
        }
        self.settle_matured_futures(ctx.world, ctx.bus, tick);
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
