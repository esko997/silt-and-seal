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

/// Strictly conserved builder wage distributor into alive citizens' `coin_savings` (capped at 500.0).
fn distribute_builder_wages(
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

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct CityV1 {}

fn count_kind(grid: &DistrictGrid, kind: DistrictTileKind) -> usize {
    grid.cells.iter().filter(|c| c.kind == kind).count()
}

fn adjacent_kind_count(grid: &DistrictGrid, x: u8, y: u8, kind: DistrictTileKind) -> usize {
    let dirs: [(i8, i8); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    dirs.iter()
        .filter(|&&(dx, dy)| {
            let nx = x as i8 + dx;
            let ny = y as i8 + dy;
            if nx < 0 || ny < 0 || nx >= grid.width as i8 || ny >= grid.height as i8 {
                return false;
            }
            grid.get(nx as u8, ny as u8)
                .map(|c| c.kind == kind && c.is_complete())
                .unwrap_or(false)
        })
        .count()
}

fn pick_build_spot(
    grid: &DistrictGrid,
    prefer_adj: &[DistrictTileKind],
    prefer_planned: bool,
    extend_fringe: bool,
) -> Option<(u8, u8)> {
    let mut tier0: Vec<(u8, u8)> = Vec::new();
    let mut tier1: Vec<(u8, u8)> = Vec::new();
    let mut tier2: Vec<(u8, u8)> = Vec::new();

    for y in 1..=14u8 {
        for x in 1..=14u8 {
            if grid.is_occupied(x, y) {
                continue;
            }
            let adj_ok = prefer_adj
                .iter()
                .any(|&k| grid.has_adjacent_kind(x, y, k));
            let aligned = !prefer_planned || (x % 2 == 0 || y % 2 == 0);
            if adj_ok && aligned {
                if extend_fringe && prefer_adj.len() == 1 {
                    if adjacent_kind_count(grid, x, y, prefer_adj[0]) == 1 {
                        tier0.push((x, y));
                    } else {
                        tier1.push((x, y));
                    }
                } else {
                    tier0.push((x, y));
                }
            } else if adj_ok {
                tier1.push((x, y));
            } else if aligned {
                tier2.push((x, y));
            }
        }
    }

    let pool = if !tier0.is_empty() {
        tier0
    } else if !tier1.is_empty() {
        tier1
    } else if !tier2.is_empty() {
        tier2
    } else {
        let mut any = Vec::new();
        for y in 1..=14u8 {
            for x in 1..=14u8 {
                if !grid.is_occupied(x, y) {
                    any.push((x, y));
                }
            }
        }
        any
    };

    if extend_fringe {
        pool.into_iter().max_by_key(|&(x, y)| {
            let dist = (x as i16 - 7).abs() + (y as i16 - 7).abs();
            (dist, std::cmp::Reverse((y, x)))
        })
    } else {
        pool.into_iter().min_by_key(|&(x, y)| {
            let dist = (x as i16 - 7).abs() + (y as i16 - 7).abs();
            (dist, y, x)
        })
    }
}

fn pick_adjacent_spot(
    grid: &DistrictGrid,
    prefer_adj: &[DistrictTileKind],
    prefer_planned: bool,
    extend_fringe: bool,
) -> Option<(u8, u8)> {
    let mut tier0: Vec<(u8, u8)> = Vec::new();
    let mut tier1: Vec<(u8, u8)> = Vec::new();

    for y in 1..=14u8 {
        for x in 1..=14u8 {
            if grid.is_occupied(x, y) {
                continue;
            }
            let adj_ok = prefer_adj
                .iter()
                .any(|&k| grid.has_adjacent_kind(x, y, k));
            if !adj_ok {
                continue;
            }
            let aligned = !prefer_planned || (x % 2 == 0 || y % 2 == 0);
            if aligned {
                if extend_fringe && prefer_adj.len() == 1 {
                    if adjacent_kind_count(grid, x, y, prefer_adj[0]) == 1 {
                        tier0.push((x, y));
                    } else {
                        tier1.push((x, y));
                    }
                } else {
                    tier0.push((x, y));
                }
            } else {
                tier1.push((x, y));
            }
        }
    }

    let pool = if !tier0.is_empty() { tier0 } else { tier1 };
    if extend_fringe {
        pool.into_iter().max_by_key(|&(x, y)| {
            let dist = (x as i16 - 7).abs() + (y as i16 - 7).abs();
            (dist, std::cmp::Reverse((y, x)))
        })
    } else {
        pool.into_iter().min_by_key(|&(x, y)| {
            let dist = (x as i16 - 7).abs() + (y as i16 - 7).abs();
            (dist, y, x)
        })
    }
}

impl SimModule for CityV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "city.v1".to_string(),
            slot: Some("city".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec!["economy.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "city.roads".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "tiles".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "city.buildings".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "tiles".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "city.quarries".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "tiles".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "city.under_construction".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "tiles".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "set_charter".into(),
                    summary: "Set region urban planning charter (region, charter=organic|planned)"
                        .into(),
                },
                OrderVerbSpec {
                    verb: "zone_tile".into(),
                    summary: "Zone/build structure in region 16x16 district (region, kind, x?, y?)"
                        .into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "set_charter" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing region id".into(),
                    });
                };
                if ctx.world.graph.region_controller.get(&rid).copied().flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control target region".into(),
                    });
                }
                let Some(charter_s) = order.params.get("charter").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing charter (organic|planned)".into(),
                    });
                };
                let charter = match charter_s.trim().to_ascii_lowercase().as_str() {
                    "organic" | "organic_sprawl" | "sprawl" => UrbanCharter::OrganicSprawl,
                    "planned" | "planned_grid" | "grid" => UrbanCharter::PlannedGrid,
                    _ => {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("unknown urban charter '{charter_s}'"),
                        });
                    }
                };
                let grid = ctx
                    .world
                    .districts
                    .entry(rid)
                    .or_insert_with(|| DistrictGrid::new(rid, charter));
                grid.charter = charter;
                Some(OrderOutcome::Accepted {
                    note: format!("set urban charter in {rid} to {charter:?}"),
                })
            }
            "zone_tile" | "build" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing region id".into(),
                    });
                };
                if ctx.world.graph.region_controller.get(&rid).copied().flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control target region".into(),
                    });
                }
                let Some(kind_s) = order.params.get("kind").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing structure kind".into(),
                    });
                };
                let Some(kind) = DistrictTileKind::parse(kind_s) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown district tile kind '{kind_s}'"),
                    });
                };

                if kind == DistrictTileKind::Sluice {
                    let existing_sluices = ctx
                        .world
                        .districts
                        .get(&rid)
                        .map(|g| count_kind(g, DistrictTileKind::Sluice))
                        .unwrap_or(0);
                    if existing_sluices >= 4 {
                        return Some(OrderOutcome::Rejected {
                            reason: "town already has max sluice tiles (4); use '! repair' to restore pre-collapse sluice integrity".into(),
                        });
                    }
                }

                let coin_cost = match kind {
                    DistrictTileKind::Archive
                    | DistrictTileKind::Sluice
                    | DistrictTileKind::Vault => 65.0,
                    _ => 35.0,
                };
                let treasury = ctx
                    .world
                    .currencies
                    .get(&order.actor_id)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if treasury < coin_cost {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "insufficient treasury coin ({treasury:.1} < {coin_cost:.1})"
                        ),
                    });
                }

                let explicit_xy = match (
                    order.params.get("x").and_then(|v| v.as_i64()),
                    order.params.get("y").and_then(|v| v.as_i64()),
                ) {
                    (Some(x), Some(y)) => Some((x, y)),
                    (Some(_), None) | (None, Some(_)) => {
                        return Some(OrderOutcome::Rejected {
                            reason: "both x and y coordinates must be specified together".into(),
                        });
                    }
                    (None, None) => None,
                };

                let grid = ctx
                    .world
                    .districts
                    .entry(rid)
                    .or_insert_with(|| DistrictGrid::new(rid, UrbanCharter::OrganicSprawl));
                let (x, y) = if let Some((ix, iy)) = explicit_xy {
                    if !(1..=14).contains(&ix) || !(1..=14).contains(&iy) {
                        return Some(OrderOutcome::Rejected {
                            reason: "coordinates must be within 1..=14".into(),
                        });
                    }
                    let ux = ix as u8;
                    let uy = iy as u8;
                    if grid.is_occupied(ux, uy) {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("district cell ({ux},{uy}) is already occupied"),
                        });
                    }
                    (ux, uy)
                } else {
                    let prefer_planned = grid.charter == UrbanCharter::PlannedGrid;
                    let Some(pos) = pick_build_spot(
                        grid,
                        &[DistrictTileKind::Road, DistrictTileKind::Canal],
                        prefer_planned,
                        false,
                    ) else {
                        return Some(OrderOutcome::Rejected {
                            reason: "no available buildable cell in district".into(),
                        });
                    };
                    pos
                };

                grid.set_cell(DistrictCell::under_construction(
                    x,
                    y,
                    kind,
                    BuilderOrigin::SovereignDecree,
                    None,
                ));

                if !ctx.world.region_inventories.is_empty() {
                    // Closed-loop v2 bridge: recycle construction coin into living citizens'
                    // `coin_savings` as conserved builder wages and consume physical materials
                    // (`Timber`, `Stone`, `ClayBrick`) when present in warehouse stock.
                    let mut recipients: Vec<(u32, usize)> = ctx
                        .world
                        .people
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.alive && p.region_id == rid)
                        .map(|(pi, p)| (p.id, pi))
                        .collect();
                    if recipients.is_empty() {
                        let owned: BTreeSet<RegionId> = ctx
                            .world
                            .graph
                            .actor_regions(order.actor_id)
                            .into_iter()
                            .collect();
                        recipients = ctx
                            .world
                            .people
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| p.alive && owned.contains(&p.region_id))
                            .map(|(pi, p)| (p.id, pi))
                            .collect();
                    }
                    recipients.sort_by_key(|&(pid, _)| pid);
                    let recipient_indices: Vec<usize> =
                        recipients.into_iter().map(|(_, pi)| pi).collect();

                    let debit = if recipient_indices.is_empty() {
                        coin_cost
                    } else {
                        distribute_builder_wages(
                            &mut ctx.world.people,
                            &recipient_indices,
                            coin_cost,
                        )
                    };
                    if debit > 0.0 {
                        if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                            curr.treasury_coin = round2((curr.treasury_coin - debit).max(0.0));
                        }
                    }

                    let mat_reqs: [(CommodityKind, u32); 3] = match kind {
                        DistrictTileKind::Archive
                        | DistrictTileKind::Sluice
                        | DistrictTileKind::Vault
                        | DistrictTileKind::Granary
                        | DistrictTileKind::Shrine
                        | DistrictTileKind::Quarry => [
                            (CommodityKind::Stone, 4),
                            (CommodityKind::ClayBrick, 3),
                            (CommodityKind::Timber, 3),
                        ],
                        _ => [
                            (CommodityKind::Timber, 4),
                            (CommodityKind::Stone, 3),
                            (CommodityKind::ClayBrick, 2),
                        ],
                    };
                    let mut total_mat_sunk: u64 = 0;
                    if let Some(inv) = ctx.world.region_inventories.get_mut(&rid) {
                        for (mat, need) in mat_reqs {
                            let taken = inv.take_up_to(mat, need);
                            if taken > 0 {
                                inv.consumed_total =
                                    inv.consumed_total.saturating_add(taken as u64);
                                total_mat_sunk = total_mat_sunk.saturating_add(taken as u64);
                            }
                        }
                    }
                    if total_mat_sunk > 0 {
                        ctx.world.global_conservation.sunk_consumed = ctx
                            .world
                            .global_conservation
                            .sunk_consumed
                            .saturating_add(total_mat_sunk);
                    }
                } else {
                    if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                        curr.treasury_coin = (curr.treasury_coin - coin_cost).max(0.0);
                    }
                    if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                        ctx.world
                            .pending_stock_deltas
                            .push((sid, ResourceKind::Salvage, -12));
                    }
                }

                ctx.bus.emit(
                    ctx.tick,
                    "city.v1",
                    EventKind::BuildingStarted,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": kind.as_str(),
                        "x": x,
                        "y": y,
                        "builder": "sovereign_decree",
                    }),
                    ChronicleTier::Minor,
                );

                Some(OrderOutcome::Accepted {
                    note: format!("zoned {} at ({x},{y}) in {rid}", kind.as_str()),
                })
            }
            _ => None,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();

        // A. Advance Active Construction
        for &rid in &rids {
            let builders_pop: i64 = ctx
                .world
                .graph
                .region_primary_site(rid)
                .and_then(|sid| ctx.world.pops.get(&sid))
                .map(|cohorts| {
                    cohorts
                        .iter()
                        .filter(|c| {
                            matches!(
                                c.profession,
                                Profession::Salvagers | Profession::WaterKeepers
                            )
                        })
                        .map(|c| c.size.max(0))
                        .sum()
                })
                .unwrap_or(0);
            let step: u8 = if builders_pop > 220 { 2 } else { 1 };

            let mut completed: Vec<(DistrictTileKind, u8, u8, BuilderOrigin)> = Vec::new();
            if let Some(grid) = ctx.world.districts.get_mut(&rid) {
                for cell in &mut grid.cells {
                    let was_complete = cell.is_complete();
                    if !was_complete {
                        cell.progress = cell.progress.saturating_add(step).min(cell.total_work);
                        if cell.is_complete() {
                            completed.push((cell.kind, cell.x, cell.y, cell.builder));
                        }
                    }
                }
            }

            for (kind, x, y, builder) in completed {
                let tier = match kind {
                    DistrictTileKind::Road
                    | DistrictTileKind::Tenement
                    | DistrictTileKind::FarmTerrace => ChronicleTier::Minor,
                    DistrictTileKind::Quarry
                    | DistrictTileKind::Bazaar
                    | DistrictTileKind::Granary
                    | DistrictTileKind::Archive
                    | DistrictTileKind::Sluice
                    | DistrictTileKind::Shrine
                    | DistrictTileKind::Vault => ChronicleTier::Notable,
                    _ => ChronicleTier::Minor,
                };
                ctx.bus.emit(
                    ctx.tick,
                    "city.v1",
                    EventKind::BuildingCompleted,
                    rid,
                    vec![],
                    serde_json::json!({
                        "kind": kind.as_str(),
                        "x": x,
                        "y": y,
                        "builder": format!("{:?}", builder),
                    }),
                    tier,
                );

                if kind == DistrictTileKind::Archive {
                    if let Some(arc) = ctx
                        .world
                        .graph
                        .archives
                        .values_mut()
                        .find(|a| a.region_id == rid)
                    {
                        arc.capacity_slots = arc.capacity_slots.saturating_add(4);
                    } else {
                        let controller = ctx
                            .world
                            .graph
                            .region_controller
                            .get(&rid)
                            .copied()
                            .flatten();
                        let rname = ctx
                            .world
                            .graph
                            .regions
                            .get(&rid)
                            .map(|r| r.name.clone())
                            .unwrap_or_else(|| rid.to_string());
                        let arc_site_id = ctx.world.graph.alloc_id();
                        ctx.world.graph.sites.insert(
                            arc_site_id,
                            Site {
                                id: arc_site_id,
                                region_id: rid,
                                name: format!("{rname} Scriptorium"),
                                site_kind: SiteKind::Archive,
                                tier: 1,
                                integrity: 0.90,
                                biography: vec![ProvenanceEvent {
                                    tick: ctx.tick,
                                    actor: controller,
                                    action: "built".into(),
                                    detail: format!("Archive built at ({x},{y}) in {rname}"),
                                }],
                            },
                        );
                        ctx.world
                            .graph
                            .site_controller
                            .insert(arc_site_id, controller);
                        if let Some(reg) = ctx.world.graph.regions.get_mut(&rid) {
                            reg.site_ids.push(arc_site_id);
                        }
                        let arc_id = ctx.world.graph.alloc_id();
                        ctx.world.graph.archives.insert(
                            arc_id,
                            Archive {
                                id: arc_id,
                                site_id: arc_site_id,
                                region_id: rid,
                                capacity_slots: 8,
                                entries: BTreeMap::new(),
                            },
                        );
                    }
                }
            }
        }

        // B. Real Physical Yields (every 15 ticks)
        if ctx.tick % 15 == 0 {
            for &rid in &rids {
                let Some(sid) = ctx.world.graph.region_primary_site(rid) else {
                    continue;
                };

                if let Some(grid) = ctx.world.districts.get(&rid) {
                    let quarries = grid.count_completed(DistrictTileKind::Quarry) as i64;
                    let farms = grid.count_completed(DistrictTileKind::FarmTerrace) as i64;
                    let workshops = grid.count_completed(DistrictTileKind::Workshop) as i64;

                    if quarries > 0 {
                        ctx.world.pending_stock_deltas.push((
                            sid,
                            ResourceKind::Salvage,
                            quarries * 6,
                        ));
                    }
                    if farms > 6 {
                        ctx.world.pending_stock_deltas.push((
                            sid,
                            ResourceKind::Food,
                            (farms - 6) * 4,
                        ));
                    }
                    if workshops > 0 && ctx.world.region_inventories.is_empty() {
                        if let Some(owner) = ctx
                            .world
                            .graph
                            .region_controller
                            .get(&rid)
                            .copied()
                            .flatten()
                        {
                            if let Some(curr) = ctx.world.currencies.get_mut(&owner) {
                                curr.treasury_coin += (workshops as f64) * 5.0;
                            }
                        }
                    }
                }
            }
        }

        // C. Bottom-Up Civilian Enterprise & Organic Sprawl (every 10 ticks)
        if ctx.tick % 10 == 0 {
            for &rid in &rids {
                let Some(sid) = ctx.world.graph.region_primary_site(rid) else {
                    continue;
                };
                let (total_pop, salv_wealth, wk_size, farmer_surv) = ctx
                    .world
                    .pops
                    .get(&sid)
                    .map(|cohorts| {
                        let mut tot = 0i64;
                        let mut salv_pop = 0i64;
                        let mut salv_w_sum = 0.0;
                        let mut wk_pop = 0i64;
                        let mut farm_pop = 0i64;
                        let mut farm_surv_sum = 0.0;
                        for c in cohorts {
                            let sz = c.size.max(0);
                            tot += sz;
                            match c.profession {
                                Profession::Salvagers => {
                                    salv_pop += sz;
                                    salv_w_sum += (sz as f64) * c.wealth;
                                }
                                Profession::WaterKeepers => {
                                    wk_pop += sz;
                                }
                                Profession::Farmers => {
                                    farm_pop += sz;
                                    farm_surv_sum += (sz as f64) * c.need_survival;
                                }
                                _ => {}
                            }
                        }
                        let sw = if salv_pop > 0 {
                            salv_w_sum / salv_pop as f64
                        } else {
                            0.0
                        };
                        let fs = if farm_pop > 0 {
                            farm_surv_sum / farm_pop as f64
                        } else {
                            0.0
                        };
                        (tot, sw, wk_pop, fs)
                    })
                    .unwrap_or((0, 0.0, 0, 0.0));

                let mut started: Option<(DistrictTileKind, u8, u8)> = None;
                if let Some(grid) = ctx.world.districts.get_mut(&rid) {
                    if grid.active_construction_count() < 2 && grid.cells.len() < 85 {
                        let planned = grid.charter == UrbanCharter::PlannedGrid;
                        if !planned || ctx.tick % 30 == 0 {
                            let roads = count_kind(grid, DistrictTileKind::Road);
                            let quarries = count_kind(grid, DistrictTileKind::Quarry);
                            let canals = count_kind(grid, DistrictTileKind::Canal);
                            let farms = count_kind(grid, DistrictTileKind::FarmTerrace);
                            let tenements = count_kind(grid, DistrictTileKind::Tenement);
                            let workshops = count_kind(grid, DistrictTileKind::Workshop);
                            let bazaars = count_kind(grid, DistrictTileKind::Bazaar);
                            let housing_threshold =
                                ((tenements + workshops + bazaars) as i64) * 140 + 600;

                            let candidate: Option<(DistrictTileKind, u8, u8, Option<Profession>)> =
                                if planned {
                                    // Under PlannedGrid, civilians only build housing/farms along existing sovereign roads
                                    if farmer_surv > 0.40 && farms < 14 {
                                        pick_adjacent_spot(
                                            grid,
                                            &[DistrictTileKind::Road],
                                            true,
                                            false,
                                        )
                                        .map(|(x, y)| {
                                            (
                                                DistrictTileKind::FarmTerrace,
                                                x,
                                                y,
                                                Some(Profession::Farmers),
                                            )
                                        })
                                    } else if total_pop > housing_threshold {
                                        pick_adjacent_spot(
                                            grid,
                                            &[DistrictTileKind::Road],
                                            true,
                                            false,
                                        )
                                        .map(|(x, y)| {
                                            (
                                                DistrictTileKind::Tenement,
                                                x,
                                                y,
                                                Some(Profession::Farmers),
                                            )
                                        })
                                    } else {
                                        None
                                    }
                                } else {
                                    // Under OrganicSprawl, civilians freely lay out enterprises
                                    let mut pick = None;
                                    if salv_wealth > 11.0 && quarries < 3 && roads < 28 {
                                        let lay_road =
                                            ((rid.0 + ctx.tick / 10) % 2 == 0) || quarries >= 2;
                                        if lay_road {
                                            pick = pick_adjacent_spot(
                                                grid,
                                                &[DistrictTileKind::Road],
                                                false,
                                                true,
                                            )
                                            .map(|(x, y)| {
                                                (
                                                    DistrictTileKind::Road,
                                                    x,
                                                    y,
                                                    Some(Profession::Salvagers),
                                                )
                                            });
                                        } else {
                                            pick = pick_adjacent_spot(
                                                grid,
                                                &[DistrictTileKind::Road],
                                                false,
                                                true,
                                            )
                                            .map(|(x, y)| {
                                                (
                                                    DistrictTileKind::Quarry,
                                                    x,
                                                    y,
                                                    Some(Profession::Salvagers),
                                                )
                                            });
                                        }
                                    }
                                    if pick.is_none() && wk_size > 90 && canals < 18 {
                                        pick = pick_adjacent_spot(
                                            grid,
                                            &[DistrictTileKind::Canal],
                                            false,
                                            true,
                                        )
                                        .map(|(x, y)| {
                                            (
                                                DistrictTileKind::Canal,
                                                x,
                                                y,
                                                Some(Profession::WaterKeepers),
                                            )
                                        });
                                    }
                                    if pick.is_none() && farmer_surv > 0.40 && farms < 14 {
                                        pick = pick_adjacent_spot(
                                            grid,
                                            &[DistrictTileKind::Canal, DistrictTileKind::Road],
                                            false,
                                            false,
                                        )
                                        .map(|(x, y)| {
                                            (
                                                DistrictTileKind::FarmTerrace,
                                                x,
                                                y,
                                                Some(Profession::Farmers),
                                            )
                                        });
                                    }
                                    if pick.is_none() && total_pop > housing_threshold {
                                        let (kind, prof) = if bazaars < 2 && workshops >= 1 {
                                            (DistrictTileKind::Bazaar, Profession::Salvagers)
                                        } else if workshops * 2 <= tenements {
                                            (DistrictTileKind::Workshop, Profession::Salvagers)
                                        } else {
                                            (DistrictTileKind::Tenement, Profession::Farmers)
                                        };
                                        pick = pick_adjacent_spot(
                                            grid,
                                            &[DistrictTileKind::Road],
                                            false,
                                            false,
                                        )
                                        .map(|(x, y)| (kind, x, y, Some(prof)));
                                    }
                                    pick
                                };

                            if let Some((kind, x, y, owner_prof)) = candidate {
                                grid.set_cell(DistrictCell::under_construction(
                                    x,
                                    y,
                                    kind,
                                    BuilderOrigin::CivilianEnterprise,
                                    owner_prof,
                                ));
                                started = Some((kind, x, y));
                            }
                        }
                    }
                }

                if let Some((kind, x, y)) = started {
                    let tier = if kind == DistrictTileKind::Road {
                        ChronicleTier::Silent
                    } else {
                        ChronicleTier::Minor
                    };
                    ctx.bus.emit(
                        ctx.tick,
                        "city.v1",
                        EventKind::BuildingStarted,
                        rid,
                        vec![],
                        serde_json::json!({
                            "kind": kind.as_str(),
                            "x": x,
                            "y": y,
                            "builder": "civilian_enterprise",
                        }),
                        tier,
                    );
                }
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let stats: Vec<(RegionId, i64, i64, i64, i64)> = world
            .districts
            .iter()
            .map(|(&rid, grid)| {
                let roads = grid.count_completed(DistrictTileKind::Road) as i64;
                let quarries = grid.count_completed(DistrictTileKind::Quarry) as i64;
                let buildings = grid
                    .cells
                    .iter()
                    .filter(|c| {
                        c.is_complete()
                            && !matches!(c.kind, DistrictTileKind::Road | DistrictTileKind::Canal)
                    })
                    .count() as i64;
                let under_construction = grid.active_construction_count() as i64;
                (rid, roads, buildings, quarries, under_construction)
            })
            .collect();

        for (rid, roads, buildings, quarries, under_construction) in stats {
            world
                .truth
                .set_measured(rid, "city.roads", FieldValue::Int(roads));
            world
                .truth
                .set_measured(rid, "city.buildings", FieldValue::Int(buildings));
            world
                .truth
                .set_measured(rid, "city.quarries", FieldValue::Int(quarries));
            world.truth.set_measured(
                rid,
                "city.under_construction",
                FieldValue::Int(under_construction),
            );
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap()
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}
