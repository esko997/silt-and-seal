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

/// Deterministic 4-connected straight-line tile path from `start` to `end` (inclusive).
fn four_connected_path(start: (u16, u16), end: (u16, u16)) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    let mut x = start.0 as i32;
    let mut y = start.1 as i32;
    let x1 = end.0 as i32;
    let y1 = end.1 as i32;
    let dx = (x1 - x).abs();
    let dy = (y1 - y).abs();
    let sx = if x < x1 { 1 } else { -1 };
    let sy = if y < y1 { 1 } else { -1 };
    let mut err = dx - dy;

    out.push((x.max(0) as u16, y.max(0) as u16));
    while x != x1 || y != y1 {
        if x == x1 {
            y += sy;
        } else if y == y1 {
            x += sx;
        } else if err >= 0 {
            x += sx;
            err -= dy;
        } else {
            y += sy;
            err += dx;
        }
        out.push((x.max(0) as u16, y.max(0) as u16));
    }
    out
}

fn claim_overlap_tiles(c1: &LandClaim, c2: &LandClaim, map_w: u16, map_h: u16) -> u32 {
    let r1 = c1.radius as i32;
    let r2 = c2.radius as i32;
    let x0 = (c1.x as i32 - r1).max(c2.x as i32 - r2).max(0);
    let x1 = (c1.x as i32 + r1)
        .min(c2.x as i32 + r2)
        .min(map_w.saturating_sub(1) as i32);
    let y0 = (c1.y as i32 - r1).max(c2.y as i32 - r2).max(0);
    let y1 = (c1.y as i32 + r1)
        .min(c2.y as i32 + r2)
        .min(map_h.saturating_sub(1) as i32);
    if x0 > x1 || y0 > y1 {
        return 0;
    }
    let r1_sq = r1 * r1;
    let r2_sq = r2 * r2;
    let mut count = 0u32;
    for ty in y0..=y1 {
        let dy1 = ty - c1.y as i32;
        let dy2 = ty - c2.y as i32;
        let dy1_sq = dy1 * dy1;
        let dy2_sq = dy2 * dy2;
        for tx in x0..=x1 {
            let dx1 = tx - c1.x as i32;
            let dx2 = tx - c2.x as i32;
            if dx1 * dx1 + dy1_sq <= r1_sq && dx2 * dx2 + dy2_sq <= r2_sq {
                count = count.saturating_add(1);
            }
        }
    }
    count
}

/// Escalating tension bonus for an active border dispute based on its age in ticks.
pub fn border_dispute_tension_bonus(age: u64) -> i16 {
    if age >= 180 {
        40
    } else if age >= 60 {
        28
    } else {
        18
    }
}

/// Recompute overlapping rival sovereign `LandClaim`s, mark `is_contested`, update `world.border_disputes`,
/// and emit a Notable `CitizenMilestone` (`border_dispute_opened`) for each newly opened dispute.
pub fn refresh_border_disputes(world: &mut WorldState, bus: &mut EventBus, tick: u64) {
    let prev_map: BTreeMap<(u32, u32), (u32, u64)> = world
        .border_disputes
        .iter()
        .map(|d| {
            let key = (d.claim_a_id.min(d.claim_b_id), d.claim_a_id.max(d.claim_b_id));
            (key, (d.id, d.opened_tick))
        })
        .collect();
    let mut next_dispute_id = world
        .border_disputes
        .iter()
        .map(|d| d.id)
        .max()
        .unwrap_or(0);

    for cl in &mut world.land_claims {
        cl.is_contested = false;
        cl.contested_by = None;
    }

    let map_w = if world.worldmap.width > 0 {
        world.worldmap.width
    } else {
        256
    };
    let map_h = if world.worldmap.height > 0 {
        world.worldmap.height
    } else {
        256
    };

    let n = world.land_claims.len();
    let mut contested_marks: Vec<(usize, ActorId)> = Vec::new();
    let mut next_disputes: Vec<BorderDispute> = Vec::new();
    let mut newly_opened: Vec<BorderDispute> = Vec::new();

    for i in 0..n {
        for j in (i + 1)..n {
            let c1 = &world.land_claims[i];
            let c2 = &world.land_claims[j];
            if c1.actor_id == c2.actor_id {
                continue;
            }
            let dx = c1.x as i64 - c2.x as i64;
            let dy = c1.y as i64 - c2.y as i64;
            let r_sum = (c1.radius as i64) + (c2.radius as i64);
            if dx * dx + dy * dy < r_sum * r_sum {
                contested_marks.push((i, c2.actor_id));
                contested_marks.push((j, c1.actor_id));

                let overlap = claim_overlap_tiles(c1, c2, map_w, map_h).max(1);
                let mx = ((c1.x as u32 + c2.x as u32) / 2) as u16;
                let my = ((c1.y as u32 + c2.y as u32) / 2) as u16;
                let (claim_a_id, claim_b_id, actor_a, actor_b) = if c1.id <= c2.id {
                    (c1.id, c2.id, c1.actor_id, c2.actor_id)
                } else {
                    (c2.id, c1.id, c2.actor_id, c1.actor_id)
                };
                let key = (claim_a_id, claim_b_id);
                let (dispute_id, opened_tick, is_new) = if let Some(&(old_id, old_tick)) =
                    prev_map.get(&key)
                {
                    (old_id, old_tick, false)
                } else {
                    next_dispute_id = next_dispute_id.saturating_add(1);
                    (next_dispute_id, tick, true)
                };

                let age = tick.saturating_sub(opened_tick);
                let tension_bonus = border_dispute_tension_bonus(age);
                let dispute = BorderDispute {
                    id: dispute_id,
                    claim_a_id,
                    claim_b_id,
                    actor_a,
                    actor_b,
                    x: mx,
                    y: my,
                    overlap_tiles: overlap,
                    opened_tick,
                    tension_bonus,
                };
                if is_new {
                    newly_opened.push(dispute.clone());
                }
                next_disputes.push(dispute);
            }
        }
    }

    for (idx, rival) in contested_marks {
        world.land_claims[idx].is_contested = true;
        if world.land_claims[idx].contested_by.is_none() {
            world.land_claims[idx].contested_by = Some(rival);
        }
    }
    world.border_disputes = next_disputes;

    for d in newly_opened {
        let primary_ent = world
            .graph
            .actor_capital_region(d.actor_a)
            .or_else(|| world.graph.actor_regions(d.actor_a).into_iter().next())
            .unwrap_or(d.actor_a);
        let name_a = world
            .graph
            .actors
            .get(&d.actor_a)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| d.actor_a.to_string());
        let name_b = world
            .graph
            .actors
            .get(&d.actor_b)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| d.actor_b.to_string());
        let summary = format!(
            "Border dispute #{} opened between {} and {} at ({},{}) ({} overlapping tiles)",
            d.id, name_a, name_b, d.x, d.y, d.overlap_tiles
        );
        bus.emit(
            tick,
            "worldmap_v2",
            EventKind::CitizenMilestone,
            primary_ent,
            vec![d.actor_a, d.actor_b],
            serde_json::json!({
                "kind": "border_dispute_opened",
                "dispute_id": d.id,
                "claim_a_id": d.claim_a_id,
                "claim_b_id": d.claim_b_id,
                "actor_a": d.actor_a,
                "actor_b": d.actor_b,
                "x": d.x,
                "y": d.y,
                "overlap_tiles": d.overlap_tiles,
                "tension_bonus": d.tension_bonus,
                "summary": summary,
            }),
            ChronicleTier::Notable,
        );
    }
}

fn pick_pioneer_settlers(
    world: &WorldState,
    from_rid: RegionId,
    count: usize,
    min_keep: usize,
) -> Result<Vec<u32>, String> {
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

    let total_alive = world
        .people
        .iter()
        .filter(|p| p.alive && p.region_id == from_rid)
        .count();
    if total_alive < count + min_keep {
        return Err(format!(
            "origin region {from_rid} needs at least {} living citizens ({count} settlers + {min_keep} remaining; have {total_alive})",
            count + min_keep
        ));
    }

    let mut wp_remaining: BTreeMap<u32, usize> = world
        .workplaces
        .iter()
        .filter(|wp| wp.region_id == from_rid)
        .map(|wp| (wp.id, wp.worker_ids.len()))
        .collect();

    let mut unassigned: Vec<u32> = Vec::new();
    let mut employed: Vec<(u32, u32)> = Vec::new();
    for p in &world.people {
        if !p.alive || p.region_id != from_rid || busy_ids.contains(&p.id) {
            continue;
        }
        if let Some(wid) = p.workplace_id {
            employed.push((p.id, wid));
        } else {
            unassigned.push(p.id);
        }
    }
    unassigned.sort_unstable();
    employed.sort_by_key(|&(pid, _)| pid);

    let mut chosen: Vec<u32> = Vec::with_capacity(count);
    let mut deferred_last: Vec<u32> = Vec::new();

    for pid in unassigned {
        if chosen.len() >= count {
            break;
        }
        chosen.push(pid);
    }
    for (pid, wid) in employed {
        if chosen.len() >= count {
            break;
        }
        let rem = wp_remaining.get(&wid).copied().unwrap_or(0);
        if rem > 1 {
            chosen.push(pid);
            wp_remaining.insert(wid, rem - 1);
        } else {
            deferred_last.push(pid);
        }
    }
    for pid in deferred_last {
        if chosen.len() >= count {
            break;
        }
        chosen.push(pid);
    }

    if chosen.len() < count {
        return Err(format!(
            "not enough available non-deployed citizens in {from_rid} (need {count}, available {})",
            chosen.len()
        ));
    }

    Ok(chosen)
}

/// Strictly conserved transfer of `amount_coin` from `actor_id`'s sovereign treasury into
/// living citizens' `coin_savings` (capped at 500.0 per citizen). Prefers `preferred_ids`
/// (e.g. pioneer settlers), spilling to other living citizens in `region_id` (then owned
/// regions) if needed. Only actually absorbed cents are deducted from the treasury.
fn recycle_treasury_coin_to_citizens(
    world: &mut WorldState,
    actor_id: ActorId,
    region_id: RegionId,
    preferred_ids: Option<&[u32]>,
    amount_coin: f64,
) -> f64 {
    if amount_coin <= 0.0 {
        return 0.0;
    }
    let avail = world
        .currencies
        .get(&actor_id)
        .map(|c| c.treasury_coin.max(0.0))
        .unwrap_or(0.0);
    let mut rem_cents = ((amount_coin.min(avail)).max(0.0) * 100.0).round() as i64;
    if rem_cents <= 0 {
        return 0.0;
    }

    const CAP_CENTS: i64 = 50_000; // 500.00 coin cap per citizen
    let mut paid_cents: i64 = 0;

    let distribute = |world: &mut WorldState,
                      indices: &[usize],
                      rem: &mut i64,
                      paid: &mut i64| {
        for _ in 0..3 {
            if *rem <= 0 {
                break;
            }
            let eligible: Vec<usize> = indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let cur = (world.people[idx].coin_savings.max(0.0) * 100.0).round() as i64;
                    cur < CAP_CENTS
                })
                .collect();
            if eligible.is_empty() {
                break;
            }
            let n = eligible.len() as i64;
            let base = *rem / n;
            let extra = *rem % n;
            let mut pass_paid = 0i64;
            for (k, idx) in eligible.into_iter().enumerate() {
                let share = base + if (k as i64) < extra { 1 } else { 0 };
                if share <= 0 {
                    continue;
                }
                let p = &mut world.people[idx];
                let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                let headroom = (CAP_CENTS - cur_cents).max(0);
                let add = share.min(headroom);
                if add > 0 {
                    p.coin_savings = ((cur_cents + add) as f64) / 100.0;
                    *paid += add;
                    pass_paid += add;
                }
            }
            *rem = (*rem - pass_paid).max(0);
            if pass_paid == 0 {
                break;
            }
        }
    };

    if let Some(pref) = preferred_ids {
        let pref_set: BTreeSet<u32> = pref.iter().copied().collect();
        let mut pref_list: Vec<(u32, usize)> = world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && pref_set.contains(&p.id))
            .map(|(idx, p)| (p.id, idx))
            .collect();
        pref_list.sort_by_key(|&(pid, _)| pid);
        let pref_idx: Vec<usize> = pref_list.into_iter().map(|(_, i)| i).collect();
        if !pref_idx.is_empty() {
            distribute(world, &pref_idx, &mut rem_cents, &mut paid_cents);
        }
    }

    if rem_cents > 0 {
        let mut local_list: Vec<(u32, usize)> = world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && p.region_id == region_id)
            .map(|(idx, p)| (p.id, idx))
            .collect();
        local_list.sort_by_key(|&(pid, _)| pid);
        let local_idx: Vec<usize> = local_list.into_iter().map(|(_, i)| i).collect();
        if !local_idx.is_empty() {
            distribute(world, &local_idx, &mut rem_cents, &mut paid_cents);
        }
    }

    if rem_cents > 0 {
        let own_regs: BTreeSet<RegionId> = world.graph.actor_regions(actor_id).into_iter().collect();
        let mut realm_list: Vec<(u32, usize)> = world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && own_regs.contains(&p.region_id))
            .map(|(idx, p)| (p.id, idx))
            .collect();
        realm_list.sort_by_key(|&(pid, _)| pid);
        let realm_idx: Vec<usize> = realm_list.into_iter().map(|(_, i)| i).collect();
        if !realm_idx.is_empty() {
            distribute(world, &realm_idx, &mut rem_cents, &mut paid_cents);
        }
    }

    if paid_cents > 0 {
        if let Some(curr) = world.currencies.get_mut(&actor_id) {
            let cur_cents = (curr.treasury_coin.max(0.0) * 100.0).round() as i64;
            curr.treasury_coin = ((cur_cents - paid_cents).max(0) as f64) / 100.0;
        }
    }
    (paid_cents as f64) / 100.0
}

#[allow(clippy::too_many_arguments)]
fn dispatch_pioneer_convoy(
    world: &mut WorldState,
    bus: &mut EventBus,
    tick: u64,
    actor_id: ActorId,
    from_rid: RegionId,
    kind: PioneerKind,
    target_name: String,
    target_x: u16,
    target_y: u16,
    settler_ids: Vec<u32>,
    timber: u32,
    stone: u32,
    tools: u32,
    food: u32,
    coin_cost: f64,
) -> u32 {
    let settler_set: BTreeSet<u32> = settler_ids.iter().copied().collect();
    for wp in &mut world.workplaces {
        if wp.region_id == from_rid {
            wp.worker_ids.retain(|id| !settler_set.contains(id));
        }
    }
    for p in &mut world.people {
        if p.alive && settler_set.contains(&p.id) {
            p.workplace_id = None;
            p.activity_label = format!("Pioneering toward {target_name}");
            p.log_event(
                tick,
                format!("Departed {from_rid} as pioneer for {target_name}"),
            );
        }
    }

    {
        let inv = world.region_inventories.entry(from_rid).or_default();
        inv.take_up_to(CommodityKind::Timber, timber);
        inv.take_up_to(CommodityKind::Stone, stone);
        inv.take_up_to(CommodityKind::Tools, tools);
        let bread_taken = inv.take_up_to(CommodityKind::Bread, food);
        let grain_rem = food.saturating_sub(bread_taken);
        inv.take_up_to(CommodityKind::Grain, grain_rem);
    }
    let total_cargo = (timber + stone + tools + food) as u64;
    world.global_conservation.in_transit = world
        .global_conservation
        .in_transit
        .saturating_add(total_cargo);

    if coin_cost > 0.0 {
        let _ = recycle_treasury_coin_to_citizens(
            world,
            actor_id,
            from_rid,
            Some(&settler_ids),
            coin_cost,
        );
    }

    let (ox, oy) = world
        .worldmap
        .settlement_anchor(from_rid)
        .map(|a| (a.x, a.y))
        .unwrap_or((128, 128));
    let route_tiles = four_connected_path((ox, oy), (target_x, target_y));
    let convoy_id = world
        .pioneer_convoys
        .iter()
        .map(|c| c.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    let settler_count = settler_ids.len();
    world.pioneer_convoys.push(PioneerConvoy {
        id: convoy_id,
        actor_id,
        origin_region_id: from_rid,
        kind,
        target_name: target_name.clone(),
        target_x,
        target_y,
        x: ox as f32,
        y: oy as f32,
        settler_person_ids: settler_ids,
        timber,
        stone,
        tools,
        food,
        route_tiles,
        route_idx: 0,
        intercepted: false,
    });

    let origin_name = world
        .graph
        .regions
        .get(&from_rid)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| from_rid.to_string());
    let summary = format!(
        "Dispatched {} pioneer convoy #{convoy_id} ({settler_count} settlers) from {origin_name} toward {target_name} ({target_x},{target_y})",
        kind.label()
    );
    bus.emit(
        tick,
        "worldmap_v2",
        EventKind::CitizenMilestone,
        from_rid,
        vec![actor_id],
        serde_json::json!({
            "kind": "pioneer_dispatched",
            "convoy_id": convoy_id,
            "pioneer_kind": kind.code(),
            "target_name": target_name,
            "target_x": target_x,
            "target_y": target_y,
            "settlers": settler_count,
            "timber": timber,
            "stone": stone,
            "tools": tools,
            "food": food,
            "summary": summary,
        }),
        ChronicleTier::Notable,
    );

    convoy_id
}

fn river_name_for(river_id: u8) -> &'static str {
    match river_id {
        1 => "West Silt River",
        2 => "Central Alkali River",
        _ => "East Glass River",
    }
}

fn assign_settlement_river(map: &ContiguousWorldMap, ax: u16, ay: u16) -> Option<u8> {
    let mut nearest_water: Option<(i32, u16)> = None;
    if map.is_initialized() {
        let max_x = map.width.saturating_sub(1) as i32;
        let max_y = map.height.saturating_sub(1) as i32;
        let x0 = (ax as i32 - 28).clamp(0, max_x);
        let x1 = (ax as i32 + 28).clamp(0, max_x);
        let y0 = (ay as i32 - 28).clamp(0, max_y);
        let y1 = (ay as i32 + 28).clamp(0, max_y);
        let mut ty = y0;
        while ty <= y1 {
            let mut tx = x0;
            while tx <= x1 {
                let ux = tx as u16;
                let uy = ty as u16;
                if map.get_biome(ux, uy) == BIOME_RIVER_WATER {
                    let dx = tx - ax as i32;
                    let dy = ty - ay as i32;
                    let d2 = dx * dx + dy * dy;
                    if d2 <= 28 * 28
                        && nearest_water
                            .map(|(bd, bx)| (d2, ux) < (bd, bx))
                            .unwrap_or(true)
                    {
                        nearest_water = Some((d2, ux));
                    }
                }
                tx += 2;
            }
            ty += 2;
        }
    }

    let (_, rx) = nearest_water?;
    let ref_x = rx as i32;
    let d1 = (ref_x - 68).abs();
    let d2 = (ref_x - 128).abs();
    let d3 = (ref_x - 188).abs();
    if d1 <= d2 && d1 <= d3 {
        Some(1)
    } else if d2 <= d3 {
        Some(2)
    } else {
        Some(3)
    }
}

/// Scale map tile `deposit_richness` around a `ResourceSeam` proportionally to `seam.richness_total`.
fn sync_seam_tile_richness(map: &mut ContiguousWorldMap, seam: &ResourceSeam) {
    if !map.is_initialized() {
        return;
    }
    let max_x = map.width.saturating_sub(1) as i32;
    let max_y = map.height.saturating_sub(1) as i32;
    let x0 = (seam.x as i32 - 6).clamp(0, max_x);
    let x1 = (seam.x as i32 + 6).clamp(0, max_x);
    let y0 = (seam.y as i32 - 6).clamp(0, max_y);
    let y1 = (seam.y as i32 + 6).clamp(0, max_y);
    let baseline = (seam.tiles.max(1) as u32).saturating_mul(500).max(1200);
    let ratio = (seam.richness_total as f64 / baseline as f64).clamp(0.0, 1.0);

    for ty in y0..=y1 {
        for tx in x0..=x1 {
            let ux = tx as u16;
            let uy = ty as u16;
            if map.get_deposit_kind(ux, uy) == seam.kind {
                let scaled = if seam.richness_total == 0 {
                    0u8
                } else {
                    let dist = ((tx - seam.x as i32).abs() + (ty - seam.y as i32).abs()).min(8);
                    let base_tile = (230 - dist * 12).clamp(100, 230) as f64;
                    ((base_tile * ratio).round() as i32).clamp(1, 240) as u8
                };
                map.set_deposit_richness(ux, uy, scaled);
            }
        }
    }
}

/// Recompute connected continental river hydrology (north-to-south upstream -> downstream flow,
/// industrial effluent, agricultural/hydro draw, and waterborne pathogen inflow).
pub fn refresh_river_hydrology(world: &mut WorldState, tick: u64) {
    if !world.worldmap.is_initialized() {
        return;
    }

    let map_w = world.worldmap.width;
    let map_h = world.worldmap.height;

    // Measure approximate length_tiles for each of the 3 north-south rivers
    let mut river_lengths = [0u16; 3];
    for y in 0..map_h {
        let mut seen = [false; 3];
        for x in 0..map_w {
            if world.worldmap.get_biome(x, y) == BIOME_RIVER_WATER {
                let band = if x < 96 {
                    0
                } else if x < 160 {
                    1
                } else {
                    2
                };
                seen[band] = true;
            }
        }
        for b in 0..3 {
            if seen[b] {
                river_lengths[b] = river_lengths[b].saturating_add(1);
            }
        }
    }

    // Group settlements by nearest river (only settlements within 28 tiles of actual river water)
    let mut by_river: BTreeMap<u8, Vec<(RegionId, u16, u16)>> = BTreeMap::new();
    for s in &world.worldmap.settlements {
        if let Some(rid_num) = assign_settlement_river(&world.worldmap, s.x, s.y) {
            by_river.entry(rid_num).or_default().push((s.region_id, s.x, s.y));
        }
    }

    // Precompute per-region active workplace counts & sick citizen counts
    let mut farms_by_reg: BTreeMap<RegionId, u32> = BTreeMap::new();
    let mut pumps_by_reg: BTreeMap<RegionId, u32> = BTreeMap::new();
    let mut foundries_by_reg: BTreeMap<RegionId, u32> = BTreeMap::new();
    let mut oils_by_reg: BTreeMap<RegionId, u32> = BTreeMap::new();
    let mut kilns_by_reg: BTreeMap<RegionId, u32> = BTreeMap::new();
    for wp in &world.workplaces {
        if wp.worker_ids.is_empty() {
            continue;
        }
        match wp.kind {
            WorkplaceKind::FarmPlot => {
                *farms_by_reg.entry(wp.region_id).or_insert(0) += 1;
            }
            WorkplaceKind::WellPump => {
                *pumps_by_reg.entry(wp.region_id).or_insert(0) += 1;
            }
            WorkplaceKind::Foundry => {
                *foundries_by_reg.entry(wp.region_id).or_insert(0) += 1;
            }
            WorkplaceKind::OilDerrick => {
                *oils_by_reg.entry(wp.region_id).or_insert(0) += 1;
            }
            WorkplaceKind::Kiln => {
                *kilns_by_reg.entry(wp.region_id).or_insert(0) += 1;
            }
            _ => {}
        }
    }

    let mut sick_by_reg: BTreeMap<RegionId, (u32, u16)> = BTreeMap::new();
    for p in &world.people {
        if p.alive && p.infection_stage == InfectionStage::Symptomatic {
            let entry = sick_by_reg.entry(p.region_id).or_insert((0, 0));
            entry.0 += 1;
            if entry.1 == 0 && p.infection_strain != 0 {
                entry.1 = p.infection_strain;
            }
        }
    }

    let fallback_strain_id = world.pathogen_strains.keys().next().copied().unwrap_or(0);
    let mut new_hydro: Vec<RiverHydrologyState> = Vec::with_capacity(3);
    let mut new_metrics: BTreeMap<RegionId, RegionRiverMetrics> = BTreeMap::new();

    for river_id in 1..=3u8 {
        let rname = river_name_for(river_id).to_string();
        let mut nodes = by_river.remove(&river_id).unwrap_or_default();
        // Order strictly upstream (north, lowest y) -> downstream (south, highest y)
        nodes.sort_by_key(|&(rid, x, y)| (y, x, rid));

        let mut flow = 1.0_f64;
        let mut effluent = 0.0_f64;
        let mut pathogen_inflow = 0.0_f64;
        let mut upstream_draw = 0.0_f64;
        let mut carried_strain: u16 = 0;
        let mut prev_y: Option<u16> = None;

        let mut affected_regions: Vec<RegionId> = Vec::with_capacity(nodes.len());
        let mut eff_sum = 0.0_f64;
        let mut sal_sum = 0.0_f64;

        for (rid, ax, ay) in nodes {
            if let Some(py) = prev_y {
                let dy = ay.saturating_sub(py) as f64;
                let eff_dil = (1.0 - dy * 0.0012).clamp(0.75, 1.0);
                let path_dil = (1.0 - dy * 0.0015).clamp(0.70, 1.0);
                effluent = round2(effluent * eff_dil);
                pathogen_inflow = round2(pathogen_inflow * path_dil);
            }
            prev_y = Some(ay);

            let incoming_flow = round2(flow.clamp(0.15, 1.0));
            let incoming_effluent = round2(effluent.clamp(0.0, 2.0));
            let incoming_draw = round2(upstream_draw.clamp(0.0, 1.0));
            let incoming_pathogen = round2(pathogen_inflow.clamp(0.0, 1.0));
            let river_pos_pct = (((ay as u32) * 100) / map_h.saturating_sub(1).max(1) as u32)
                .min(100) as u8;

            new_metrics.insert(
                rid,
                RegionRiverMetrics {
                    region_id: rid,
                    river_id,
                    river_name: rname.clone(),
                    river_pos_pct,
                    water_flow: incoming_flow,
                    effluent: incoming_effluent,
                    upstream_draw: incoming_draw,
                    pathogen_inflow: incoming_pathogen,
                },
            );
            affected_regions.push(rid);

            // Apply gentle physical downstream effects on non-initial refreshes
            if tick > 1 {
                let max_x_i = map_w.saturating_sub(1) as i32;
                let max_y_i = map_h.saturating_sub(1) as i32;
                if incoming_effluent > 0.22 {
                    let sal_bump = ((incoming_effluent * 4.0).round() as u8).clamp(1, 4);
                    let x0 = (ax as i32 - 6).clamp(0, max_x_i);
                    let x1 = (ax as i32 + 6).clamp(0, max_x_i);
                    let y0 = (ay as i32 - 6).clamp(0, max_y_i);
                    let y1 = (ay as i32 + 6).clamp(0, max_y_i);
                    let mut ty = y0;
                    while ty <= y1 {
                        let mut tx = x0;
                        while tx <= x1 {
                            let ux = tx as u16;
                            let uy = ty as u16;
                            if world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER {
                                let ns = world
                                    .worldmap
                                    .get_salinity(ux, uy)
                                    .saturating_add(sal_bump)
                                    .min(220);
                                let nf = world
                                    .worldmap
                                    .get_fertility(ux, uy)
                                    .saturating_sub(1)
                                    .max(15);
                                world.worldmap.set_salinity(ux, uy, ns);
                                world.worldmap.set_fertility(ux, uy, nf);
                            }
                            tx += 2;
                        }
                        ty += 2;
                    }
                    if let Some(bio) = world.biospheres.get_mut(&rid) {
                        let bio_salt = ((incoming_effluent * 5.0).round() as u8).clamp(1, 4);
                        for cell in &mut bio.cells {
                            if cell.water >= 120 {
                                cell.salt = cell.salt.saturating_add(bio_salt).min(220);
                            }
                        }
                    }
                }

                if incoming_flow < 0.72 {
                    let x0 = (ax as i32 - 6).clamp(0, max_x_i);
                    let x1 = (ax as i32 + 6).clamp(0, max_x_i);
                    let y0 = (ay as i32 - 6).clamp(0, max_y_i);
                    let y1 = (ay as i32 + 6).clamp(0, max_y_i);
                    let mut ty = y0;
                    while ty <= y1 {
                        let mut tx = x0;
                        while tx <= x1 {
                            let ux = tx as u16;
                            let uy = ty as u16;
                            if world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER {
                                let ns = world
                                    .worldmap
                                    .get_salinity(ux, uy)
                                    .saturating_add(1)
                                    .min(220);
                                let nw = world
                                    .worldmap
                                    .get_water(ux, uy)
                                    .saturating_sub(2)
                                    .max(15);
                                world.worldmap.set_salinity(ux, uy, ns);
                                world.worldmap.set_water(ux, uy, nw);
                            }
                            tx += 2;
                        }
                        ty += 2;
                    }
                    if let Some(bio) = world.biospheres.get_mut(&rid) {
                        for cell in &mut bio.cells {
                            if cell.water >= 135 {
                                cell.salt = cell.salt.saturating_add(1).min(220);
                            }
                        }
                    }
                }

                if incoming_pathogen > 0.15 {
                    let seed_strain = if carried_strain != 0 {
                        carried_strain
                    } else {
                        fallback_strain_id
                    };
                    if seed_strain != 0 {
                        if let Some(bio) = world.biospheres.get_mut(&rid) {
                            let bw = bio.width;
                            let bh = bio.height;
                            for sx in 10..14u8 {
                                if sx < bw && 20 < bh {
                                    let cell = bio.get_mut(sx, 20);
                                    if cell.water >= 120 {
                                        if cell.pathogen_id == 0 {
                                            cell.pathogen_id = seed_strain;
                                        }
                                        cell.pathogen_load = cell.pathogen_load.max(12);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Compute this settlement's own draw, effluent, and pathogen discharge for downstream cities
            let farms = farms_by_reg.get(&rid).copied().unwrap_or(0);
            let pumps = pumps_by_reg.get(&rid).copied().unwrap_or(0);
            let has_dynamo = world
                .power_grids
                .get(&rid)
                .map(|g| g.generated_watts > 0)
                .unwrap_or(false) as u32;
            let foundries = foundries_by_reg.get(&rid).copied().unwrap_or(0);
            let oils = oils_by_reg.get(&rid).copied().unwrap_or(0);
            let kilns = kilns_by_reg.get(&rid).copied().unwrap_or(0);
            let (sick_cnt, local_strain) = sick_by_reg.get(&rid).copied().unwrap_or((0, 0));

            let local_draw =
                ((farms as f64) * 0.03 + (pumps as f64) * 0.02 + (has_dynamo as f64) * 0.05)
                    .min(0.35);
            let local_effluent =
                ((foundries as f64) * 0.14 + (oils as f64) * 0.16 + (kilns as f64) * 0.08)
                    .min(0.90);
            let local_pathogen = ((sick_cnt as f64) * 0.04).min(0.60);

            if local_strain != 0 {
                carried_strain = local_strain;
            }
            upstream_draw = (upstream_draw + local_draw).min(1.0);
            flow = (flow - local_draw).clamp(0.15, 1.0);
            effluent = (effluent + local_effluent).min(2.0);
            pathogen_inflow = (pathogen_inflow + local_pathogen).min(1.0);

            eff_sum += incoming_effluent + local_effluent * 0.5;
            sal_sum += (world.worldmap.get_salinity(ax, ay) as f64) / 255.0;
        }

        let cnt = affected_regions.len().max(1) as f64;
        new_hydro.push(RiverHydrologyState {
            river_id,
            name: rname,
            length_tiles: river_lengths[(river_id - 1) as usize].max(1),
            headwater_flow: 1.0,
            avg_effluent: round2(eff_sum / cnt),
            avg_salinity: round2(sal_sum / cnt),
            affected_regions,
        });
    }

    world.river_hydrology = new_hydro;
    world.region_river_metrics = new_metrics;
}

fn actor_knows_tech_domain(
    world: &WorldState,
    aid: ActorId,
    rid: RegionId,
    domain: TechDomain,
) -> bool {
    world.tech_blueprints.iter().any(|bp| {
        bp.domain == domain
            && (bp.origin_actor_id == Some(aid)
                || bp.known_by_actors.contains(&aid)
                || bp.origin_region_id == rid)
    })
}

/// Phase 4 (A5): Apply physical River Sluice Dam hydrology shifts (upstream boost, downstream flow cut,
/// and foreign water-rights grievances). Runs every 6 ticks and immediately after river hydrology refreshes.
pub fn apply_river_dam_effects(world: &mut WorldState, bus: &mut EventBus, tick: u64) {
    if world.river_dams.is_empty() {
        return;
    }
    let dam_rids: Vec<RegionId> = world.river_dams.keys().copied().collect();
    for dam_rid in dam_rids {
        if let Some(new_owner) = world
            .graph
            .region_controller
            .get(&dam_rid)
            .copied()
            .flatten()
        {
            if let Some(d) = world.river_dams.get_mut(&dam_rid) {
                d.owner_actor = new_owner;
            }
        }
        let Some(dam) = world.river_dams.get(&dam_rid).cloned() else {
            continue;
        };
        let integrity = dam.integrity.clamp(0.1, 1.0);
        let up_step = (dam.upstream_bonus * integrity * 0.50).clamp(0.03, 0.25);
        let down_step = (dam.downstream_cut * integrity * 0.50).clamp(0.05, 0.28);

        let dam_river_info = world
            .region_river_metrics
            .get(&dam_rid)
            .map(|rm| (rm.river_id, rm.river_pos_pct));
        if let Some(rm) = world.region_river_metrics.get_mut(&dam_rid) {
            rm.water_flow = round2((rm.water_flow + up_step).min(1.45));
        }

        // Gather downstream regions: same river with greater river_pos_pct, plus lower-elevation river neighbors.
        let mut downstream: BTreeSet<RegionId> = BTreeSet::new();
        if let Some((river_id, dam_pos)) = dam_river_info {
            for (&rid, rm) in &world.region_river_metrics {
                if rid != dam_rid && rm.river_id == river_id && rm.river_pos_pct > dam_pos {
                    downstream.insert(rid);
                }
            }
        }
        if world.worldmap.is_initialized() {
            if let Some(dam_anchor) = world.worldmap.settlement_anchor(dam_rid) {
                let dam_elev = world.worldmap.get_elevation(dam_anchor.x, dam_anchor.y);
                for nrid in world.graph.neighbor_regions(dam_rid) {
                    if nrid == dam_rid || !world.region_river_metrics.contains_key(&nrid) {
                        continue;
                    }
                    if let Some(na) = world.worldmap.settlement_anchor(nrid) {
                        let n_elev = world.worldmap.get_elevation(na.x, na.y);
                        if n_elev < dam_elev {
                            downstream.insert(nrid);
                        }
                    }
                }
            }
        }

        for down_rid in downstream {
            let new_flow = if let Some(rm) = world.region_river_metrics.get_mut(&down_rid) {
                rm.water_flow = round2((rm.water_flow - down_step).max(0.20));
                rm.upstream_draw = round2((rm.upstream_draw + 0.05).min(1.0));
                rm.water_flow
            } else {
                continue;
            };

            let down_owner = world
                .graph
                .region_controller
                .get(&down_rid)
                .copied()
                .flatten();
            if down_owner.is_some() && down_owner != Some(dam.owner_actor) {
                if let Some(ideo) = world.region_ideologies.get_mut(&down_rid) {
                    ideo.tension_score = ideo.tension_score.saturating_add(3).min(100);
                    if !ideo.drift_summary.contains("water-rights") {
                        if ideo.drift_summary.is_empty() {
                            ideo.drift_summary = "Upstream dam water-rights grievance".to_string();
                        } else {
                            ideo.drift_summary
                                .push_str("; Upstream dam water-rights grievance");
                        }
                    }
                }
                if tick.saturating_sub(dam.built_tick) <= 6 || tick % 24 == 0 {
                    let up_name = world
                        .graph
                        .regions
                        .get(&dam_rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| dam_rid.to_string());
                    let down_name = world
                        .graph
                        .regions
                        .get(&down_rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| down_rid.to_string());
                    let mut secondary = vec![dam_rid, dam.owner_actor];
                    if let Some(da) = down_owner {
                        secondary.push(da);
                    }
                    bus.emit(
                        tick,
                        "worldmap_v2",
                        EventKind::AquiferShifted,
                        down_rid,
                        secondary,
                        serde_json::json!({
                            "kind": "river_dam_dispute",
                            "dam_region": dam_rid,
                            "downstream_region": down_rid,
                            "water_flow": new_flow,
                            "summary": format!(
                                "Upstream sluice dam at {up_name} restricted river flow to {down_name} (flow={new_flow:.2}), inflaming water-rights grievances"
                            ),
                        }),
                        ChronicleTier::Notable,
                    );
                }
            }
        }
    }
}

/// Phase 4 (A5): Organic corridor transport tier progression every 24 ticks once trade routes mature
/// (`tick >= 192`) and surplus materials & tech allow; sovereigns may also invest earlier via `! upgrade_corridor`.
fn step_organic_corridor_upgrades(world: &mut WorldState, bus: &mut EventBus, tick: u64) {
    if tick < 192 || world.worldmap.corridors.is_empty() {
        return;
    }
    let corridor_count = world.worldmap.corridors.len();
    for idx in 0..corridor_count {
        let (from_rid, to_rid, cur_tier, has_bridge) = {
            let c = &world.worldmap.corridors[idx];
            let bridge = c
                .tiles
                .iter()
                .any(|&(x, y)| world.worldmap.get_structure(x, y) == STRUCT_BRIDGE);
            (c.from_region, c.to_region, c.tier, bridge)
        };
        if cur_tier >= 4 {
            continue;
        }
        let from_owner = world
            .graph
            .region_controller
            .get(&from_rid)
            .copied()
            .flatten();
        let to_owner = world
            .graph
            .region_controller
            .get(&to_rid)
            .copied()
            .flatten();
        let active_trade = world.trade_convoys.iter().any(|cv| {
            !cv.intercepted
                && ((cv.origin_region_id == from_rid && cv.dest_region_id == to_rid)
                    || (cv.origin_region_id == to_rid && cv.dest_region_id == from_rid))
        });
        let eligible_endpoints = (from_owner.is_some() && to_owner.is_some())
            || ((from_owner.is_some() || to_owner.is_some()) && active_trade);
        if !eligible_endpoints {
            continue;
        }
        let Some((pay_rid, pay_actor)) = from_owner
            .map(|a| (from_rid, a))
            .or_else(|| to_owner.map(|a| (to_rid, a)))
        else {
            continue;
        };

        let next_tier = cur_tier + 1;
        let (mat, qty, prereq_ok) = match next_tier {
            1 => (CommodityKind::Stone, 14u32, true),
            2 => {
                let on_river = has_bridge
                    || world.region_river_metrics.contains_key(&from_rid)
                    || world.region_river_metrics.contains_key(&to_rid);
                (CommodityKind::Timber, 12u32, on_river)
            }
            3 => (
                CommodityKind::IronIngot,
                8u32,
                actor_knows_tech_domain(world, pay_actor, pay_rid, TechDomain::SteamPower),
            ),
            4 => (
                CommodityKind::CopperWire,
                5u32,
                actor_knows_tech_domain(world, pay_actor, pay_rid, TechDomain::ElectricalGrid),
            ),
            _ => continue,
        };
        if !prereq_ok {
            continue;
        }
        let took = world
            .region_inventories
            .get_mut(&pay_rid)
            .map(|inv| {
                if inv.try_take(mat, qty) {
                    inv.consumed_total = inv.consumed_total.saturating_add(qty as u64);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if !took {
            continue;
        }

        world.global_conservation.sunk_consumed = world
            .global_conservation
            .sunk_consumed
            .saturating_add(qty as u64);
        world.worldmap.corridors[idx].tier = next_tier;

        let from_name = world
            .graph
            .regions
            .get(&from_rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| from_rid.to_string());
        let to_name = world
            .graph
            .regions
            .get(&to_rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| to_rid.to_string());
        let tier_name = corridor_tier_name(next_tier);
        bus.emit(
            tick,
            "worldmap_v2",
            EventKind::CitizenMilestone,
            from_rid,
            vec![pay_actor, to_rid],
            serde_json::json!({
                "kind": "corridor_upgraded",
                "from_region": from_rid,
                "to_region": to_rid,
                "tier": next_tier,
                "tier_name": tier_name,
                "speed_mult": corridor_tier_speed_mult(next_tier),
                "summary": format!(
                    "Corridor {from_name}–{to_name} upgraded organically to tier {next_tier} ({tier_name}) using {qty} {}",
                    mat.label()
                ),
            }),
            ChronicleTier::Minor,
        );
        break;
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn is_dense_building(s: u8) -> bool {
    matches!(
        s,
        STRUCT_SETTLEMENT_HALL
            | STRUCT_HOUSE
            | STRUCT_GRANARY
            | STRUCT_WORKSHOP
            | STRUCT_KILN
            | STRUCT_BAZAAR
            | STRUCT_WELL_PUMP
            | STRUCT_MINE_SHAFT
            | STRUCT_QUARRY_PIT
            | STRUCT_SAWMILL
            | STRUCT_OIL_DERRICK
    )
}

fn biome_water_bounds(biome: u8) -> (u8, u8, u8) {
    // (min_water, equilibrium, max_water)
    match biome {
        BIOME_ALLUVIAL_PLAIN => (85, 145, 225),
        BIOME_HARDWOOD_FOREST => (75, 130, 210),
        BIOME_GRASSLAND_PASTURE => (55, 105, 190),
        BIOME_HIGHLAND_STONE => (30, 65, 135),
        BIOME_ARID_OIL_BASIN => (12, 34, 105),
        BIOME_COASTAL_MARSH => (145, 195, 238),
        BIOME_ANCIENT_RUIN_FIELD => (20, 52, 135),
        _ => (40, 100, 200),
    }
}

/// Contiguous 256x256 Far-Future Earth living world simulation module.
/// Runs strided chunk ecology/hydrology, livestock herd movement, controller sync,
/// and organic settlement expansion onto the contiguous tile grid.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct WorldmapV2Module;

impl SimModule for WorldmapV2Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "worldmap_v2".to_string(),
            slot: Some("worldmap".to_string()),
            phase: TickPhase::Environment,
            depends_on: vec!["biosphere_ca.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "worldmap.herds".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "herds".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "worldmap.structures".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "tiles".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "scout".into(),
                    summary: "Dispatch a ranging scout party across the 256x256 world (region?, dir?|target_x,target_y)".into(),
                },
                OrderVerbSpec {
                    verb: "build_corridor".into(),
                    summary: "Blaze a 4-connected road and river-bridge corridor to a known region (from, to)".into(),
                },
                OrderVerbSpec {
                    verb: "prospect".into(),
                    summary: "Sink a deep-prospecting shaft on a nearby seam to unlock deeper strata (region?)".into(),
                },
                OrderVerbSpec {
                    verb: "claim_seam".into(),
                    summary: "Establish an extraction outpost on a discovered wilderness resource seam (seam_id)".into(),
                },
                OrderVerbSpec {
                    verb: "claim_land".into(),
                    summary: "Claim wilderness territory around (x, y) (x, y, radius?, name?)".into(),
                },
                OrderVerbSpec {
                    verb: "renounce_claim".into(),
                    summary: "Peacefully withdraw an owned non-capital frontier land claim to defuse a border dispute (claim_id|name)".into(),
                },
                OrderVerbSpec {
                    verb: "land_rights".into(),
                    summary: "Enact regional land tenure charter (region?, tenure: commons|freehold|guild_charter|crown_lease)".into(),
                },
                OrderVerbSpec {
                    verb: "found_city".into(),
                    summary: "Dispatch a pioneer convoy to found a new sovereign frontier city (x, y, name?, from?)".into(),
                },
                OrderVerbSpec {
                    verb: "found_fob".into(),
                    summary: "Dispatch a pioneer convoy to build a fortified forward operating base (x, y, name?, from?)".into(),
                },
                OrderVerbSpec {
                    verb: "build_dam".into(),
                    summary: "Construct a River Sluice Dam on an owned region using 8 Stone and 6 Timber (region?)".into(),
                },
                OrderVerbSpec {
                    verb: "breach_dam".into(),
                    summary: "Breach and remove an existing River Sluice Dam in an owned or contested region (region?)".into(),
                },
                OrderVerbSpec {
                    verb: "upgrade_corridor".into(),
                    summary: "Upgrade an existing road corridor's transport tier using physical materials (from, to)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        if !ctx.world.worldmap.is_initialized() {
            sim_core::generate_contiguous_worldmap(ctx.world);
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        if !ctx.world.worldmap.is_initialized() {
            return;
        }

        let tick = ctx.tick;
        let seed = ctx.world.seed;
        let season = ctx.world.season();

        // 1. Sync settlement controllers with world.graph.region_controller
        let mut controller_changes: Vec<(RegionId, Option<ActorId>)> = Vec::new();
        for s in &ctx.world.worldmap.settlements {
            let graph_owner = ctx
                .world
                .graph
                .region_controller
                .get(&s.region_id)
                .copied()
                .flatten();
            if s.controller_actor != graph_owner {
                controller_changes.push((s.region_id, graph_owner));
            }
        }
        if !controller_changes.is_empty() {
            let wm = &mut ctx.world.worldmap;
            for &(rid, new_owner) in &controller_changes {
                if let Some(s) = wm.settlements.iter_mut().find(|s| s.region_id == rid) {
                    s.controller_actor = new_owner;
                }
                let reg_u16 = rid.0 as u16;
                let owner_u16 = new_owner.map(|a| a.0 as u16).unwrap_or(0);
                for ch in &mut wm.chunks {
                    let mut touched = false;
                    for i in 0..ch.controller_region.len().min(CHUNK_TILE_COUNT) {
                        if ch.controller_region[i] == reg_u16 && ch.owner_actor[i] != owner_u16 {
                            ch.owner_actor[i] = owner_u16;
                            touched = true;
                        }
                    }
                    if touched {
                        ch.dirty = true;
                    }
                }
                let chunks_x = wm.chunks_x;
                let chunks = &wm.chunks;
                for herd in &mut wm.herds {
                    let (ci, li) =
                        ContiguousWorldMap::tile_index(herd.home_x, herd.home_y, chunks_x);
                    if let Some(ch) = chunks.get(ci) {
                        if li < ch.controller_region.len() && ch.controller_region[li] == reg_u16 {
                            herd.domesticated_by = new_owner;
                        }
                    }
                }
            }
        }

        // 2. Strided chunk ecology & hydrology refresh (16 chunks/tick => full 256-chunk sweep every 16 ticks)
        let total_chunks = ctx.world.worldmap.chunks.len();
        if total_chunks > 0 {
            let chunks_per_tick = 16usize.min(total_chunks);
            let start_chunk = ((tick as usize) * chunks_per_tick) % total_chunks;
            let row_stride = WORLD_CHUNK_SIZE as usize;

            for offset in 0..chunks_per_tick {
                let ci = (start_chunk + offset) % total_chunks;
                let ch = &mut ctx.world.worldmap.chunks[ci];
                if !ch.active {
                    continue;
                }

                let biome = &ch.biome;
                let structure = &ch.structure;
                let water = &mut ch.water;
                let fertility = &mut ch.fertility;
                let salinity = &mut ch.salinity;
                let vegetation = &mut ch.vegetation;

                let tile_len = biome
                    .len()
                    .min(structure.len())
                    .min(water.len())
                    .min(fertility.len())
                    .min(salinity.len())
                    .min(vegetation.len())
                    .min(CHUNK_TILE_COUNT);

                let mut chunk_changed = false;

                for li in 0..tile_len {
                    let b = biome[li];
                    if b == BIOME_RIVER_WATER {
                        if water[li] != 245 {
                            water[li] = 245;
                            chunk_changed = true;
                        }
                        if salinity[li] > 18 {
                            salinity[li] = 18;
                            chunk_changed = true;
                        }
                        continue;
                    }

                    let lx = li % row_stride;
                    let ly = li / row_stride;
                    let mut near_water = false;
                    if lx > 0 {
                        let n = li - 1;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }
                    if !near_water && lx + 1 < row_stride && li + 1 < tile_len {
                        let n = li + 1;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }
                    if !near_water && ly > 0 {
                        let n = li - row_stride;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }
                    if !near_water && li + row_stride < tile_len {
                        let n = li + row_stride;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }

                    let old_w = water[li];
                    let old_f = fertility[li];
                    let old_s = salinity[li];
                    let old_v = vegetation[li];

                    let (w_min, w_eq, w_max) = biome_water_bounds(b);
                    let mut w = old_w;
                    let mut f = old_f;
                    let mut s = old_s;
                    let mut v = old_v;
                    let st = structure[li];

                    // Seasonal moisture cycle
                    match season {
                        Season::SporeRains => {
                            w = w.saturating_add(3).min(w_max);
                            if s < 80 {
                                f = f.saturating_add(1).min(242);
                            }
                        }
                        Season::Dry => {
                            w = w.saturating_sub(2).max(w_min);
                        }
                        Season::AlkaliWind => {
                            w = w.saturating_sub(1).max(w_min);
                            if w < 55 && !near_water {
                                s = s.saturating_add(1).min(175);
                            }
                        }
                        Season::StaticCold => {
                            if w < w_eq {
                                w = w.saturating_add(1).min(w_eq);
                            }
                        }
                    }

                    // Canal / well pump / riverside hydrology recharge
                    if st == STRUCT_CANAL || st == STRUCT_WELL_PUMP {
                        w = w.saturating_add(6).min(220);
                        s = s.saturating_sub(2).max(8);
                    } else if near_water {
                        w = w.saturating_add(4).min(225);
                        s = s.saturating_sub(2).max(8);
                        f = f.saturating_add(1).min(240);
                    }

                    // Gentle salinity leaching by SaltReed
                    if v == VEG_SALT_REED && s > 14 {
                        s = s.saturating_sub(2).max(12);
                        f = f.saturating_add(1).min(230);
                    }

                    // Natural vegetation regrowth & damp-soil AmberMycelia sprouting
                    let h = splitmix64(
                        seed ^ tick.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            ^ ((ci as u64) << 16)
                            ^ (li as u64),
                    );
                    if st == STRUCT_NONE && v == VEG_NONE {
                        if b == BIOME_HARDWOOD_FOREST && w >= 80 && s < 65 && (h % 20) == 0 {
                            v = VEG_HARDWOOD_TIMBER;
                        } else if (b == BIOME_ALLUVIAL_PLAIN || b == BIOME_GRASSLAND_PASTURE)
                            && w >= 68
                            && f >= 75
                            && (h % 14) == 0
                        {
                            v = VEG_WILD_GRASS;
                        } else if b == BIOME_COASTAL_MARSH && w >= 125 && (h % 16) == 0 {
                            v = VEG_SALT_REED;
                        } else if w >= 115
                            && f >= 85
                            && matches!(
                                b,
                                BIOME_COASTAL_MARSH
                                    | BIOME_HARDWOOD_FOREST
                                    | BIOME_ANCIENT_RUIN_FIELD
                            )
                            && ((season == Season::SporeRains && (h % 18) == 0) || (h % 48) == 0)
                        {
                            v = VEG_AMBER_MYCELIA;
                        }
                    } else if st == STRUCT_FARM_PLOT && w >= 60 && s < 95 {
                        v = VEG_GRAIN_CROP;
                    }

                    if w != old_w || f != old_f || s != old_s || v != old_v {
                        water[li] = w;
                        fertility[li] = f;
                        salinity[li] = s;
                        vegetation[li] = v;
                        chunk_changed = true;
                    }
                }

                if chunk_changed {
                    ch.dirty = true;
                }
            }
        }

        // 3. Move LivestockHerds smoothly around their home range every tick
        {
            let wm = &mut ctx.world.worldmap;
            let width = wm.width;
            let height = wm.height;
            let chunks_x = wm.chunks_x;
            let chunks = &wm.chunks;
            let max_x = width.saturating_sub(3).max(2) as f32;
            let max_y = height.saturating_sub(3).max(2) as f32;

            const CANDIDATE_STEPS: [(f32, f32); 5] = [
                (0.0, 0.0),
                (0.5, 0.0),
                (-0.5, 0.0),
                (0.0, 0.5),
                (0.0, -0.5),
            ];

            for herd in &mut wm.herds {
                let home_range: i32 = if herd.domesticated_by.is_some() { 9 } else { 13 };
                let home_range_q = home_range * 4;
                let home_qx = (herd.home_x as i32) * 4;
                let home_qy = (herd.home_y as i32) * 4;

                let mut best_x = herd.x.clamp(2.0, max_x);
                let mut best_y = herd.y.clamp(2.0, max_y);
                let mut best_score = i32::MIN;

                for (step_idx, &(dx, dy)) in CANDIDATE_STEPS.iter().enumerate() {
                    let nx = (herd.x + dx).clamp(2.0, max_x);
                    let ny = (herd.y + dy).clamp(2.0, max_y);
                    let tx = nx as u16;
                    let ty = ny as u16;
                    let (ci, li) = ContiguousWorldMap::tile_index(tx, ty, chunks_x);
                    let Some(ch) = chunks.get(ci) else {
                        continue;
                    };
                    if li >= CHUNK_TILE_COUNT {
                        continue;
                    }
                    let b = ch.biome[li];
                    let st = ch.structure[li];
                    let veg = ch.vegetation[li];

                    if b == BIOME_RIVER_WATER && herd.species != HERD_MARSH_WATERFOWL {
                        continue;
                    }
                    if is_dense_building(st) {
                        continue;
                    }

                    let mut score: i32 = match herd.species {
                        HERD_DRAFT_OXEN => {
                            let mut sc = match b {
                                BIOME_ALLUVIAL_PLAIN => 24,
                                BIOME_GRASSLAND_PASTURE => 22,
                                BIOME_HARDWOOD_FOREST => 8,
                                _ => -10,
                            };
                            if st == STRUCT_PASTURE_PEN {
                                sc += 20;
                            }
                            if veg == VEG_WILD_GRASS {
                                sc += 12;
                            }
                            sc
                        }
                        HERD_WOOL_GOATS => {
                            let mut sc = match b {
                                BIOME_GRASSLAND_PASTURE => 22,
                                BIOME_HIGHLAND_STONE => 20,
                                BIOME_ALLUVIAL_PLAIN => 12,
                                _ => -8,
                            };
                            if st == STRUCT_PASTURE_PEN {
                                sc += 16;
                            }
                            if veg == VEG_WILD_GRASS {
                                sc += 10;
                            }
                            sc
                        }
                        _ => {
                            let mut sc = match b {
                                BIOME_COASTAL_MARSH => 26,
                                BIOME_RIVER_WATER => 18,
                                BIOME_ALLUVIAL_PLAIN => 12,
                                _ => -12,
                            };
                            if veg == VEG_SALT_REED {
                                sc += 14;
                            }
                            sc
                        }
                    };

                    // Soft tether to home range (pure integer quarter-tile distance)
                    let qx = (nx * 4.0).round() as i32;
                    let qy = (ny * 4.0).round() as i32;
                    let dhx = (qx - home_qx).abs();
                    let dhy = (qy - home_qy).abs();
                    let manhattan_q = dhx + dhy;
                    if manhattan_q > home_range_q {
                        score -= (manhattan_q - home_range_q) * 4;
                    }

                    // Slight preference for actual motion so herds visibly roam
                    if step_idx > 0 {
                        score += 4;
                    }

                    let jitter = splitmix64(
                        seed ^ tick.wrapping_mul(0xBF58_476D)
                            ^ ((herd.id as u64) << 16)
                            ^ (step_idx as u64),
                    ) % 27;
                    score += jitter as i32;

                    if score > best_score {
                        best_score = score;
                        best_x = nx;
                        best_y = ny;
                    }
                }

                // Quantize to exact 0.25 increments for bit-exact determinism
                let qx = (best_x * 4.0).round() / 4.0;
                let qy = (best_y * 4.0).round() / 4.0;
                herd.x = if qx == 0.0 { 0.0 } else { qx };
                herd.y = if qy == 0.0 { 0.0 } else { qy };

                // Gentle seasonal herd population growth/attrition
                if tick % 15 == (herd.id as u64) % 15 {
                    let tx = (herd.x as u16).min(width.saturating_sub(1));
                    let ty = (herd.y as u16).min(height.saturating_sub(1));
                    let (ci, li) = ContiguousWorldMap::tile_index(tx, ty, chunks_x);
                    if let Some(ch) = chunks.get(ci) {
                        let fert = ch.fertility[li];
                        let w = ch.water[li];
                        if matches!(season, Season::SporeRains | Season::Dry) && fert >= 110 && w >= 65 {
                            herd.count = herd.count.saturating_add(1).min(60);
                        } else if season == Season::AlkaliWind && w < 35 {
                            herd.count = herd.count.saturating_sub(1).max(6);
                        }
                    }
                }
            }
        }

        // 4. Every 30 ticks: organic settlement expansion onto contiguous 256x256 tiles
        if tick > 0 && tick % 30 == 0 {
            let settlements_snapshot: Vec<(RegionId, u16, u16, u8, Option<ActorId>, i64)> = ctx
                .world
                .worldmap
                .settlements
                .iter()
                .map(|s| {
                    let pop_total: i64 = ctx
                        .world
                        .graph
                        .region_primary_site(s.region_id)
                        .and_then(|sid| ctx.world.pops.get(&sid))
                        .map(|cohorts| cohorts.iter().map(|c| c.size).sum())
                        .unwrap_or(100);
                    (
                        s.region_id,
                        s.x,
                        s.y,
                        s.radius,
                        s.controller_actor,
                        pop_total,
                    )
                })
                .collect();

            let map_w = ctx.world.worldmap.width as i32;
            let map_h = ctx.world.worldmap.height as i32;

            for (rid, ax, ay, radius, controller_actor, pop_total) in settlements_snapshot {
                if pop_total < 40
                    || ctx.world.worldmap.get_structure(ax, ay) == STRUCT_RUIN_SITE
                {
                    continue;
                }
                let reg_u16 = rid.0 as u16;
                let owner_u16 = controller_actor.map(|a| a.0 as u16).unwrap_or(0);
                let h_base = splitmix64(
                    seed ^ tick.wrapping_mul(0x517C_C1B7) ^ rid.0.wrapping_mul(0x94D0_49BB),
                );

                // Organic town sprawl adjacent to existing settlement structures: strictly
                // residential, farm, and path tiles so zero-cost sprawl never stamps ghost
                // extractor/sawmill tiles with 0 workplaces.
                let max_r = (radius as i32).clamp(6, 16);
                let mut frontier: Vec<(u16, u16)> = Vec::new();
                'sprawl_scan: for r in 2..=max_r {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx.abs() != r && dy.abs() != r {
                                continue;
                            }
                            let tx = ax as i32 + dx;
                            let ty = ay as i32 + dy;
                            if !(3..map_w - 3).contains(&tx) || !(3..map_h - 3).contains(&ty) {
                                continue;
                            }
                            let ux = tx as u16;
                            let uy = ty as u16;
                            if ctx.world.worldmap.get_biome(ux, uy) == BIOME_RIVER_WATER
                                || ctx.world.worldmap.get_structure(ux, uy) != STRUCT_NONE
                            {
                                continue;
                            }
                            let has_adj_struct =
                                ctx.world.worldmap.get_structure(ux - 1, uy) != STRUCT_NONE
                                    || ctx.world.worldmap.get_structure(ux + 1, uy) != STRUCT_NONE
                                    || ctx.world.worldmap.get_structure(ux, uy - 1) != STRUCT_NONE
                                    || ctx.world.worldmap.get_structure(ux, uy + 1) != STRUCT_NONE;
                            if has_adj_struct {
                                frontier.push((ux, uy));
                                if frontier.len() >= 16 {
                                    break 'sprawl_scan;
                                }
                            }
                        }
                    }
                }

                if !frontier.is_empty() {
                    let pick = (h_base as usize) % frontier.len();
                    let (ux, uy) = frontier[pick];
                    let fert = ctx.world.worldmap.get_fertility(ux, uy);
                    let wat = ctx.world.worldmap.get_water(ux, uy);

                    let (new_st, new_veg) = if fert >= 135 && wat >= 85 && (h_base % 3) == 0 {
                        (STRUCT_FARM_PLOT, Some(VEG_GRAIN_CROP))
                    } else if (h_base % 5) == 0 {
                        (STRUCT_DIRT_PATH, Some(VEG_NONE))
                    } else {
                        (STRUCT_HOUSE, Some(VEG_NONE))
                    };

                    ctx.world.worldmap.set_structure(ux, uy, new_st);
                    ctx.world.worldmap.set_controller_region(ux, uy, reg_u16);
                    ctx.world.worldmap.set_owner_actor(ux, uy, owner_u16);
                    if let Some(v) = new_veg {
                        ctx.world.worldmap.set_vegetation(ux, uy, v);
                    }
                }

                // Gently grow settlement radius up to 16 for thriving towns
                if pop_total >= 800 && radius < 16 {
                    if let Some(s) = ctx
                        .world
                        .worldmap
                        .settlements
                        .iter_mut()
                        .find(|s| s.region_id == rid)
                    {
                        s.radius = s.radius.saturating_add(1).min(16);
                    }
                }
            }
        }

        // 5. Step active ScoutParties (2.5 tiles/tick, quantized to 1/16 tile) & resolve First Contact
        if !ctx.world.scout_parties.is_empty() {
            let max_x = ctx.world.worldmap.width.saturating_sub(2).max(1) as f32;
            let max_y = ctx.world.worldmap.height.saturating_sub(2).max(1) as f32;
            let scout_count = ctx.world.scout_parties.len();

            for idx in 0..scout_count {
                let status = ctx.world.scout_parties[idx].status.clone();
                if status != "exploring" && status != "returning" {
                    continue;
                }

                let actor_id = ctx.world.scout_parties[idx].actor_id;
                let origin_rid = ctx.world.scout_parties[idx].origin_region_id;
                let home_xy = ctx
                    .world
                    .worldmap
                    .settlement_anchor(origin_rid)
                    .map(|s| (s.x as f32, s.y as f32))
                    .unwrap_or((128.0, 128.0));

                let (goal_x, goal_y) = if status == "exploring" {
                    (
                        ctx.world.scout_parties[idx].target_x as f32,
                        ctx.world.scout_parties[idx].target_y as f32,
                    )
                } else {
                    home_xy
                };

                let cur_x = ctx.world.scout_parties[idx].x;
                let cur_y = ctx.world.scout_parties[idx].y;
                let dx = goal_x - cur_x;
                let dy = goal_y - cur_y;
                let dist = (dx * dx + dy * dy).sqrt();
                let step_len = 2.5f32;
                let arrived = dist <= step_len;

                let (new_x, new_y) = if arrived {
                    (goal_x.clamp(1.0, max_x), goal_y.clamp(1.0, max_y))
                } else {
                    let nx = cur_x + (dx / dist) * step_len;
                    let ny = cur_y + (dy / dist) * step_len;
                    let qx = ((nx * 16.0).round() / 16.0).clamp(1.0, max_x);
                    let qy = ((ny * 16.0).round() / 16.0).clamp(1.0, max_y);
                    (if qx == 0.0 { 0.0 } else { qx }, if qy == 0.0 { 0.0 } else { qy })
                };

                ctx.world.scout_parties[idx].x = new_x;
                ctx.world.scout_parties[idx].y = new_y;
                ctx.world.scout_parties[idx].ticks_active =
                    ctx.world.scout_parties[idx].ticks_active.saturating_add(1);

                // Discover settlements within 28 tiles
                let seen_settlements: Vec<(RegionId, String, u16, u16, Option<ActorId>)> = ctx
                    .world
                    .worldmap
                    .settlements
                    .iter()
                    .filter(|s| {
                        let sdx = s.x as f32 - new_x;
                        let sdy = s.y as f32 - new_y;
                        sdx * sdx + sdy * sdy <= 28.0 * 28.0
                    })
                    .map(|s| (s.region_id, s.name.clone(), s.x, s.y, s.controller_actor))
                    .collect();

                for (s_rid, s_name, sx, sy, s_owner) in seen_settlements {
                    if !ctx.world.actor_knows_region(actor_id, s_rid) {
                        ctx.world.record_region_discovery(actor_id, s_rid);
                        let note = format!("Discovered settlement {s_name} at ({sx},{sy})");
                        if !ctx.world.scout_parties[idx].discoveries.contains(&note) {
                            ctx.world.scout_parties[idx].discoveries.push(note);
                        }
                    }
                    if let Some(other_aid) = s_owner {
                        if other_aid != actor_id && !ctx.world.actor_knows_actor(actor_id, other_aid)
                        {
                            let my_name = ctx
                                .world
                                .graph
                                .actors
                                .get(&actor_id)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| actor_id.to_string());
                            let other_name = ctx
                                .world
                                .graph
                                .actors
                                .get(&other_aid)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| other_aid.to_string());
                            let summary = format!(
                                "First Contact! Scouts of {my_name} reached {s_name} ({other_name}) at ({sx},{sy})"
                            );
                            let recorded = ctx.world.record_first_contact(
                                actor_id,
                                other_aid,
                                tick,
                                sx,
                                sy,
                                s_rid,
                                summary.clone(),
                            );
                            // Mutually reveal the scout's home border so diplomatic couriers can immediately reply
                            ctx.world.record_region_discovery(other_aid, origin_rid);
                            if recorded {
                                let fc_note = format!(
                                    "First Contact with {other_name} at {s_name} ({sx},{sy})"
                                );
                                if !ctx.world.scout_parties[idx].discoveries.contains(&fc_note) {
                                    ctx.world.scout_parties[idx].discoveries.push(fc_note);
                                }
                                ctx.bus.emit(
                                    tick,
                                    "worldmap_v2",
                                    EventKind::CitizenMilestone,
                                    s_rid,
                                    vec![actor_id, other_aid],
                                    serde_json::json!({
                                        "kind": "first_contact",
                                        "actor_a": actor_id,
                                        "actor_b": other_aid,
                                        "discovered_region_id": s_rid,
                                        "x": sx,
                                        "y": sy,
                                        "summary": summary,
                                    }),
                                    ChronicleTier::Historic,
                                );
                            }
                        }
                    }
                }

                // Discover geological ResourceSeams within 20 tiles and persist into known_seams_by_actor
                let seen_seams: Vec<(u32, String)> = ctx
                    .world
                    .worldmap
                    .seams
                    .iter()
                    .filter(|sm| {
                        let sdx = sm.x as f32 - new_x;
                        let sdy = sm.y as f32 - new_y;
                        sdx * sdx + sdy * sdy <= 20.0 * 20.0
                    })
                    .map(|sm| {
                        (
                            sm.id,
                            format!(
                                "Found {} ({}) at ({},{})",
                                sm.name,
                                sm.kind_name(),
                                sm.x,
                                sm.y
                            ),
                        )
                    })
                    .collect();

                for (seam_id, note) in seen_seams {
                    ctx.world.record_seam_discovery(actor_id, seam_id);
                    if !ctx.world.scout_parties[idx].discoveries.contains(&note) {
                        ctx.world.scout_parties[idx].discoveries.push(note);
                    }
                }

                if arrived {
                    if status == "exploring" {
                        ctx.world.scout_parties[idx].status = "returning".to_string();
                    } else {
                        ctx.world.scout_parties[idx].status = "completed".to_string();
                    }
                }
            }

            // Retain at most 20 scout parties (pruning oldest completed entries first)
            while ctx.world.scout_parties.len() > 20 {
                if let Some(pos) = ctx
                    .world
                    .scout_parties
                    .iter()
                    .position(|s| s.status == "completed")
                {
                    ctx.world.scout_parties.remove(pos);
                } else {
                    break;
                }
            }
        }

        // 6. Step active PioneerConvoys (2 tiles/tick), check interception, and found settlements on arrival
        if !ctx.world.pioneer_convoys.is_empty() {
            let active_levies: Vec<(u32, ActorId, f32, f32, String)> = ctx
                .world
                .levies
                .iter()
                .filter(|lv| {
                    lv.status != LevyStatus::Demobilized && !lv.member_person_ids.is_empty()
                })
                .map(|lv| (lv.id, lv.actor_id, lv.x, lv.y, lv.name.clone()))
                .collect();

            let convoys = std::mem::take(&mut ctx.world.pioneer_convoys);
            let mut remaining: Vec<PioneerConvoy> = Vec::with_capacity(convoys.len());

            for mut cv in convoys {
                if cv.intercepted {
                    continue;
                }
                if cv.route_tiles.is_empty() {
                    let start = (cv.x.round().max(0.0) as u16, cv.y.round().max(0.0) as u16);
                    cv.route_tiles = four_connected_path(start, (cv.target_x, cv.target_y));
                    cv.route_idx = 0;
                }

                let last_idx = cv.route_tiles.len().saturating_sub(1);
                cv.route_idx = (cv.route_idx + 2).min(last_idx);
                let (tx, ty) = cv.route_tiles[cv.route_idx];
                cv.x = tx as f32;
                cv.y = ty as f32;

                // Keep living pioneers visually positioned with their convoy
                for &pid in &cv.settler_person_ids {
                    if let Some(p) = ctx.world.people.iter_mut().find(|p| p.id == pid && p.alive) {
                        p.world_x = cv.x;
                        p.world_y = cv.y;
                    }
                }

                // Check interception by opposing active CitizenLevy within 5.5 tiles outside own home radius
                let home_xy = ctx
                    .world
                    .worldmap
                    .settlement_anchor(cv.origin_region_id)
                    .map(|a| (a.x as f32, a.y as f32))
                    .unwrap_or((cv.x, cv.y));
                let home_dx = cv.x - home_xy.0;
                let home_dy = cv.y - home_xy.1;
                let outside_home = home_dx * home_dx + home_dy * home_dy > 16.0 * 16.0;

                if outside_home {
                    let raider = active_levies
                        .iter()
                        .find(|(_, l_actor, lx, ly, _)| {
                            *l_actor != cv.actor_id && {
                                let dx = cv.x - *lx;
                                let dy = cv.y - *ly;
                                dx * dx + dy * dy <= 5.5 * 5.5
                            }
                        })
                        .cloned();
                    if let Some((lid, l_actor, _, _, lname)) = raider {
                        cv.intercepted = true;
                        let cargo_total = (cv.timber + cv.stone + cv.tools + cv.food) as u64;
                        ctx.world.global_conservation.in_transit = ctx
                            .world
                            .global_conservation
                            .in_transit
                            .saturating_sub(cargo_total);

                        // Return conserved cargo to origin warehouse and return settlers home
                        {
                            let inv = ctx
                                .world
                                .region_inventories
                                .entry(cv.origin_region_id)
                                .or_default();
                            inv.add(CommodityKind::Timber, cv.timber);
                            inv.add(CommodityKind::Stone, cv.stone);
                            inv.add(CommodityKind::Tools, cv.tools);
                            inv.add(CommodityKind::Bread, cv.food);
                        }
                        for &pid in &cv.settler_person_ids {
                            if let Some(p) =
                                ctx.world.people.iter_mut().find(|p| p.id == pid && p.alive)
                            {
                                p.world_x = p.home_wx as f32;
                                p.world_y = p.home_wy as f32;
                                p.activity_label = "Resting at household".to_string();
                                p.log_event(
                                    tick,
                                    format!(
                                        "Pioneer expedition to {} intercepted by {lname}; returned home",
                                        cv.target_name
                                    ),
                                );
                            }
                        }

                        let summary = format!(
                            "{lname} intercepted {} pioneer convoy #{} bound for {} at ({tx},{ty})",
                            cv.kind.label(),
                            cv.id,
                            cv.target_name
                        );
                        ctx.bus.emit(
                            tick,
                            "worldmap_v2",
                            EventKind::CitizenMilestone,
                            cv.origin_region_id,
                            vec![cv.actor_id, l_actor],
                            serde_json::json!({
                                "kind": "pioneer_intercepted",
                                "convoy_id": cv.id,
                                "pioneer_kind": cv.kind.code(),
                                "target_name": cv.target_name,
                                "levy_id": lid,
                                "levy_name": lname,
                                "x": tx,
                                "y": ty,
                                "summary": summary,
                            }),
                            ChronicleTier::Notable,
                        );
                        continue;
                    }
                }

                // Arrival: found new dynamic settlement with strictly conserved settlers & cargo
                if cv.route_idx >= last_idx {
                    let cargo_total = (cv.timber + cv.stone + cv.tools + cv.food) as u64;
                    ctx.world.global_conservation.in_transit = ctx
                        .world
                        .global_conservation
                        .in_transit
                        .saturating_sub(cargo_total);

                    let settler_count = cv.settler_person_ids.len();
                    let target_name = cv.target_name.clone();
                    let kind = cv.kind;
                    let actor_id = cv.actor_id;
                    let target_x = cv.target_x;
                    let target_y = cv.target_y;

                    let new_rid = sim_core::found_dynamic_settlement(
                        ctx.world,
                        actor_id,
                        target_name.clone(),
                        target_x,
                        target_y,
                        kind,
                        cv.settler_person_ids,
                        cv.timber,
                        cv.stone,
                        cv.tools,
                        cv.food,
                    );
                    let new_cap_site = ctx.world.graph.region_primary_site(new_rid);
                    if let Some(act) = ctx.world.graph.actors.get_mut(&actor_id) {
                        if act.actor_kind == ActorKind::Exile || act.capital_site_id.is_none() {
                            act.actor_kind = ActorKind::Sovereign;
                            act.active = true;
                            act.capital_site_id = new_cap_site;
                        }
                    }
                    refresh_border_disputes(ctx.world, ctx.bus, tick);

                    let event_kind_tag = match kind {
                        PioneerKind::ForwardBase => "fob_founded",
                        PioneerKind::City | PioneerKind::Boomtown => "city_founded",
                    };
                    let summary = format!(
                        "Founded {} {} ({new_rid}) at ({target_x},{target_y}) with {settler_count} settlers",
                        kind.label(),
                        target_name
                    );
                    ctx.bus.emit(
                        tick,
                        "worldmap_v2",
                        EventKind::CitizenMilestone,
                        new_rid,
                        vec![actor_id],
                        serde_json::json!({
                            "kind": event_kind_tag,
                            "region_id": new_rid,
                            "name": target_name,
                            "pioneer_kind": kind.code(),
                            "x": target_x,
                            "y": target_y,
                            "settlers": settler_count,
                            "summary": summary,
                        }),
                        ChronicleTier::Historic,
                    );
                    continue;
                }

                remaining.push(cv);
            }

            ctx.world.pioneer_convoys = remaining;
        }

        // 7. Organic Frontier Boomtowns (every 180 ticks; ceiling lifted from 16 -> 32)
        if tick > 0
            && tick % 180 == 0
            && ctx.world.graph.regions.len() + ctx.world.pioneer_convoys.len() < 32
        {
            let mut pop_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            for p in &ctx.world.people {
                if p.alive {
                    *pop_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }

            let candidate_seams: Vec<(u32, String, u16, u16, ActorId)> = ctx
                .world
                .worldmap
                .seams
                .iter()
                .filter_map(|sm| {
                    let aid = sm.claimed_by_actor?;
                    if sm.richness_total < 400 {
                        return None;
                    }
                    let far_settlements = ctx.world.worldmap.settlements.iter().all(|s| {
                        let dx = s.x as i32 - sm.x as i32;
                        let dy = s.y as i32 - sm.y as i32;
                        dx * dx + dy * dy >= 30 * 30
                    });
                    let far_convoys = ctx.world.pioneer_convoys.iter().all(|cv| {
                        if cv.intercepted {
                            return true;
                        }
                        let dx = cv.target_x as i32 - sm.x as i32;
                        let dy = cv.target_y as i32 - sm.y as i32;
                        dx * dx + dy * dy >= 30 * 30
                    });
                    if far_settlements && far_convoys {
                        Some((sm.id, sm.name.clone(), sm.x, sm.y, aid))
                    } else {
                        None
                    }
                })
                .collect();

            for (_seam_id, seam_name, sx, sy, aid) in candidate_seams {
                let crowded_origin = ctx
                    .world
                    .graph
                    .actor_regions(aid)
                    .into_iter()
                    .filter(|rid| {
                        let pop = pop_by_region.get(rid).copied().unwrap_or(0);
                        if pop < 250 {
                            return false;
                        }
                        let inv = ctx.world.region_inventories.get(rid);
                        let timber = inv.map(|i| i.get(CommodityKind::Timber)).unwrap_or(0);
                        let stone = inv.map(|i| i.get(CommodityKind::Stone)).unwrap_or(0);
                        let food = inv
                            .map(|i| i.get(CommodityKind::Bread) + i.get(CommodityKind::Grain))
                            .unwrap_or(0);
                        timber >= 8 && stone >= 6 && food >= 12
                    })
                    .max_by_key(|rid| (pop_by_region.get(rid).copied().unwrap_or(0), std::cmp::Reverse(*rid)));

                let Some(from_rid) = crowded_origin else {
                    continue;
                };
                let Ok(settlers) = pick_pioneer_settlers(ctx.world, from_rid, 8, 20) else {
                    continue;
                };

                // Find a dry tile beside the seam within 1..=5 tiles
                let mut target_tile: Option<(u16, u16)> = None;
                'boom_spot: for r in 1..=5i32 {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx.abs() != r && dy.abs() != r {
                                continue;
                            }
                            let nx = sx as i32 + dx;
                            let ny = sy as i32 + dy;
                            if !(16..240).contains(&nx) || !(16..240).contains(&ny) {
                                continue;
                            }
                            let ux = nx as u16;
                            let uy = ny as u16;
                            if ctx.world.worldmap.get_biome(ux, uy) == BIOME_RIVER_WATER {
                                continue;
                            }
                            let spaced = ctx.world.worldmap.settlements.iter().all(|s| {
                                let sdx = s.x as i32 - nx;
                                let sdy = s.y as i32 - ny;
                                sdx * sdx + sdy * sdy >= 26 * 26
                            }) && ctx.world.pioneer_convoys.iter().all(|cv| {
                                cv.intercepted || {
                                    let cdx = cv.target_x as i32 - nx;
                                    let cdy = cv.target_y as i32 - ny;
                                    cdx * cdx + cdy * cdy >= 26 * 26
                                }
                            });
                            if spaced {
                                target_tile = Some((ux, uy));
                                break 'boom_spot;
                            }
                        }
                    }
                }

                if let Some((bx, by)) = target_tile {
                    let boom_name = format!("{seam_name} Camp");
                    dispatch_pioneer_convoy(
                        ctx.world,
                        ctx.bus,
                        tick,
                        aid,
                        from_rid,
                        PioneerKind::Boomtown,
                        boom_name,
                        bx,
                        by,
                        settlers,
                        8,
                        6,
                        0,
                        12,
                        0.0,
                    );
                    break;
                }
            }
        }

        // 8. Real Housing/Workplace Crowding Pressure, Renewable Alluvial/Evaporative Seams,
        // Durable Owned-Seam Memory, & Tile Richness Sync (every 36 ticks)
        if tick > 0 && tick % 36 == 0 {
            let mut pop_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            for p in &ctx.world.people {
                if p.alive {
                    *pop_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }
            let mut reg_by_u16: BTreeMap<u16, RegionId> = BTreeMap::new();
            for &rid in ctx.world.graph.regions.keys() {
                reg_by_u16.insert(rid.0 as u16, rid);
            }
            let mut houses_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            for ch in &ctx.world.worldmap.chunks {
                let n = ch.structure.len().min(ch.controller_region.len());
                for li in 0..n {
                    if ch.structure[li] == STRUCT_HOUSE {
                        let rcode = ch.controller_region[li];
                        if rcode != 0 {
                            if let Some(&rid) = reg_by_u16.get(&rcode) {
                                *houses_by_region.entry(rid).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }
            let mut workplaces_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            for wp in &ctx.world.workplaces {
                *workplaces_by_region.entry(wp.region_id).or_insert(0) += 1;
            }

            let mut penalty_by_region: BTreeMap<RegionId, i8> = BTreeMap::new();
            for (rid, pop) in pop_by_region {
                let houses = houses_by_region.get(&rid).copied().unwrap_or(0);
                let workplaces = workplaces_by_region.get(&rid).copied().unwrap_or(0);
                let capacity = (houses * 12 + workplaces * 8).max(24);
                if pop > capacity {
                    let excess_ratio = (pop - capacity) as f64 / (capacity as f64);
                    let base: i8 = if excess_ratio > 0.35 {
                        4
                    } else if excess_ratio > 0.15 {
                        2
                    } else {
                        1
                    };
                    let tenure = ctx
                        .world
                        .region_tenure
                        .get(&rid)
                        .copied()
                        .unwrap_or_default();
                    let net = if tenure == LandTenure::Commons {
                        base.saturating_sub(1)
                    } else {
                        base
                    };
                    if net > 0 {
                        penalty_by_region.insert(rid, net);
                    }
                }
            }
            if !penalty_by_region.is_empty() {
                for p in &mut ctx.world.people {
                    if p.alive {
                        if let Some(&pen) = penalty_by_region.get(&p.region_id) {
                            p.mood = p.mood.saturating_sub(pen).max(-100);
                        }
                    }
                }
                for est in ctx.world.graph.estates.values_mut() {
                    if let Some(&pen) = penalty_by_region.get(&est.region_id) {
                        est.unrest = (est.unrest + (pen as f64) * 0.015).min(1.0);
                    }
                }
            }

            // Renewable alluvial clay (near rivers during SporeRains) & evaporative brine salt
            // (during Dry/AlkaliWind), plus sync deposit_richness tiles & durable owned-seam memory.
            let owned_settlements: Vec<(ActorId, u16, u16)> = ctx
                .world
                .worldmap
                .settlements
                .iter()
                .filter_map(|s| s.controller_actor.map(|aid| (aid, s.x, s.y)))
                .collect();
            let seam_count = ctx.world.worldmap.seams.len();
            let mut owned_seam_records: Vec<(ActorId, u32)> = Vec::new();
            for s_idx in 0..seam_count {
                let (sm_id, sm_kind, sm_x, sm_y, sm_tiles, sm_claimed) = {
                    let sm = &ctx.world.worldmap.seams[s_idx];
                    (sm.id, sm.kind, sm.x, sm.y, sm.tiles, sm.claimed_by_actor)
                };
                if let Some(aid) = sm_claimed {
                    owned_seam_records.push((aid, sm_id));
                }
                for &(aid, sx, sy) in &owned_settlements {
                    let dx = sm_x as i32 - sx as i32;
                    let dy = sm_y as i32 - sy as i32;
                    if dx * dx + dy * dy <= 44 * 44 {
                        owned_seam_records.push((aid, sm_id));
                    }
                }
                let baseline = (sm_tiles.max(1) as u32).saturating_mul(500).max(1200);
                let recharge = match sm_kind {
                    DEPOSIT_CLAY if season == Season::SporeRains => {
                        assign_settlement_river(&ctx.world.worldmap, sm_x, sm_y).is_some()
                    }
                    DEPOSIT_BRINE_SALT
                        if matches!(season, Season::Dry | Season::AlkaliWind) =>
                    {
                        true
                    }
                    _ => false,
                };
                if recharge {
                    let delta = 30u32
                        + (splitmix64(
                            seed ^ tick.wrapping_mul(0x517C_C1B7) ^ (sm_id as u64),
                        ) % 31) as u32;
                    let sm = &mut ctx.world.worldmap.seams[s_idx];
                    if sm.richness_total < baseline {
                        sm.richness_total = sm.richness_total.saturating_add(delta).min(baseline);
                    }
                }
                let seam_snap = ctx.world.worldmap.seams[s_idx].clone();
                sync_seam_tile_richness(&mut ctx.world.worldmap, &seam_snap);
            }
            for (aid, sm_id) in owned_seam_records {
                ctx.world.record_seam_discovery(aid, sm_id);
            }
        }

        // 8b. Settlement Decline & Abandonment (every 60 ticks): track consecutive collapse ticks
        // for non-capital, non-last settlements (alive_citizens < 4 && total_cohort_pop < 60);
        // after 120 consecutive collapse ticks, mark hall STRUCT_RUIN_SITE, shrink/clear LandClaims,
        // and emit Historic "settlement_abandoned" milestone.
        if tick > 0 && tick % 60 == 0 {
            let mut alive_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            for p in &ctx.world.people {
                if p.alive {
                    *alive_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }
            let settlements_check: Vec<(RegionId, String, u16, u16, Option<ActorId>)> = ctx
                .world
                .worldmap
                .settlements
                .iter()
                .map(|s| (s.region_id, s.name.clone(), s.x, s.y, s.controller_actor))
                .collect();

            let mut abandoned_any = false;
            for (rid, s_name, sx, sy, s_owner_opt) in settlements_check {
                if ctx.world.worldmap.get_structure(sx, sy) == STRUCT_RUIN_SITE {
                    ctx.world.settlement_collapse_ticks.remove(&rid);
                    continue;
                }
                let owner_opt = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    .or(s_owner_opt);
                let protected_capital_or_last = if let Some(aid) = owner_opt {
                    ctx.world.graph.actor_capital_region(aid) == Some(rid)
                        || ctx.world.graph.actor_regions(aid).len() <= 1
                } else {
                    false
                };
                if protected_capital_or_last {
                    ctx.world.settlement_collapse_ticks.remove(&rid);
                    continue;
                }

                let alive_cnt = alive_by_region.get(&rid).copied().unwrap_or(0);
                let cohort_pop: i64 = ctx
                    .world
                    .graph
                    .region_primary_site(rid)
                    .and_then(|sid| ctx.world.pops.get(&sid))
                    .map(|cohorts| cohorts.iter().map(|c| c.size.max(0)).sum())
                    .unwrap_or(0);

                if alive_cnt < 4 && cohort_pop < 60 {
                    let next_collapse = ctx
                        .world
                        .settlement_collapse_ticks
                        .get(&rid)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(60);
                    ctx.world.settlement_collapse_ticks.insert(rid, next_collapse);
                    if next_collapse >= 120 {
                        abandoned_any = true;
                        ctx.world.settlement_collapse_ticks.remove(&rid);
                        ctx.world.worldmap.set_structure(sx, sy, STRUCT_RUIN_SITE);
                        ctx.world.worldmap.set_owner_actor(sx, sy, 0);
                        if let Some(anc) = ctx
                            .world
                            .worldmap
                            .settlements
                            .iter_mut()
                            .find(|s| s.region_id == rid)
                        {
                            anc.controller_actor = None;
                        }
                        ctx.world.graph.region_controller.insert(rid, None);
                        if let Some(reg) = ctx.world.graph.regions.get(&rid) {
                            let site_ids = reg.site_ids.clone();
                            for sid in site_ids {
                                ctx.world.graph.site_controller.insert(sid, None);
                            }
                        }
                        ctx.world
                            .graph
                            .office_assignment
                            .remove(&(rid, OfficeKind::Governor));
                        ctx.world.power_grids.remove(&rid);
                        for wp in &mut ctx.world.workplaces {
                            if wp.region_id == rid {
                                wp.owner_actor = None;
                            }
                        }
                        let mut cleared_seam_tiles: Vec<(u16, u16)> = Vec::new();
                        for seam in &mut ctx.world.worldmap.seams {
                            if seam.claimed_region == Some(rid) {
                                seam.claimed_by_actor = None;
                                seam.claimed_region = None;
                                cleared_seam_tiles.push((seam.x, seam.y));
                            }
                        }
                        for (smx, smy) in cleared_seam_tiles {
                            ctx.world.worldmap.set_owner_actor(smx, smy, 0);
                        }

                        // Remove LandClaims anchored at this abandoned settlement and clear their tiles
                        let mut removed_claims: Vec<LandClaim> = Vec::new();
                        ctx.world.land_claims.retain(|cl| {
                            let dx = cl.x as i32 - sx as i32;
                            let dy = cl.y as i32 - sy as i32;
                            let is_local = dx * dx + dy * dy <= 8 * 8
                                && owner_opt.map(|aid| cl.actor_id == aid).unwrap_or(true);
                            if is_local {
                                removed_claims.push(cl.clone());
                                false
                            } else {
                                true
                            }
                        });
                        if !removed_claims.is_empty() {
                            let remaining_claims: Vec<(ActorId, i32, i32, i32)> = ctx
                                .world
                                .land_claims
                                .iter()
                                .map(|c| {
                                    let r = c.radius as i32;
                                    (c.actor_id, c.x as i32, c.y as i32, r * r)
                                })
                                .collect();
                            let map_w = ctx.world.worldmap.width as i32;
                            let map_h = ctx.world.worldmap.height as i32;
                            for rc in removed_claims {
                                let r_i32 = rc.radius as i32;
                                let r2 = r_i32 * r_i32;
                                let old_u16 = rc.actor_id.0 as u16;
                                for dy in -r_i32..=r_i32 {
                                    let ty = rc.y as i32 + dy;
                                    if ty < 0 || ty >= map_h {
                                        continue;
                                    }
                                    for dx in -r_i32..=r_i32 {
                                        if dx * dx + dy * dy > r2 {
                                            continue;
                                        }
                                        let tx = rc.x as i32 + dx;
                                        if tx < 0 || tx >= map_w {
                                            continue;
                                        }
                                        let ux = tx as u16;
                                        let uy = ty as u16;
                                        if ctx.world.worldmap.get_owner_actor(ux, uy) != old_u16 {
                                            continue;
                                        }
                                        let covered =
                                            remaining_claims.iter().any(|&(aid, cx, cy, cr2)| {
                                                aid == rc.actor_id
                                                    && (tx - cx) * (tx - cx)
                                                        + (ty - cy) * (ty - cy)
                                                        <= cr2
                                            });
                                        if !covered {
                                            ctx.world.worldmap.set_owner_actor(ux, uy, 0);
                                        }
                                    }
                                }
                            }
                        }

                        let summary = format!(
                            "Settlement {s_name} ({rid}) collapsed and was abandoned into ruins at ({sx},{sy})"
                        );
                        ctx.bus.emit(
                            tick,
                            "worldmap_v2",
                            EventKind::CitizenMilestone,
                            rid,
                            owner_opt.into_iter().collect(),
                            serde_json::json!({
                                "kind": "settlement_abandoned",
                                "region_id": rid,
                                "name": s_name,
                                "x": sx,
                                "y": sy,
                                "alive_citizens": alive_cnt,
                                "cohort_pop": cohort_pop,
                                "summary": summary,
                            }),
                            ChronicleTier::Historic,
                        );
                    }
                } else {
                    ctx.world.settlement_collapse_ticks.remove(&rid);
                }
            }
            if abandoned_any {
                refresh_border_disputes(ctx.world, ctx.bus, tick);
            }
        }

        // 9. Connected Continental River Hydrology (tick 1 seed + every 24 ticks)
        if tick == 1 || (tick > 0 && tick % 24 == 0) {
            refresh_river_hydrology(ctx.world, tick);
        }

        // 9b. Physical River Sluice Dam flow shifts (every 6 ticks, after river hydrology refresh)
        if tick > 0 && tick % 6 == 0 && !ctx.world.river_dams.is_empty() {
            apply_river_dam_effects(ctx.world, ctx.bus, tick);
        }

        // 9c. Organic corridor transport tier upgrades (every 24 ticks)
        if tick > 0 && tick % 24 == 0 && !ctx.world.worldmap.corridors.is_empty() {
            step_organic_corridor_upgrades(ctx.world, ctx.bus, tick);
        }

        // 10. Escalate active border dispute tension_bonus with dispute age (every 24 ticks)
        if tick > 0 && tick % 24 == 0 && !ctx.world.border_disputes.is_empty() {
            for d in &mut ctx.world.border_disputes {
                d.tension_bonus = border_dispute_tension_bonus(tick.saturating_sub(d.opened_tick));
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "scout" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let origin_rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());

                let Some(origin_rid) = origin_rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "scout requires a controlled origin region".into(),
                    });
                };

                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&origin_rid)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("actor does not control origin region {origin_rid}"),
                    });
                }

                let active_scouts = ctx
                    .world
                    .scout_parties
                    .iter()
                    .filter(|s| {
                        s.actor_id == order.actor_id
                            && (s.status == "exploring" || s.status == "returning")
                    })
                    .count();
                if active_scouts >= 3 {
                    return Some(OrderOutcome::Rejected {
                        reason: "maximum 3 active scout parties per realm (wait for a scout to return)".into(),
                    });
                }

                let (sx, sy) = ctx
                    .world
                    .worldmap
                    .settlement_anchor(origin_rid)
                    .map(|a| (a.x, a.y))
                    .unwrap_or((128, 128));

                let (tx, ty) = if let (Some(px), Some(py)) = (
                    order.params.get("target_x").and_then(|v| v.as_i64()),
                    order.params.get("target_y").and_then(|v| v.as_i64()),
                ) {
                    (px.clamp(12, 244) as u16, py.clamp(12, 244) as u16)
                } else if let Some(dir_raw) = order.params.get("dir").and_then(|v| v.as_str()) {
                    let dir = dir_raw.trim().to_ascii_lowercase();
                    match dir.as_str() {
                        "center" | "centre" | "c" | "mid" | "middle" => (128, 128),
                        "nw" | "northwest" => (48, 48),
                        "ne" | "northeast" => (208, 48),
                        "sw" | "southwest" => (48, 208),
                        "se" | "southeast" => (208, 208),
                        "n" | "north" => (sx, (sy as i32 - 165).clamp(24, 232) as u16),
                        "s" | "south" => (sx, (sy as i32 + 165).clamp(24, 232) as u16),
                        "e" | "east" => ((sx as i32 + 165).clamp(24, 232) as u16, sy),
                        "w" | "west" => ((sx as i32 - 165).clamp(24, 232) as u16, sy),
                        _ => {
                            return Some(OrderOutcome::Rejected {
                                reason: format!(
                                    "unknown scout direction '{dir_raw}' (use n|s|e|w|ne|nw|se|sw|center or target_x,target_y)"
                                ),
                            });
                        }
                    }
                } else {
                    (128, 128)
                };

                let scout_id = ctx
                    .world
                    .scout_parties
                    .iter()
                    .map(|s| s.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);

                ctx.world.scout_parties.push(ScoutParty {
                    id: scout_id,
                    actor_id: order.actor_id,
                    origin_region_id: origin_rid,
                    x: sx as f32,
                    y: sy as f32,
                    target_x: tx,
                    target_y: ty,
                    status: "exploring".to_string(),
                    ticks_active: 0,
                    discoveries: Vec::new(),
                });

                let origin_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&origin_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| origin_rid.to_string());

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Dispatched scout party #{scout_id} from {origin_name} ({sx},{sy}) toward ({tx},{ty})"
                    ),
                })
            }
            "build_corridor" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let from_rid = order
                    .params
                    .get("from")
                    .or_else(|| order.params.get("from_region"))
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id));
                let to_rid = order
                    .params
                    .get("to")
                    .or_else(|| order.params.get("to_region"))
                    .and_then(|v| v.as_entity());

                let (Some(from_rid), Some(to_rid)) = (from_rid, to_rid) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_corridor requires valid 'from' and 'to' region ids".into(),
                    });
                };
                if from_rid == to_rid {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_corridor requires two distinct regions".into(),
                    });
                }
                if !ctx.world.graph.regions.contains_key(&from_rid)
                    || !ctx.world.graph.regions.contains_key(&to_rid)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_corridor references an unknown region".into(),
                    });
                }

                let from_owner = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&from_rid)
                    .copied()
                    .flatten();
                let to_owner = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&to_rid)
                    .copied()
                    .flatten();
                if from_owner != Some(order.actor_id) && to_owner != Some(order.actor_id) {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor must control either 'from' or 'to' region to build a corridor".into(),
                    });
                }

                if !ctx.world.actor_knows_region(order.actor_id, from_rid)
                    || !ctx.world.actor_knows_region(order.actor_id, to_rid)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "destination region is still unexplored — dispatch a '! scout' party first".into(),
                    });
                }

                let from_name = ctx.world.graph.regions[&from_rid].name.clone();
                let to_name = ctx.world.graph.regions[&to_rid].name.clone();
                if ctx.world.built_corridors.contains(&(from_rid, to_rid)) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("corridor between {from_name} and {to_name} is already built"),
                    });
                }

                let bend_seed = ctx.world.seed
                    ^ ctx.tick.wrapping_mul(0x517C_C1B7)
                    ^ from_rid.0.wrapping_mul(0xA11C_E001)
                    ^ to_rid.0;
                let Some(corr) = sim_core::stamp_road_corridor(
                    &mut ctx.world.worldmap,
                    bend_seed,
                    from_rid,
                    to_rid,
                    RouteKind::Road,
                ) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing settlement anchor on worldmap for corridor endpoints".into(),
                    });
                };

                ctx.world.built_corridors.insert((from_rid, to_rid));
                ctx.world.built_corridors.insert((to_rid, from_rid));

                // Consume up to 4 units of physical road-building materials (Stone, then Timber)
                let builder_rid = if from_owner == Some(order.actor_id) {
                    from_rid
                } else {
                    to_rid
                };
                let (stone_used, timber_used) = if let Some(inv) =
                    ctx.world.region_inventories.get_mut(&builder_rid)
                {
                    let s = inv.take_up_to(CommodityKind::Stone, 4);
                    let t = inv.take_up_to(CommodityKind::Timber, 4u32.saturating_sub(s));
                    let total = s + t;
                    if total > 0 {
                        inv.consumed_total = inv.consumed_total.saturating_add(total as u64);
                        ctx.world.global_conservation.sunk_consumed = ctx
                            .world
                            .global_conservation
                            .sunk_consumed
                            .saturating_add(total as u64);
                    }
                    (s, t)
                } else {
                    (0, 0)
                };

                if ctx.world.graph.route_between(from_rid, to_rid).is_none() {
                    let route_id = ctx.world.graph.alloc_id();
                    ctx.world.graph.routes.insert(
                        route_id,
                        Route {
                            id: route_id,
                            name: format!("{from_name}–{to_name} Road"),
                            from_region: from_rid,
                            to_region: to_rid,
                            route_kind: RouteKind::Road,
                            base_travel_ticks: 3,
                        },
                    );
                }

                let bridges = corr
                    .tiles
                    .iter()
                    .filter(|&&(x, y)| ctx.world.worldmap.get_structure(x, y) == STRUCT_BRIDGE)
                    .count();
                let mat_note = if stone_used + timber_used > 0 {
                    format!(" [materials: {stone_used} stone, {timber_used} timber]")
                } else {
                    String::new()
                };
                let summary = format!(
                    "Blazed {}-tile road corridor linking {from_name} and {to_name} ({bridges} river bridges){mat_note}",
                    corr.length
                );

                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    from_rid,
                    vec![order.actor_id, to_rid],
                    serde_json::json!({
                        "kind": "corridor_built",
                        "from_region": from_rid,
                        "to_region": to_rid,
                        "length": corr.length,
                        "bridges": bridges,
                        "stone_used": stone_used,
                        "timber_used": timber_used,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted { note: summary })
            }
            "prospect" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|r| ctx.world.graph.regions.contains_key(r))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());
                let Some(rid) = rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "prospect requires a controlled 'region'".into(),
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
                        reason: format!("actor does not control region {rid} for prospect"),
                    });
                }
                let Some((ax, ay)) = ctx
                    .world
                    .worldmap
                    .settlement_anchor(rid)
                    .map(|a| (a.x, a.y))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("missing settlement anchor for {rid}"),
                    });
                };

                let seam_idx = ctx
                    .world
                    .worldmap
                    .seams
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| {
                        let rival_claimed = s.claimed_by_actor.is_some()
                            && s.claimed_by_actor != Some(order.actor_id);
                        if rival_claimed {
                            return false;
                        }
                        let dx = s.x as i32 - ax as i32;
                        let dy = s.y as i32 - ay as i32;
                        dx * dx + dy * dy <= 44 * 44 && s.deep_prospects < 3
                    })
                    .min_by_key(|(_, s)| (s.richness_total, s.deep_prospects, s.id))
                    .map(|(idx, _)| idx);

                let all_local_exhausted = ctx
                    .world
                    .worldmap
                    .seams
                    .iter()
                    .filter(|s| {
                        let rival_claimed = s.claimed_by_actor.is_some()
                            && s.claimed_by_actor != Some(order.actor_id);
                        if rival_claimed {
                            return false;
                        }
                        let dx = s.x as i32 - ax as i32;
                        let dy = s.y as i32 - ay as i32;
                        dx * dx + dy * dy <= 44 * 44
                    })
                    .all(|s| s.richness_total < 200);
                let discovered_secondary_count = ctx
                    .world
                    .worldmap
                    .seams
                    .iter()
                    .filter(|s| s.name.starts_with("Deep "))
                    .count();

                if seam_idx.is_none() && (!all_local_exhausted || discovered_secondary_count >= 16)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "no prospectable seam within 44 tiles (max 3 deep shafts per seam)"
                            .into(),
                    });
                }

                let (avail_tools, avail_timber) = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| (inv.get(CommodityKind::Tools), inv.get(CommodityKind::Timber)))
                    .unwrap_or((0, 0));
                if avail_tools < 1 || avail_timber < 2 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "prospect requires at least 1 Tools and 2 Timber in {rid} (have {avail_tools} Tools, {avail_timber} Timber)"
                        ),
                    });
                }
                if let Some(curr) = ctx.world.currencies.get(&order.actor_id) {
                    if curr.treasury_coin < 40.0 {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "prospect requires 40.0 treasury coin (have {:.2})",
                                curr.treasury_coin
                            ),
                        });
                    }
                }

                // If all local seams reached depth 3 and are exhausted (<200 richness), discover
                // a brand-new secondary seam in highland/arid/ruin terrain within 44 tiles!
                if seam_idx.is_none() {
                    let map_w = ctx.world.worldmap.width as i32;
                    let map_h = ctx.world.worldmap.height as i32;
                    let mut chosen_spot: Option<(u16, u16, u8)> = None;
                    for pass in 0..2u8 {
                        'survey_scan: for r in (6..=44i32).step_by(2) {
                            for dy in (-r..=r).step_by(2) {
                                for dx in (-r..=r).step_by(2) {
                                    if dx.abs() != r && dy.abs() != r {
                                        continue;
                                    }
                                    if dx * dx + dy * dy > 44 * 44 {
                                        continue;
                                    }
                                    let tx = ax as i32 + dx;
                                    let ty = ay as i32 + dy;
                                    if !(6..map_w - 6).contains(&tx) || !(6..map_h - 6).contains(&ty)
                                    {
                                        continue;
                                    }
                                    let ux = tx as u16;
                                    let uy = ty as u16;
                                    let tile_owner = ctx.world.worldmap.get_owner_actor(ux, uy);
                                    if tile_owner != 0 && tile_owner != order.actor_id.0 as u16 {
                                        continue;
                                    }
                                    let b = ctx.world.worldmap.get_biome(ux, uy);
                                    if b == BIOME_RIVER_WATER
                                        || ctx.world.worldmap.get_deposit_kind(ux, uy)
                                            != DEPOSIT_NONE
                                    {
                                        continue;
                                    }
                                    if pass == 0
                                        && !matches!(
                                            b,
                                            BIOME_HIGHLAND_STONE
                                                | BIOME_ARID_OIL_BASIN
                                                | BIOME_ANCIENT_RUIN_FIELD
                                        )
                                    {
                                        continue;
                                    }
                                    let far_existing = ctx.world.worldmap.seams.iter().all(|s| {
                                        let sdx = s.x as i32 - tx;
                                        let sdy = s.y as i32 - ty;
                                        sdx * sdx + sdy * sdy >= 6 * 6
                                    });
                                    if !far_existing {
                                        continue;
                                    }
                                    let h = splitmix64(
                                        ctx.world.seed
                                            ^ ctx.tick.wrapping_mul(0x9E37_79B9)
                                            ^ ((tx as u64) << 16)
                                            ^ (ty as u64),
                                    );
                                    let dep_kind = match b {
                                        BIOME_HIGHLAND_STONE => match h % 3 {
                                            0 => DEPOSIT_IRON_ORE,
                                            1 => DEPOSIT_COAL_SEAM,
                                            _ => DEPOSIT_COPPER_ORE,
                                        },
                                        BIOME_ARID_OIL_BASIN => {
                                            if h % 2 == 0 {
                                                DEPOSIT_CRUDE_OIL_SEEP
                                            } else {
                                                DEPOSIT_BRINE_SALT
                                            }
                                        }
                                        BIOME_ANCIENT_RUIN_FIELD => {
                                            if h % 2 == 0 {
                                                DEPOSIT_ANCIENT_SALVAGE
                                            } else {
                                                DEPOSIT_COAL_SEAM
                                            }
                                        }
                                        _ => match h % 3 {
                                            0 => DEPOSIT_IRON_ORE,
                                            1 => DEPOSIT_COAL_SEAM,
                                            _ => DEPOSIT_LIMESTONE,
                                        },
                                    };
                                    chosen_spot = Some((ux, uy, dep_kind));
                                    break 'survey_scan;
                                }
                            }
                        }
                        if chosen_spot.is_some() {
                            break;
                        }
                    }

                    let Some((nx, ny, dep_kind)) = chosen_spot else {
                        return Some(OrderOutcome::Rejected {
                            reason: "no prospectable seam within 44 tiles (max 3 deep shafts per seam)"
                                .into(),
                        });
                    };

                    let (tools_used, timber_used) = {
                        let inv = ctx.world.region_inventories.entry(rid).or_default();
                        let t = inv.take_up_to(CommodityKind::Tools, 1);
                        let w = inv.take_up_to(CommodityKind::Timber, 2);
                        let total = (t + w) as u64;
                        inv.consumed_total = inv.consumed_total.saturating_add(total);
                        ctx.world.global_conservation.sunk_consumed = ctx
                            .world
                            .global_conservation
                            .sunk_consumed
                            .saturating_add(total);
                        (t, w)
                    };
                    let _ = recycle_treasury_coin_to_citizens(
                        ctx.world,
                        order.actor_id,
                        rid,
                        None,
                        40.0,
                    );

                    // Stamp a 6-tile secondary seam cluster onto the worldmap (never overwriting rival-owned tiles)
                    let mut stamped_tiles = 0u16;
                    for &(dx, dy) in &[
                        (0i32, 0i32),
                        (1, 0),
                        (-1, 0),
                        (0, 1),
                        (0, -1),
                        (1, 1),
                    ] {
                        let ux = (nx as i32 + dx).clamp(1, map_w - 2) as u16;
                        let uy = (ny as i32 + dy).clamp(1, map_h - 2) as u16;
                        let tile_owner = ctx.world.worldmap.get_owner_actor(ux, uy);
                        if (tile_owner == 0 || tile_owner == order.actor_id.0 as u16)
                            && ctx.world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER
                            && ctx.world.worldmap.get_deposit_kind(ux, uy) == DEPOSIT_NONE
                        {
                            ctx.world.worldmap.set_deposit_kind(ux, uy, dep_kind);
                            ctx.world.worldmap.set_deposit_richness(ux, uy, 190);
                            stamped_tiles = stamped_tiles.saturating_add(1);
                        }
                    }

                    let new_seam_id = ctx
                        .world
                        .worldmap
                        .seams
                        .iter()
                        .map(|s| s.id)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1);
                    let seam_kind_name = deposit_name(dep_kind);
                    let seam_name = format!("Deep {} Vein #{new_seam_id}", seam_kind_name);
                    let new_seam = ResourceSeam {
                        id: new_seam_id,
                        name: seam_name.clone(),
                        kind: dep_kind,
                        x: nx,
                        y: ny,
                        tiles: stamped_tiles.max(1),
                        richness_total: 2400,
                        nearest_region: Some(rid),
                        claimed_by_actor: Some(order.actor_id),
                        claimed_region: Some(rid),
                        deep_prospects: 0,
                    };
                    sync_seam_tile_richness(&mut ctx.world.worldmap, &new_seam);
                    ctx.world.worldmap.seams.push(new_seam);
                    ctx.world.record_seam_discovery(order.actor_id, new_seam_id);

                    let summary = format!(
                        "Surveyed and discovered new secondary seam {seam_name} ({seam_kind_name}) at ({nx},{ny}) near {rid} (richness 2400)"
                    );
                    ctx.bus.emit(
                        ctx.tick,
                        "worldmap_v2",
                        EventKind::CitizenMilestone,
                        rid,
                        vec![order.actor_id],
                        serde_json::json!({
                            "kind": "deep_seam_discovered",
                            "seam_id": new_seam_id,
                            "seam_name": seam_name,
                            "seam_kind": seam_kind_name,
                            "x": nx,
                            "y": ny,
                            "richness_total": 2400,
                            "tools_used": tools_used,
                            "timber_used": timber_used,
                            "summary": summary,
                        }),
                        ChronicleTier::Notable,
                    );
                    return Some(OrderOutcome::Accepted { note: summary });
                }

                let seam_idx = seam_idx.unwrap();

                let (tools_used, timber_used) = {
                    let inv = ctx.world.region_inventories.entry(rid).or_default();
                    let t = inv.take_up_to(CommodityKind::Tools, 1);
                    let w = inv.take_up_to(CommodityKind::Timber, 2);
                    let total = (t + w) as u64;
                    inv.consumed_total = inv.consumed_total.saturating_add(total);
                    ctx.world.global_conservation.sunk_consumed = ctx
                        .world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(total);
                    (t, w)
                };
                let _ = recycle_treasury_coin_to_citizens(
                    ctx.world,
                    order.actor_id,
                    rid,
                    None,
                    40.0,
                );

                let (seam_id, seam_name, seam_kind, depth, added, new_richness, seam_snap) = {
                    let seam = &mut ctx.world.worldmap.seams[seam_idx];
                    seam.deep_prospects = seam.deep_prospects.saturating_add(1);
                    let added: u32 = match seam.deep_prospects {
                        1 => 1800,
                        2 => 1200,
                        _ => 800,
                    };
                    seam.richness_total = seam.richness_total.saturating_add(added);
                    (
                        seam.id,
                        seam.name.clone(),
                        seam.kind_name(),
                        seam.deep_prospects,
                        added,
                        seam.richness_total,
                        seam.clone(),
                    )
                };
                sync_seam_tile_richness(&mut ctx.world.worldmap, &seam_snap);
                ctx.world.record_seam_discovery(order.actor_id, seam_id);

                let summary = format!(
                    "Deep-prospected {seam_name} ({seam_kind}) shaft #{depth}/3 near {rid}: +{added} richness (total {new_richness})"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "deep_strata_found",
                        "seam_id": seam_id,
                        "seam_name": seam_name,
                        "seam_kind": seam_kind,
                        "added_richness": added,
                        "richness_total": new_richness,
                        "depth": depth,
                        "tools_used": tools_used,
                        "timber_used": timber_used,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "claim_seam" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let seam_id_raw = order
                    .params
                    .get("seam_id")
                    .or_else(|| order.params.get("seam"))
                    .and_then(|v| v.as_i64())
                    .or_else(|| {
                        order
                            .params
                            .get("seam_id")
                            .or_else(|| order.params.get("seam"))
                            .and_then(|v| v.as_str())
                            .and_then(|s| s.trim().trim_start_matches('#').parse::<i64>().ok())
                    });
                let Some(seam_id_i64) = seam_id_raw.filter(|&id| id > 0) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "claim_seam requires a positive integer 'seam_id'".into(),
                    });
                };
                let seam_id = seam_id_i64 as u32;

                let Some(seam_idx) = ctx.world.worldmap.seams.iter().position(|s| s.id == seam_id)
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown resource seam #{seam_id}"),
                    });
                };

                let (sx, sy, s_kind, s_richness, s_claimed_by, s_nearest, s_name) = {
                    let sm = &ctx.world.worldmap.seams[seam_idx];
                    (
                        sm.x,
                        sm.y,
                        sm.kind,
                        sm.richness_total,
                        sm.claimed_by_actor,
                        sm.nearest_region,
                        sm.name.clone(),
                    )
                };
                if s_richness == 0 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("resource seam #{seam_id} ({s_name}) is depleted"),
                    });
                }
                if s_claimed_by == Some(order.actor_id) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "resource seam #{seam_id} ({s_name}) is already claimed by actor"
                        ),
                    });
                }

                let owned_regions = ctx.world.graph.actor_regions(order.actor_id);
                if owned_regions.is_empty() {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor controls no regions to receive seam output".into(),
                    });
                }
                let mut nearest_rid = owned_regions[0];
                let mut nearest_d2 = i32::MAX;
                for &rid in &owned_regions {
                    if let Some(anc) = ctx.world.worldmap.settlement_anchor(rid) {
                        let dx = anc.x as i32 - sx as i32;
                        let dy = anc.y as i32 - sy as i32;
                        let d2 = dx * dx + dy * dy;
                        if d2 < nearest_d2 || (d2 == nearest_d2 && rid < nearest_rid) {
                            nearest_d2 = d2;
                            nearest_rid = rid;
                        }
                    }
                }

                let has_levy_within = |radius: f32| -> bool {
                    let r2 = radius * radius;
                    ctx.world.levies.iter().any(|lv| {
                        lv.actor_id == order.actor_id
                            && lv.status != LevyStatus::Demobilized
                            && !lv.member_person_ids.is_empty()
                            && {
                                let dx = lv.x - sx as f32;
                                let dy = lv.y - sy as f32;
                                dx * dx + dy * dy <= r2
                            }
                    })
                };

                if let Some(rival) = s_claimed_by {
                    if rival != order.actor_id && !has_levy_within(10.0) {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "seam #{seam_id} ({s_name}) is claimed by rival {rival} — march a CitizenLevy within 10 tiles to seize it"
                            ),
                        });
                    }
                }

                let scout_reached = ctx.world.scout_parties.iter().any(|sp| {
                    if sp.actor_id != order.actor_id {
                        return false;
                    }
                    let dx = sp.x - sx as f32;
                    let dy = sp.y - sy as f32;
                    let near_now = dx * dx + dy * dy <= 32.0 * 32.0;
                    let discovered_before = sp.discoveries.iter().any(|d| d.contains(&s_name));
                    near_now || discovered_before
                });
                let knows_nearest = s_nearest
                    .map(|nr| ctx.world.actor_knows_region(order.actor_id, nr))
                    .unwrap_or(false);
                let knows_seam = ctx.world.actor_knows_seam(order.actor_id, seam_id);
                let reachable = nearest_d2 <= 64 * 64
                    || has_levy_within(32.0)
                    || scout_reached
                    || knows_nearest
                    || knows_seam;
                if !reachable {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "seam #{seam_id} ({s_name}) is undiscovered/out of reach — send a '! scout' or levy near ({sx},{sy}) first"
                        ),
                    });
                }

                if let Some(curr) = ctx.world.currencies.get(&order.actor_id) {
                    if curr.treasury_coin < 30.0 {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "claim_seam requires 30.0 treasury coin (have {:.2})",
                                curr.treasury_coin
                            ),
                        });
                    }
                }

                let (use_timber, use_tools) = {
                    let inv = ctx.world.region_inventories.get(&nearest_rid);
                    let t = inv.map(|i| i.get(CommodityKind::Timber)).unwrap_or(0);
                    let tl = inv.map(|i| i.get(CommodityKind::Tools)).unwrap_or(0);
                    if t >= 4 {
                        (4u32, 0u32)
                    } else if tl >= 2 {
                        (0u32, 2u32)
                    } else {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "claim_seam requires 4 Timber or 2 Tools in nearest region {nearest_rid}"
                            ),
                        });
                    }
                };

                if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                    curr.treasury_coin =
                        ((curr.treasury_coin - 30.0).max(0.0) * 100.0).round() / 100.0;
                }
                {
                    let inv = ctx.world.region_inventories.entry(nearest_rid).or_default();
                    let taken = if use_timber > 0 {
                        inv.take_up_to(CommodityKind::Timber, use_timber)
                    } else {
                        inv.take_up_to(CommodityKind::Tools, use_tools)
                    };
                    inv.consumed_total = inv.consumed_total.saturating_add(taken as u64);
                    ctx.world.global_conservation.sunk_consumed = ctx
                        .world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(taken as u64);
                }

                ctx.world.worldmap.seams[seam_idx].claimed_by_actor = Some(order.actor_id);
                ctx.world.worldmap.seams[seam_idx].claimed_region = Some(nearest_rid);
                ctx.world.record_seam_discovery(order.actor_id, seam_id);
                let outpost_struct = if s_kind == DEPOSIT_CRUDE_OIL_SEEP {
                    STRUCT_OIL_DERRICK
                } else {
                    STRUCT_MINE_SHAFT
                };
                ctx.world.worldmap.set_structure(sx, sy, outpost_struct);
                ctx.world.worldmap.set_owner_actor(sx, sy, order.actor_id.0 as u16);
                ctx.world
                    .worldmap
                    .set_controller_region(sx, sy, nearest_rid.0 as u16);

                let seam_kind_name = deposit_name(s_kind);
                let summary = format!(
                    "Claimed wilderness seam #{seam_id} {s_name} ({seam_kind_name}) at ({sx},{sy}) supplying {nearest_rid}"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    nearest_rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "seam_claimed",
                        "seam_id": seam_id,
                        "seam_name": s_name,
                        "seam_kind": seam_kind_name,
                        "x": sx,
                        "y": sy,
                        "region_id": nearest_rid,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "claim_land" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let Some(x_raw) = order.params.get("x").and_then(|v| v.as_i64()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "claim_land requires integer 'x' and 'y' coordinates".into(),
                    });
                };
                let Some(y_raw) = order.params.get("y").and_then(|v| v.as_i64()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "claim_land requires integer 'x' and 'y' coordinates".into(),
                    });
                };
                if !(10..246).contains(&x_raw) || !(10..246).contains(&y_raw) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "claim_land coordinates ({x_raw},{y_raw}) out of bounds (must be within 10..246)"
                        ),
                    });
                }
                let x = x_raw as u16;
                let y = y_raw as u16;
                let radius = order
                    .params
                    .get("radius")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(16)
                    .clamp(10, 22) as u8;

                let actor_claim_count = ctx
                    .world
                    .land_claims
                    .iter()
                    .filter(|c| c.actor_id == order.actor_id)
                    .count();
                if actor_claim_count >= 12 {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor has reached the maximum of 12 land claims".into(),
                    });
                }

                let treasury = ctx
                    .world
                    .currencies
                    .get(&order.actor_id)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if treasury < 25.0 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "claim_land requires 25.0 treasury coin (have {treasury:.2})"
                        ),
                    });
                }

                // Reachability: within 96 tiles of owned settlement, OR within 36 tiles of owned scout/levy,
                // OR actor has >= 1 completed scout or first contact.
                let near_settlement = ctx.world.worldmap.settlements.iter().any(|s| {
                    s.controller_actor == Some(order.actor_id) && {
                        let dx = s.x as i32 - x as i32;
                        let dy = s.y as i32 - y as i32;
                        dx * dx + dy * dy <= 96 * 96
                    }
                });
                let near_scout = ctx.world.scout_parties.iter().any(|sp| {
                    sp.actor_id == order.actor_id && {
                        let dx = sp.x - x as f32;
                        let dy = sp.y - y as f32;
                        dx * dx + dy * dy <= 36.0 * 36.0
                    }
                });
                let near_levy = ctx.world.levies.iter().any(|lv| {
                    lv.actor_id == order.actor_id
                        && lv.status != LevyStatus::Demobilized
                        && !lv.member_person_ids.is_empty()
                        && {
                            let dx = lv.x - x as f32;
                            let dy = lv.y - y as f32;
                            dx * dx + dy * dy <= 36.0 * 36.0
                        }
                });
                let has_completed_scout_or_contact = ctx
                    .world
                    .scout_parties
                    .iter()
                    .any(|sp| sp.actor_id == order.actor_id && sp.status == "completed")
                    || ctx
                        .world
                        .first_contacts
                        .iter()
                        .any(|fc| fc.actor_a == order.actor_id || fc.actor_b == order.actor_id);

                if !(near_settlement
                    || near_scout
                    || near_levy
                    || has_completed_scout_or_contact)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "claim_land target ({x},{y}) is unreachable — stay within 96 tiles of a settlement, 36 tiles of a scout/levy, or complete a scout expedition first"
                        ),
                    });
                }

                if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                    curr.treasury_coin = round2((curr.treasury_coin - 25.0).max(0.0));
                }

                let claim_id = ctx
                    .world
                    .land_claims
                    .iter()
                    .map(|c| c.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
                let claim_name = order
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("Frontier Claim #{claim_id}"));

                ctx.world.land_claims.push(LandClaim {
                    id: claim_id,
                    actor_id: order.actor_id,
                    name: claim_name.clone(),
                    x,
                    y,
                    radius,
                    claimed_tick: ctx.tick,
                    is_contested: false,
                    contested_by: None,
                });

                // Stamp owner_actor on unclaimed non-water land tiles within radius
                let r_i32 = radius as i32;
                let r2 = r_i32 * r_i32;
                let map_w = ctx.world.worldmap.width as i32;
                let map_h = ctx.world.worldmap.height as i32;
                let owner_u16 = order.actor_id.0 as u16;
                let mut stamped_tiles = 0u32;
                for dy in -r_i32..=r_i32 {
                    let ty = y as i32 + dy;
                    if ty < 0 || ty >= map_h {
                        continue;
                    }
                    for dx in -r_i32..=r_i32 {
                        if dx * dx + dy * dy > r2 {
                            continue;
                        }
                        let tx = x as i32 + dx;
                        if tx < 0 || tx >= map_w {
                            continue;
                        }
                        let ux = tx as u16;
                        let uy = ty as u16;
                        if ctx.world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER
                            && ctx.world.worldmap.get_owner_actor(ux, uy) == 0
                        {
                            ctx.world.worldmap.set_owner_actor(ux, uy, owner_u16);
                            stamped_tiles += 1;
                        }
                    }
                }

                refresh_border_disputes(ctx.world, ctx.bus, ctx.tick);

                let primary_ent = ctx
                    .world
                    .graph
                    .actor_capital_region(order.actor_id)
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next())
                    .unwrap_or(order.actor_id);
                let summary = format!(
                    "Claimed wilderness tract #{claim_id} ({claim_name}) at ({x},{y}) radius {radius} ({stamped_tiles} tiles stamped)"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    primary_ent,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "land_claimed",
                        "claim_id": claim_id,
                        "name": claim_name,
                        "x": x,
                        "y": y,
                        "radius": radius,
                        "stamped_tiles": stamped_tiles,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "renounce_claim" | "cede_claim" => {
                let claim_id_param = order
                    .params
                    .get("claim_id")
                    .or_else(|| order.params.get("id"))
                    .and_then(|v| v.as_i64())
                    .and_then(|n| u32::try_from(n).ok());
                let name_param = order
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                let claim_idx = if let Some(cid) = claim_id_param {
                    let Some(idx) = ctx.world.land_claims.iter().position(|c| c.id == cid) else {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("land claim #{cid} not found"),
                        });
                    };
                    if ctx.world.land_claims[idx].actor_id != order.actor_id {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("actor does not own land claim #{cid}"),
                        });
                    }
                    idx
                } else if let Some(cname) = name_param {
                    let Some(idx) = ctx.world.land_claims.iter().position(|c| {
                        c.actor_id == order.actor_id && c.name.eq_ignore_ascii_case(cname)
                    }) else {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("owned land claim '{cname}' not found"),
                        });
                    };
                    idx
                } else {
                    return Some(OrderOutcome::Rejected {
                        reason: "renounce_claim requires 'claim_id' or 'name'".into(),
                    });
                };

                let owned_claim_count = ctx
                    .world
                    .land_claims
                    .iter()
                    .filter(|c| c.actor_id == order.actor_id)
                    .count();
                let target_claim = &ctx.world.land_claims[claim_idx];
                if owned_claim_count <= 1 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "cannot renounce claim #{} ({}): it is the actor's only land claim",
                            target_claim.id, target_claim.name
                        ),
                    });
                }

                let near_capital = ctx
                    .world
                    .graph
                    .actor_capital_region(order.actor_id)
                    .and_then(|cap_rid| ctx.world.worldmap.settlement_anchor(cap_rid))
                    .map(|anc| {
                        let dx = anc.x as i32 - target_claim.x as i32;
                        let dy = anc.y as i32 - target_claim.y as i32;
                        dx * dx + dy * dy <= 8 * 8
                    })
                    .unwrap_or(false);
                if near_capital {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "cannot renounce claim #{} ({}): cannot withdraw a capital's founding charter within 8 tiles of the capital",
                            target_claim.id, target_claim.name
                        ),
                    });
                }

                let removed = ctx.world.land_claims.remove(claim_idx);

                if ctx.world.worldmap.is_initialized() {
                    let remaining_claims: Vec<(ActorId, i32, i32, i32)> = ctx
                        .world
                        .land_claims
                        .iter()
                        .map(|c| {
                            let r = c.radius as i32;
                            (c.actor_id, c.x as i32, c.y as i32, r * r)
                        })
                        .collect();
                    let r_i32 = removed.radius as i32;
                    let r2 = r_i32 * r_i32;
                    let map_w = ctx.world.worldmap.width as i32;
                    let map_h = ctx.world.worldmap.height as i32;
                    let owner_u16 = order.actor_id.0 as u16;
                    for dy in -r_i32..=r_i32 {
                        let ty = removed.y as i32 + dy;
                        if ty < 0 || ty >= map_h {
                            continue;
                        }
                        for dx in -r_i32..=r_i32 {
                            if dx * dx + dy * dy > r2 {
                                continue;
                            }
                            let tx = removed.x as i32 + dx;
                            if tx < 0 || tx >= map_w {
                                continue;
                            }
                            let ux = tx as u16;
                            let uy = ty as u16;
                            if ctx.world.worldmap.get_owner_actor(ux, uy) != owner_u16 {
                                continue;
                            }
                            if ctx.world.worldmap.get_structure(ux, uy) == STRUCT_SETTLEMENT_HALL
                                || ctx.world.worldmap.get_controller_region(ux, uy) != 0
                            {
                                continue;
                            }
                            let still_owned = remaining_claims.iter().any(|&(aid, cx, cy, cr2)| {
                                aid == order.actor_id
                                    && (tx - cx) * (tx - cx) + (ty - cy) * (ty - cy) <= cr2
                            });
                            if still_owned {
                                continue;
                            }
                            let fallback_owner = remaining_claims
                                .iter()
                                .find(|&&(aid, cx, cy, cr2)| {
                                    aid != order.actor_id
                                        && (tx - cx) * (tx - cx) + (ty - cy) * (ty - cy) <= cr2
                                })
                                .map(|&(aid, _, _, _)| aid.0 as u16)
                                .unwrap_or(0);
                            ctx.world.worldmap.set_owner_actor(ux, uy, fallback_owner);
                        }
                    }
                }

                refresh_border_disputes(ctx.world, ctx.bus, ctx.tick);

                let primary_ent = ctx
                    .world
                    .graph
                    .actor_capital_region(order.actor_id)
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next())
                    .unwrap_or(order.actor_id);
                let actor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&order.actor_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| order.actor_id.to_string());
                let summary = format!(
                    "{actor_name} peacefully renounced frontier claim #{} ({}) at ({},{})",
                    removed.id, removed.name, removed.x, removed.y
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    primary_ent,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "claim_renounced",
                        "claim_id": removed.id,
                        "name": removed.name,
                        "x": removed.x,
                        "y": removed.y,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "land_rights" => {
                let rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|r| ctx.world.graph.regions.contains_key(r))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());
                let Some(rid) = rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "land_rights requires a controlled 'region'".into(),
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
                        reason: format!("actor does not control region {rid} for land_rights"),
                    });
                }

                let Some(tenure_raw) = order.params.get("tenure").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "land_rights requires 'tenure' (commons|freehold|guild_charter|crown_lease)".into(),
                    });
                };
                let Some(tenure) = LandTenure::parse(tenure_raw) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "unknown land tenure '{tenure_raw}' (use commons|freehold|guild_charter|crown_lease)"
                        ),
                    });
                };

                ctx.world.region_tenure.insert(rid, tenure);

                // Immediate ideology nudge on world.region_ideologies[rid]
                let ideo = ctx
                    .world
                    .region_ideologies
                    .entry(rid)
                    .or_insert_with(|| RegionIdeologyState {
                        region_id: rid,
                        profile: IdeologyProfile::default(),
                        dominant_ethos: "Balanced Civic".to_string(),
                        drift_summary: "Land charter enacted".to_string(),
                        war_weariness: 0,
                        tension_score: 8,
                    });
                match tenure {
                    LandTenure::Commons => {
                        ideo.profile.commons_vs_guild =
                            (ideo.profile.commons_vs_guild as i32 - 10).clamp(-100, 100) as i8;
                        ideo.profile.ecology_vs_industry =
                            (ideo.profile.ecology_vs_industry as i32 - 6).clamp(-100, 100) as i8;
                    }
                    LandTenure::Freehold => {
                        ideo.profile.autonomy_vs_state =
                            (ideo.profile.autonomy_vs_state as i32 - 10).clamp(-100, 100) as i8;
                        ideo.profile.open_vs_secret =
                            (ideo.profile.open_vs_secret as i32 - 6).clamp(-100, 100) as i8;
                    }
                    LandTenure::GuildCharter => {
                        ideo.profile.commons_vs_guild =
                            (ideo.profile.commons_vs_guild as i32 + 12).clamp(-100, 100) as i8;
                        ideo.profile.ecology_vs_industry =
                            (ideo.profile.ecology_vs_industry as i32 + 6).clamp(-100, 100) as i8;
                    }
                    LandTenure::CrownLease => {
                        ideo.profile.autonomy_vs_state =
                            (ideo.profile.autonomy_vs_state as i32 + 12).clamp(-100, 100) as i8;
                        ideo.profile.ecology_vs_industry =
                            (ideo.profile.ecology_vs_industry as i32 + 6).clamp(-100, 100) as i8;
                    }
                }
                ideo.dominant_ethos = ideo.profile.dominant_ethos();

                let rname = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());
                let summary = format!("Enacted {} land tenure in {rname} ({rid})", tenure.label());
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "land_rights_enacted",
                        "region_id": rid,
                        "tenure": tenure.code(),
                        "tenure_label": tenure.label(),
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "found_city" | "found_fob" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let kind = if order.verb == "found_fob" {
                    PioneerKind::ForwardBase
                } else {
                    PioneerKind::City
                };
                if ctx.world.graph.regions.len() + ctx.world.pioneer_convoys.len() >= 32 {
                    return Some(OrderOutcome::Rejected {
                        reason: "global settlement cap (32 regions + active pioneer convoys) reached".into(),
                    });
                }

                let Some(x_raw) = order.params.get("x").and_then(|v| v.as_i64()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("{} requires integer 'x' and 'y' coordinates", order.verb),
                    });
                };
                let Some(y_raw) = order.params.get("y").and_then(|v| v.as_i64()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("{} requires integer 'x' and 'y' coordinates", order.verb),
                    });
                };
                if !(16..240).contains(&x_raw) || !(16..240).contains(&y_raw) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "{} coordinates ({x_raw},{y_raw}) out of bounds (must be within 16..240)",
                            order.verb
                        ),
                    });
                }
                let tx = x_raw as u16;
                let ty = y_raw as u16;

                if ctx.world.worldmap.get_biome(tx, ty) == BIOME_RIVER_WATER {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "cannot found settlement on river water at ({tx},{ty})"
                        ),
                    });
                }

                let tile_elev = ctx.world.worldmap.get_elevation(tx, ty);
                if tile_elev > 230 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "elevation too extreme for settlement (>230) at ({tx},{ty}) (elev={tile_elev})"
                        ),
                    });
                }

                let too_close_settlement = ctx.world.worldmap.settlements.iter().any(|s| {
                    let dx = s.x as i32 - tx as i32;
                    let dy = s.y as i32 - ty as i32;
                    dx * dx + dy * dy < 26 * 26
                });
                let too_close_convoy = ctx.world.pioneer_convoys.iter().any(|cv| {
                    !cv.intercepted && {
                        let dx = cv.target_x as i32 - tx as i32;
                        let dy = cv.target_y as i32 - ty as i32;
                        dx * dx + dy * dy < 26 * 26
                    }
                });
                if too_close_settlement || too_close_convoy {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "target ({tx},{ty}) is too close to an existing settlement or pending pioneer target (minimum 26 tiles)"
                        ),
                    });
                }

                // Reachability: within 110 tiles of owned settlement, OR within 40 tiles of owned scout/levy,
                // OR inside an owned LandClaim.
                let near_settlement = ctx.world.worldmap.settlements.iter().any(|s| {
                    s.controller_actor == Some(order.actor_id) && {
                        let dx = s.x as i32 - tx as i32;
                        let dy = s.y as i32 - ty as i32;
                        dx * dx + dy * dy <= 110 * 110
                    }
                });
                let near_scout = ctx.world.scout_parties.iter().any(|sp| {
                    sp.actor_id == order.actor_id && {
                        let dx = sp.x - tx as f32;
                        let dy = sp.y - ty as f32;
                        dx * dx + dy * dy <= 40.0 * 40.0
                    }
                });
                let near_levy = ctx.world.levies.iter().any(|lv| {
                    lv.actor_id == order.actor_id
                        && lv.status != LevyStatus::Demobilized
                        && !lv.member_person_ids.is_empty()
                        && {
                            let dx = lv.x - tx as f32;
                            let dy = lv.y - ty as f32;
                            dx * dx + dy * dy <= 40.0 * 40.0
                        }
                });
                let inside_claim = ctx.world.land_claims.iter().any(|cl| {
                    cl.actor_id == order.actor_id && {
                        let dx = cl.x as i32 - tx as i32;
                        let dy = cl.y as i32 - ty as i32;
                        let r = cl.radius as i32;
                        dx * dx + dy * dy <= r * r
                    }
                });
                if !(near_settlement || near_scout || near_levy || inside_claim) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "{} target ({tx},{ty}) is out of reach (must be within 110 tiles of owned settlement, 40 tiles of scout/levy, or inside an owned land claim)",
                            order.verb
                        ),
                    });
                }

                // Determine origin region (explicit 'from' or actor's most populous owned region)
                let from_rid = if let Some(explicit) =
                    order.params.get("from").and_then(|v| v.as_entity())
                {
                    if ctx
                        .world
                        .graph
                        .region_controller
                        .get(&explicit)
                        .copied()
                        .flatten()
                        != Some(order.actor_id)
                    {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "actor does not control origin region {explicit} for {}",
                                order.verb
                            ),
                        });
                    }
                    explicit
                } else {
                    let owned = ctx.world.graph.actor_regions(order.actor_id);
                    let best = owned.into_iter().max_by_key(|&rid| {
                        let alive = ctx
                            .world
                            .people
                            .iter()
                            .filter(|p| p.alive && p.region_id == rid)
                            .count();
                        (alive, std::cmp::Reverse(rid))
                    });
                    let Some(picked) = best else {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("actor controls no origin region for {}", order.verb),
                        });
                    };
                    picked
                };

                let (settler_need, min_keep, timber_need, stone_need, tools_need, food_need, coin_need) =
                    match kind {
                        PioneerKind::City => (10usize, 24usize, 12u32, 8u32, 4u32, 16u32, 60.0f64),
                        PioneerKind::ForwardBase => {
                            (6usize, 20usize, 8u32, 8u32, 3u32, 12u32, 40.0f64)
                        }
                        PioneerKind::Boomtown => {
                            (8usize, 20usize, 8u32, 6u32, 0u32, 12u32, 0.0f64)
                        }
                    };

                let treasury = ctx
                    .world
                    .currencies
                    .get(&order.actor_id)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if treasury < coin_need {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "{} requires {coin_need:.1} treasury coin (have {treasury:.2})",
                            order.verb
                        ),
                    });
                }

                let (avail_timber, avail_stone, avail_tools, avail_food) = ctx
                    .world
                    .region_inventories
                    .get(&from_rid)
                    .map(|inv| {
                        (
                            inv.get(CommodityKind::Timber),
                            inv.get(CommodityKind::Stone),
                            inv.get(CommodityKind::Tools),
                            inv.get(CommodityKind::Bread) + inv.get(CommodityKind::Grain),
                        )
                    })
                    .unwrap_or((0, 0, 0, 0));
                let timber_pack = avail_timber.min(timber_need);
                let stone_pack = stone_need + timber_need.saturating_sub(timber_pack);
                let tools_pack = avail_tools.min(tools_need);
                if avail_stone < stone_pack || avail_food < food_need {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "{} from {from_rid} requires {} building materials (Timber+Stone, min {stone_need} Stone) and {food_need} Bread/Grain (have Timber={avail_timber}, Stone={avail_stone}, Food={avail_food})",
                            order.verb,
                            timber_need + stone_need
                        ),
                    });
                }

                let settlers = match pick_pioneer_settlers(ctx.world, from_rid, settler_need, min_keep)
                {
                    Ok(s) => s,
                    Err(reason) => return Some(OrderOutcome::Rejected { reason }),
                };

                let target_name = order
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| {
                        let seq =
                            ctx.world.graph.regions.len() + ctx.world.pioneer_convoys.len() + 1;
                        match kind {
                            PioneerKind::ForwardBase => format!("Bastion {seq}"),
                            _ => format!("New Hold {seq}"),
                        }
                    });

                let convoy_id = dispatch_pioneer_convoy(
                    ctx.world,
                    ctx.bus,
                    ctx.tick,
                    order.actor_id,
                    from_rid,
                    kind,
                    target_name.clone(),
                    tx,
                    ty,
                    settlers,
                    timber_pack,
                    stone_pack,
                    tools_pack,
                    food_need,
                    coin_need,
                );

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Dispatched {} pioneer convoy #{convoy_id} ({settler_need} settlers) from {from_rid} toward {target_name} ({tx},{ty})",
                        kind.label()
                    ),
                })
            }
            "build_dam" => {
                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_dam requires a valid owned 'region'".into(),
                    });
                };
                if !ctx.world.graph.regions.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown region {rid} for build_dam"),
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
                        reason: "actor must own target region to build a river sluice dam".into(),
                    });
                }
                if ctx.world.river_dams.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("region {rid} already has a river sluice dam"),
                    });
                }

                let has_materials = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| {
                        inv.get(CommodityKind::Stone) >= 8 && inv.get(CommodityKind::Timber) >= 6
                    })
                    .unwrap_or(false);
                if !has_materials {
                    let (have_s, have_t) = ctx
                        .world
                        .region_inventories
                        .get(&rid)
                        .map(|inv| (inv.get(CommodityKind::Stone), inv.get(CommodityKind::Timber)))
                        .unwrap_or((0, 0));
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "build_dam requires 8 Stone and 6 Timber in {rid} (have {have_s} Stone, {have_t} Timber)"
                        ),
                    });
                }
                if let Some(inv) = ctx.world.region_inventories.get_mut(&rid) {
                    inv.try_take(CommodityKind::Stone, 8);
                    inv.try_take(CommodityKind::Timber, 6);
                    inv.consumed_total = inv.consumed_total.saturating_add(14);
                }
                ctx.world.global_conservation.sunk_consumed = ctx
                    .world
                    .global_conservation
                    .sunk_consumed
                    .saturating_add(14);

                ctx.world.river_dams.insert(
                    rid,
                    RiverDam {
                        region_id: rid,
                        owner_actor: order.actor_id,
                        built_tick: ctx.tick,
                        integrity: 1.0,
                        upstream_bonus: 0.22,
                        downstream_cut: 0.28,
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
                    "Constructed River Sluice Dam at {rname} ({rid}) using 8 Stone and 6 Timber"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::AquiferShifted,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "river_dam_built",
                        "region_id": rid,
                        "owner_actor": order.actor_id,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "breach_dam" => {
                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "breach_dam requires a valid 'region'".into(),
                    });
                };
                let Some(existing_dam) = ctx.world.river_dams.get(&rid).cloned() else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("no river sluice dam exists in region {rid}"),
                    });
                };
                let owner = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten();
                let is_owner = owner == Some(order.actor_id);
                let is_sieging = ctx
                    .world
                    .active_sieges
                    .iter()
                    .any(|s| s.region_id == rid && s.attacker_actor_id == order.actor_id);
                let is_border_disputed = ctx.world.border_disputes.iter().any(|d| {
                    (d.actor_a == order.actor_id && owner == Some(d.actor_b))
                        || (d.actor_b == order.actor_id && owner == Some(d.actor_a))
                });
                let has_nearby_levy = ctx
                    .world
                    .worldmap
                    .settlement_anchor(rid)
                    .map(|sa| {
                        ctx.world.levies.iter().any(|lv| {
                            lv.actor_id == order.actor_id
                                && lv.status != LevyStatus::Demobilized
                                && !lv.member_person_ids.is_empty()
                                && {
                                    let dx = lv.x - (sa.x as f32);
                                    let dy = lv.y - (sa.y as f32);
                                    dx * dx + dy * dy <= 16.0 * 16.0
                                }
                        })
                    })
                    .unwrap_or(false);
                if !is_owner && !is_sieging && !is_border_disputed && !has_nearby_levy {
                    return Some(OrderOutcome::Rejected {
                        reason: "breach_dam requires controlling or contesting the target region"
                            .into(),
                    });
                }

                ctx.world.river_dams.remove(&rid);
                // Immediate partial downstream flow restoration before next hydrology refresh
                if let Some((river_id, dam_pos)) = ctx
                    .world
                    .region_river_metrics
                    .get(&rid)
                    .map(|rm| (rm.river_id, rm.river_pos_pct))
                {
                    if let Some(rm) = ctx.world.region_river_metrics.get_mut(&rid) {
                        rm.water_flow = round2(rm.water_flow.min(1.0));
                    }
                    for (&other_rid, rm) in ctx.world.region_river_metrics.iter_mut() {
                        if other_rid != rid && rm.river_id == river_id && rm.river_pos_pct > dam_pos
                        {
                            rm.water_flow = round2((rm.water_flow + 0.12).min(1.0));
                        }
                    }
                }

                let rname = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());
                let summary = format!("River Sluice Dam at {rname} ({rid}) was breached and dismantled");
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::AquiferShifted,
                    rid,
                    vec![order.actor_id, existing_dam.owner_actor],
                    serde_json::json!({
                        "kind": "river_dam_breached",
                        "region_id": rid,
                        "actor_id": order.actor_id,
                        "former_owner": existing_dam.owner_actor,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "upgrade_corridor" => {
                let from_rid = order
                    .params
                    .get("from")
                    .or_else(|| order.params.get("from_region"))
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id));
                let to_rid = order
                    .params
                    .get("to")
                    .or_else(|| order.params.get("to_region"))
                    .and_then(|v| v.as_entity());
                let (Some(from_rid), Some(to_rid)) = (from_rid, to_rid) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "upgrade_corridor requires valid 'from' and 'to' region ids".into(),
                    });
                };
                if from_rid == to_rid {
                    return Some(OrderOutcome::Rejected {
                        reason: "upgrade_corridor requires two distinct regions".into(),
                    });
                }

                let Some(corr_idx) = ctx.world.worldmap.corridors.iter().position(|c| {
                    (c.from_region == from_rid && c.to_region == to_rid)
                        || (c.from_region == to_rid && c.to_region == from_rid)
                }) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "no built corridor exists between {from_rid} and {to_rid} — run '! build_corridor' first"
                        ),
                    });
                };
                let cur_tier = ctx.world.worldmap.corridors[corr_idx].tier;
                if cur_tier >= 4 {
                    return Some(OrderOutcome::Rejected {
                        reason: "corridor is already at maximum tier 4 (electric_rail)".into(),
                    });
                }

                let from_owned = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&from_rid)
                    .copied()
                    .flatten()
                    == Some(order.actor_id);
                let to_owned = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&to_rid)
                    .copied()
                    .flatten()
                    == Some(order.actor_id);
                if !from_owned && !to_owned {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor must control either endpoint to upgrade a corridor".into(),
                    });
                }

                let next_tier = cur_tier + 1;
                let (mat, qty, tech_req): (CommodityKind, u32, Option<TechDomain>) = match next_tier {
                    1 => (CommodityKind::Stone, 6, None),
                    2 => (CommodityKind::Timber, 6, None),
                    3 => (CommodityKind::IronIngot, 4, Some(TechDomain::SteamPower)),
                    4 => (CommodityKind::CopperWire, 3, Some(TechDomain::ElectricalGrid)),
                    _ => unreachable!(),
                };

                let mut owned_endpoints = Vec::new();
                if from_owned {
                    owned_endpoints.push(from_rid);
                }
                if to_owned {
                    owned_endpoints.push(to_rid);
                }
                if let Some(domain) = tech_req {
                    let has_tech = owned_endpoints
                        .iter()
                        .any(|&erid| actor_knows_tech_domain(ctx.world, order.actor_id, erid, domain));
                    if !has_tech {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "upgrade to tier {next_tier} ({}) requires {} technology",
                                corridor_tier_name(next_tier),
                                domain.code()
                            ),
                        });
                    }
                }

                let pay_rid = owned_endpoints
                    .iter()
                    .copied()
                    .find(|erid| {
                        ctx.world
                            .region_inventories
                            .get(erid)
                            .map(|inv| inv.get(mat) >= qty)
                            .unwrap_or(false)
                    });
                let Some(pay_rid) = pay_rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "insufficient {} for corridor tier {next_tier} upgrade (need {qty} in an owned endpoint)",
                            mat.label()
                        ),
                    });
                };

                if let Some(inv) = ctx.world.region_inventories.get_mut(&pay_rid) {
                    inv.try_take(mat, qty);
                    inv.consumed_total = inv.consumed_total.saturating_add(qty as u64);
                }
                ctx.world.global_conservation.sunk_consumed = ctx
                    .world
                    .global_conservation
                    .sunk_consumed
                    .saturating_add(qty as u64);
                ctx.world.worldmap.corridors[corr_idx].tier = next_tier;

                let from_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&from_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| from_rid.to_string());
                let to_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&to_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| to_rid.to_string());
                let tier_name = corridor_tier_name(next_tier);
                let speed_mult = corridor_tier_speed_mult(next_tier);
                let summary = format!(
                    "Upgraded corridor {from_name}–{to_name} to tier {next_tier} ({tier_name}, {speed_mult:.2}x speed) using {qty} {}",
                    mat.label()
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    from_rid,
                    vec![order.actor_id, to_rid],
                    serde_json::json!({
                        "kind": "corridor_upgraded",
                        "from_region": from_rid,
                        "to_region": to_rid,
                        "tier": next_tier,
                        "tier_name": tier_name,
                        "speed_mult": speed_mult,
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
        if !world.worldmap.is_initialized() {
            return;
        }
        let stats: Vec<(RegionId, i64, i64)> = world
            .worldmap
            .settlements
            .iter()
            .map(|s| {
                let nearby_herds = world
                    .worldmap
                    .herds
                    .iter()
                    .filter(|h| {
                        let dx = h.x - (s.x as f32);
                        let dy = h.y - (s.y as f32);
                        dx * dx + dy * dy <= 26.0 * 26.0
                    })
                    .count() as i64;
                let core_structs = world
                    .worldmap
                    .chunk(s.x / WORLD_CHUNK_SIZE, s.y / WORLD_CHUNK_SIZE)
                    .map(|ch| ch.structure.iter().filter(|&&st| st != STRUCT_NONE).count() as i64)
                    .unwrap_or(0);
                (s.region_id, nearby_herds, core_structs)
            })
            .collect();

        for (rid, nearby_herds, core_structs) in stats {
            world
                .truth
                .set_measured(rid, "worldmap.herds", FieldValue::Int(nearby_herds));
            world
                .truth
                .set_measured(rid, "worldmap.structures", FieldValue::Int(core_structs));
        }

        // Reflect gentle downstream hydrology impact onto regional truth metrics
        let river_impacts: Vec<(RegionId, f64, f64)> = world
            .region_river_metrics
            .iter()
            .filter(|(_, m)| m.effluent > 0.22 || m.water_flow < 0.72)
            .map(|(&rid, m)| (rid, m.effluent, m.water_flow))
            .collect();
        for (rid, effluent, water_flow) in river_impacts {
            let mut sal_delta = 0.0f64;
            let mut yield_delta = 0.0f64;
            if effluent > 0.22 {
                sal_delta += effluent * 0.012;
                yield_delta -= effluent * 0.012;
            }
            if water_flow < 0.72 {
                sal_delta += 0.005;
            }
            if sal_delta > 0.0 {
                let cur_sal = world
                    .truth
                    .get_hidden(rid, "eco.salinity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.25);
                let next_sal = (cur_sal + sal_delta).clamp(0.05, 0.95);
                world
                    .truth
                    .set_hidden(rid, "eco.salinity", FieldValue::Float(next_sal));
            }
            if yield_delta < 0.0 {
                let cur_y = world
                    .truth
                    .get_measured(rid, "eco.yield_ratio")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.80);
                let next_y = (cur_y + yield_delta).clamp(0.20, 1.40);
                world
                    .truth
                    .set_measured(rid, "eco.yield_ratio", FieldValue::Float(next_y));
            }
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
mod pass3a_tests {
    use super::*;
    use crate::default_v1_modules;

    #[test]
    fn durable_seam_discovery_survives_scout_pruning() {
        let cfg = LegendsConfig {
            region_count: 8,
            actor_count: 4,
            prehistory_years: 100,
        };
        let (w, b) = LegendsGenerator::generate("pass3a_durable_seam", 30306, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let cap_rid = engine.world.graph.actor_capital_region(actor_id).unwrap();

        // Pick a remote unclaimed seam > 70 tiles away from all owned settlements and clear nearest_region
        let owned_anchors: Vec<(u16, u16)> = engine
            .world
            .worldmap
            .settlements
            .iter()
            .filter(|s| s.controller_actor == Some(actor_id))
            .map(|s| (s.x, s.y))
            .collect();
        let target_seam = engine
            .world
            .worldmap
            .seams
            .iter_mut()
            .find(|sm| {
                sm.claimed_by_actor.is_none()
                    && sm.richness_total > 100
                    && owned_anchors.iter().all(|&(ax, ay)| {
                        let dx = sm.x as i32 - ax as i32;
                        let dy = sm.y as i32 - ay as i32;
                        dx * dx + dy * dy > 70 * 70
                    })
            })
            .expect("expected remote wilderness seam > 70 tiles from actor settlements");
        target_seam.nearest_region = None;
        let seam_id = target_seam.id;
        let sx = target_seam.x;
        let sy = target_seam.y;

        // Place an active scout within 5 tiles of the seam so one tick discovers it into known_seams_by_actor
        engine.world.scout_parties.push(ScoutParty {
            id: 1,
            actor_id,
            origin_region_id: cap_rid,
            x: (sx.saturating_sub(2)) as f32,
            y: sy as f32,
            target_x: sx,
            target_y: sy,
            status: "exploring".into(),
            ticks_active: 1,
            discoveries: Vec::new(),
        });
        engine.step_n(1);

        assert!(
            engine.world.actor_knows_seam(actor_id, seam_id),
            "expected scout passing within 20 tiles to persist seam #{seam_id} in known_seams_by_actor"
        );

        // Now mark that scout completed and flood 25 newer completed scouts so scout #1 is pruned!
        engine.world.scout_parties[0].status = "completed".into();
        for k in 2..=26u32 {
            engine.world.scout_parties.push(ScoutParty {
                id: k,
                actor_id,
                origin_region_id: cap_rid,
                x: 12.0,
                y: 12.0,
                target_x: 12,
                target_y: 12,
                status: "completed".into(),
                ticks_active: 5,
                discoveries: Vec::new(),
            });
        }
        engine.step_n(1);
        assert!(
            engine.world.scout_parties.len() <= 20
                && !engine.world.scout_parties.iter().any(|s| s.id == 1),
            "expected original scout #1 to be pruned by 20-scout retention cap"
        );
        assert!(
            engine.world.actor_knows_seam(actor_id, seam_id),
            "expected known_seams_by_actor to retain seam #{seam_id} after scout pruning"
        );

        // Claim the seam now that scout #1 is completely gone — must succeed via durable seam memory!
        engine
            .world
            .region_inventories
            .entry(cap_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::Timber, 20);
        if let Some(c) = engine.world.currencies.get_mut(&actor_id) {
            c.treasury_coin = 300.0;
        }
        let mut p = BTreeMap::new();
        p.insert("seam_id".into(), FieldValue::Int(seam_id as i64));
        engine.submit_order(actor_id, "claim_seam", p);
        engine.step_n(1);

        let claimed = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == seam_id)
            .unwrap();
        assert_eq!(
            claimed.claimed_by_actor,
            Some(actor_id),
            "expected claim_seam to succeed using durable known_seams_by_actor after scout pruning"
        );
    }

    #[test]
    fn settlement_decline_abandons_collapsed_noncapital_and_exhausted_prospect_finds_secondary_seam() {
        let cfg = LegendsConfig {
            region_count: 8,
            actor_count: 2,
            prehistory_years: 100,
        };
        let (w, b) = LegendsGenerator::generate("pass3a_abandon_seam", 30307, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let cap_rid = engine.world.graph.actor_capital_region(actor_id).unwrap();
        let non_cap_rid = engine
            .world
            .graph
            .actor_regions(actor_id)
            .into_iter()
            .find(|&r| r != cap_rid)
            .expect("expected at least one non-capital region");

        // 1. Exhaust all local seams around capital at depth 3 -> prospect discovers secondary seam
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(cap_rid)
            .map(|a| (a.x, a.y))
            .unwrap();
        for sm in &mut engine.world.worldmap.seams {
            let dx = sm.x as i32 - ax as i32;
            let dy = sm.y as i32 - ay as i32;
            if dx * dx + dy * dy <= 44 * 44 {
                sm.deep_prospects = 3;
                sm.richness_total = 0;
            }
        }
        {
            let inv = engine.world.region_inventories.entry(cap_rid).or_default();
            inv.stocks.insert(CommodityKind::Tools, 10);
            inv.stocks.insert(CommodityKind::Timber, 20);
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_id) {
            c.treasury_coin = 300.0;
        }
        let seams_before = engine.world.worldmap.seams.len();
        let mut p = BTreeMap::new();
        p.insert("region".into(), FieldValue::Entity(cap_rid));
        engine.submit_order(actor_id, "prospect", p);
        engine.step_n(1);
        assert_eq!(
            engine.world.worldmap.seams.len(),
            seams_before + 1,
            "expected exhausted depth-3 prospect to discover a brand-new secondary seam"
        );
        assert!(
            engine
                .world
                .worldmap
                .seams
                .last()
                .unwrap()
                .name
                .starts_with("Deep "),
            "expected newly discovered secondary seam name to start with 'Deep '"
        );

        // 2. Depopulate non-capital settlement and run past two 60-tick checks (120 collapse ticks)
        let (nx, ny) = engine
            .world
            .worldmap
            .settlement_anchor(non_cap_rid)
            .map(|a| (a.x, a.y))
            .unwrap();
        for p in &mut engine.world.people {
            if p.region_id == non_cap_rid {
                p.alive = false;
            }
        }
        if let Some(nsid) = engine.world.graph.region_primary_site(non_cap_rid) {
            if let Some(cohorts) = engine.world.pops.get_mut(&nsid) {
                for c in cohorts.iter_mut() {
                    c.size = 0;
                }
            }
            if let Some(mkt) = engine.world.markets.get_mut(&nsid) {
                mkt.prices.insert(ResourceKind::Food, 5.0);
            }
        }
        // Step through tick 60 and tick 120
        let target_ticks = 120u64.saturating_sub(engine.world.tick);
        engine.step_n(target_ticks);

        assert_eq!(
            engine.world.worldmap.get_structure(nx, ny),
            STRUCT_RUIN_SITE,
            "expected collapsed non-capital settlement hall to become STRUCT_RUIN_SITE after 120 collapse ticks"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.primary_entity == non_cap_rid
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "settlement_abandoned"
            }),
            "expected Historic settlement_abandoned milestone"
        );
    }

    #[test]
    fn v40_river_dam_boosts_upstream_cuts_downstream_and_breach_removes_it() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v40_river_dam_test", 94002, &cfg);
        let mut engine = SimEngine::new(w, b, vec![Box::new(WorldmapV2Module)]);

        // Tick 1 seeds continental river hydrology
        engine.step_n(1);

        let (up_rid, down_rid, up_owner) = engine
            .world
            .river_hydrology
            .iter()
            .find_map(|rh| {
                for i in 0..rh.affected_regions.len().saturating_sub(1) {
                    let up = rh.affected_regions[i];
                    let down = rh.affected_regions[i + 1];
                    let pos_ok = engine
                        .world
                        .region_river_metrics
                        .get(&up)
                        .zip(engine.world.region_river_metrics.get(&down))
                        .map(|(u, d)| d.river_pos_pct > u.river_pos_pct)
                        .unwrap_or(false);
                    if !pos_ok {
                        continue;
                    }
                    if let Some(owner) = engine
                        .world
                        .graph
                        .region_controller
                        .get(&up)
                        .copied()
                        .flatten()
                    {
                        return Some((up, down, owner));
                    }
                }
                None
            })
            .expect("expected at least one river with an owned upstream settlement and downstream neighbor");

        // Supply physical materials (8 Stone + 6 Timber) for dam construction
        {
            let inv = engine.world.region_inventories.entry(up_rid).or_default();
            inv.add(CommodityKind::Stone, 12);
            inv.add(CommodityKind::Timber, 10);
        }
        let up_flow_before = engine.world.region_river_metrics[&up_rid].water_flow;
        let down_flow_before = engine.world.region_river_metrics[&down_rid].water_flow;

        let mut build_params = BTreeMap::new();
        build_params.insert("region".into(), FieldValue::Entity(up_rid));
        engine.submit_order(up_owner, "build_dam", build_params);
        engine.step_n(6); // executes build_dam at tick 2 and runs dam hydrology effect at tick 6

        assert!(
            engine.world.river_dams.contains_key(&up_rid),
            "expected RiverDam recorded on {up_rid}"
        );
        let up_flow_after = engine.world.region_river_metrics[&up_rid].water_flow;
        let down_flow_after = engine.world.region_river_metrics[&down_rid].water_flow;
        assert!(
            up_flow_after > up_flow_before,
            "expected dam to boost upstream water_flow ({up_flow_before:.2} -> {up_flow_after:.2})"
        );
        assert!(
            down_flow_after < down_flow_before,
            "expected dam to cut downstream water_flow ({down_flow_before:.2} -> {down_flow_after:.2})"
        );

        // Breach the dam and confirm removal
        let mut breach_params = BTreeMap::new();
        breach_params.insert("region".into(), FieldValue::Entity(up_rid));
        engine.submit_order(up_owner, "breach_dam", breach_params);
        engine.step_n(1);
        assert!(
            !engine.world.river_dams.contains_key(&up_rid),
            "expected breach_dam to remove RiverDam from {up_rid}"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::AquiferShifted
                    && e.primary_entity == up_rid
                    && e.payload["kind"] == "river_dam_breached"
            }),
            "expected Notable river_dam_breached event"
        );
    }
}
