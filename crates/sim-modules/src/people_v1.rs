use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PeopleV1 {
    #[serde(default)]
    pub last_outbreak_tick: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub last_festival_tick: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub active_outbreak: BTreeMap<RegionId, bool>,
    #[serde(default)]
    pub quarantined_until: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub housing_capacity_cache: BTreeMap<RegionId, usize>,
}

const YOUNG_FIRST_NAMES: &[&str] = &[
    "Maren", "Bram", "Tala", "Orrin", "Ilsa", "Pell", "Yara", "Daro", "Sable", "Kestrel",
    "Vane", "Nox", "Riven", "Harrow", "Cora", "Linden", "Sora", "Fenn", "Orla", "Bex",
    "Jora", "Thane", "Vela", "Garr", "Nira", "Dax", "Milo", "Asha", "Torin", "Edda",
];

const APPRENTICE_ROLES: &[HumanRole] = &[
    HumanRole::Farmer,
    HumanRole::Farmer,
    HumanRole::WaterBearer,
    HumanRole::Builder,
    HumanRole::Stonecutter,
    HumanRole::Baker,
    HumanRole::SporeForager,
    HumanRole::Scribe,
    HumanRole::Healer,
];

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Deterministically seed real non-zero `Aptitudes` (`30..=85`) for a newborn/apprentice citizen,
/// blending living household parents' aptitudes (when non-zero) with small deterministic variation.
fn seed_newborn_aptitudes(seed: u64, pid: u32, people: &[Person], members: &[usize]) -> Aptitudes {
    let h = splitmix64(
        seed ^ (pid as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA971_70DE,
    );
    let mut sum_str = 0u32;
    let mut sum_dex = 0u32;
    let mut sum_wit = 0u32;
    let mut sum_att = 0u32;
    let mut sum_pre = 0u32;
    let mut cnt = 0u32;
    for &idx in members {
        if let Some(p) = people.get(idx) {
            if p.aptitudes.strength > 0 || p.aptitudes.dexterity > 0 || p.aptitudes.wit > 0 {
                sum_str += p.aptitudes.strength as u32;
                sum_dex += p.aptitudes.dexterity as u32;
                sum_wit += p.aptitudes.wit as u32;
                sum_att += p.aptitudes.attunement as u32;
                sum_pre += p.aptitudes.presence as u32;
                cnt += 1;
            }
        }
    }
    let blend = |sum: u32, shift: u32| -> u8 {
        let byte = ((h >> shift) & 0xFF) as u8;
        if cnt > 0 {
            let avg = (sum / cnt) as i16;
            let delta = (byte % 19) as i16 - 9;
            (avg + delta).clamp(30, 85) as u8
        } else {
            30 + (byte % 56)
        }
    };
    Aptitudes {
        strength: blend(sum_str, 0),
        dexterity: blend(sum_dex, 8),
        wit: blend(sum_wit, 16),
        attunement: blend(sum_att, 24),
        presence: blend(sum_pre, 32),
    }
}

/// Strictly conserved coin distributor into living citizens' `coin_savings` (capped at `500.0`).
/// Works in exact integer cents and returns the exact amount absorbed.
fn distribute_coin_capped(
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

/// Strictly conserved civic expenditure: verifies sovereign treasury covers `cost`, then recycles
/// deducted coin directly into living local citizens' `coin_savings` (capped at `500.0`, deducting
/// only what citizens absorb so total world coin conservation remains exact).
fn charge_civic_coin(
    world: &mut WorldState,
    actor_id: ActorId,
    rid: RegionId,
    cost: f64,
) -> Result<(), String> {
    if let Some(curr) = world.currencies.get(&actor_id) {
        if curr.treasury_coin + 1e-6 < cost {
            return Err(format!(
                "insufficient treasury coin ({:.1} < {cost:.1})",
                curr.treasury_coin
            ));
        }
    } else {
        return Ok(());
    }

    let mut local_recipients: Vec<(u32, usize)> = world
        .people
        .iter()
        .enumerate()
        .filter(|(_, p)| p.alive && p.region_id == rid)
        .map(|(pi, p)| (p.id, pi))
        .collect();
    local_recipients.sort_by_key(|&(pid, _)| pid);
    let recipient_indices: Vec<usize> = local_recipients.into_iter().map(|(_, pi)| pi).collect();

    let absorbed = distribute_coin_capped(&mut world.people, &recipient_indices, cost);
    if absorbed > 0.0 {
        if let Some(curr) = world.currencies.get_mut(&actor_id) {
            curr.treasury_coin = round2((curr.treasury_coin - absorbed).max(0.0));
        }
    }
    Ok(())
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn last_journal_tick(p: &Person) -> u64 {
    p.journal
        .last()
        .and_then(|s| s.strip_prefix('t'))
        .and_then(|rest| rest.split(':').next())
        .and_then(|num| num.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Compute per-region housing + workplace carrying capacity (`houses * 12 + workplaces * 8`).
fn compute_region_housing_capacities(
    world: &WorldState,
    rids: &[RegionId],
) -> BTreeMap<RegionId, usize> {
    let mut houses_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
    let mut reg_by_u16: BTreeMap<u16, RegionId> = BTreeMap::new();
    for &rid in rids {
        reg_by_u16.insert(rid.0 as u16, rid);
    }
    if world.worldmap.is_initialized() {
        for ch in &world.worldmap.chunks {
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
    } else {
        for &rid in rids {
            let tenements = world
                .districts
                .get(&rid)
                .map(|g| {
                    g.cells
                        .iter()
                        .filter(|c| c.kind == DistrictTileKind::Tenement && c.is_complete())
                        .count()
                })
                .unwrap_or(0);
            houses_by_region.insert(rid, 8 + tenements * 2);
        }
    }

    let mut workplaces_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
    for wp in &world.workplaces {
        *workplaces_by_region.entry(wp.region_id).or_insert(0) += 1;
    }

    let mut cap_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
    for &rid in rids {
        let houses = houses_by_region.get(&rid).copied().unwrap_or(0);
        let workplaces = workplaces_by_region.get(&rid).copied().unwrap_or(0);
        let cap = (houses * 12 + workplaces * 8).max(24);
        cap_by_region.insert(rid, cap);
    }
    cap_by_region
}

/// Strictly conserve coin_savings on citizen death: transfer savings to living household members
/// in the same region (capped at `500.0` each), escheat overflow to the region owner's treasury,
/// or distribute overflow across living same-region citizens in neutral/unowned towns so ZERO coin
/// is destroyed; also remove the deceased citizen from their former workplace roster.
fn settle_deceased_estates(
    world: &mut WorldState,
    deaths: Vec<(u32, RegionId, u32, f64, Option<u32>)>,
) {
    const CAP_CENTS: i64 = 50_000;
    for (dead_pid, rid, hh_id, estate_coin, wp_opt) in deaths {
        if let Some(wp_id) = wp_opt {
            if let Some(wp) = world.workplaces.iter_mut().find(|w| w.id == wp_id) {
                wp.worker_ids.retain(|&id| id != dead_pid);
            }
        }
        let mut rem_cents = (estate_coin.max(0.0) * 100.0).round() as i64;
        if rem_cents <= 0 {
            continue;
        }

        // 1. Transfer to living household heirs in same region, capped at 500.0 each
        for other in &mut world.people {
            if rem_cents <= 0 {
                break;
            }
            if other.alive
                && other.region_id == rid
                && other.household_id == hh_id
                && other.id != dead_pid
            {
                let cur_cents = (other.coin_savings.max(0.0) * 100.0).round() as i64;
                let room_cents = (CAP_CENTS - cur_cents).max(0);
                let give = rem_cents.min(room_cents);
                if give > 0 {
                    other.coin_savings = round2(((cur_cents + give) as f64) / 100.0);
                    rem_cents -= give;
                }
            }
        }

        // 2. Escheat overflow to region owner's treasury, or distribute across living same-region
        //    citizens in neutral/unowned towns so zero coin is destroyed.
        if rem_cents > 0 {
            let rem_coin = round2((rem_cents as f64) / 100.0);
            let escheated = if let Some(owner_aid) =
                world.graph.region_controller.get(&rid).copied().flatten()
            {
                if let Some(curr) = world.currencies.get_mut(&owner_aid) {
                    curr.treasury_coin = round2(curr.treasury_coin + rem_coin);
                    true
                } else {
                    false
                }
            } else {
                false
            };

            if !escheated {
                let mut local_citizens: Vec<(u32, usize)> = world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, other)| {
                        other.alive && other.region_id == rid && other.id != dead_pid
                    })
                    .map(|(pi, other)| (other.id, pi))
                    .collect();
                local_citizens.sort_by_key(|&(pid, _)| pid);
                let local_indices: Vec<usize> =
                    local_citizens.into_iter().map(|(_, pi)| pi).collect();
                let absorbed_local =
                    distribute_coin_capped(&mut world.people, &local_indices, rem_coin);
                let leftover = round2((rem_coin - absorbed_local).max(0.0));
                if leftover > 0.0 {
                    let mut fallback_citizens: Vec<(u32, usize)> = world
                        .people
                        .iter()
                        .enumerate()
                        .filter(|(_, other)| other.alive && other.id != dead_pid)
                        .map(|(pi, other)| (other.id, pi))
                        .collect();
                    fallback_citizens.sort_by_key(|&(pid, _)| pid);
                    let fallback_indices: Vec<usize> =
                        fallback_citizens.into_iter().map(|(_, pi)| pi).collect();
                    let _ = distribute_coin_capped(&mut world.people, &fallback_indices, leftover);
                }
            }
        }
    }
}

fn step_toward(x: &mut u8, y: &mut u8, tx: u8, ty: u8, steps: u8) {
    for _ in 0..steps {
        if *x < tx {
            *x += 1;
        } else if *x > tx {
            *x -= 1;
        } else if *y < ty {
            *y += 1;
        } else if *y > ty {
            *y -= 1;
        } else {
            break;
        }
    }
}

impl SimModule for PeopleV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "people.v1".to_string(),
            slot: Some("people".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec!["city.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "people.count".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "citizens".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "people.sick".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "citizens".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "people.avg_mood".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "score".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "people.building".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "citizens".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "plant_reeds".into(),
                    summary: "Seed SaltReed clusters along canal banks in region to naturally desalinate soil (region)".into(),
                },
                OrderVerbSpec {
                    verb: "commission_healers".into(),
                    summary: "Train 3 local healers & sanitize canal water in region (region)".into(),
                },
                OrderVerbSpec {
                    verb: "quarantine".into(),
                    summary: "Order 20-tick home quarantine for sick citizens in region to halt airborne spread (region)".into(),
                },
                OrderVerbSpec {
                    verb: "sponsor_festival".into(),
                    summary: "Sponsor a civic harvest festival (45 coin) to lift citizen mood & calm unrest (region)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        if !matches!(
            order.verb.as_str(),
            "plant_reeds" | "commission_healers" | "quarantine" | "sponsor_festival"
        ) {
            return None;
        }

        let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
            return Some(OrderOutcome::Rejected {
                reason: "missing region id".into(),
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
                reason: "actor does not control target region".into(),
            });
        }
        let rname = ctx
            .world
            .graph
            .regions
            .get(&rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| rid.to_string());

        match order.verb.as_str() {
            "plant_reeds" => {
                if let Err(reason) = charge_civic_coin(ctx.world, order.actor_id, rid, 15.0) {
                    return Some(OrderOutcome::Rejected { reason });
                }
                let mut planted = 0usize;
                if let Some(bio) = ctx.world.biospheres.get_mut(&rid) {
                    let w = bio.width;
                    let h = bio.height;
                    for &prefer_non_crop in &[true, false] {
                        if planted >= 16 {
                            break;
                        }
                        for &y in &[19u8, 22u8] {
                            if y >= h || planted >= 16 {
                                break;
                            }
                            for x in 0..w {
                                if planted >= 16 {
                                    break;
                                }
                                let cell = bio.get_mut(x, y);
                                if cell.organism == OrganismKind::SaltReed {
                                    continue;
                                }
                                if prefer_non_crop && cell.organism == OrganismKind::GrainCrop {
                                    continue;
                                }
                                cell.organism = OrganismKind::SaltReed;
                                cell.biomass = 110;
                                cell.salt = cell.salt.saturating_sub(15);
                                planted += 1;
                            }
                        }
                    }
                }
                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "summary": format!(
                            "Water-bearers planted Salt-Reeds along {rname}'s canals to leach alkali crust."
                        ),
                        "planted": planted,
                    }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("planted {planted} Salt-Reed clusters along {rname}'s canals"),
                })
            }
            "commission_healers" => {
                if let Err(reason) = charge_civic_coin(ctx.world, order.actor_id, rid, 35.0) {
                    return Some(OrderOutcome::Rejected { reason });
                }
                let mut candidates: Vec<(usize, u8, u32)> = ctx
                    .world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && p.region_id == rid && p.role != HumanRole::Healer)
                    .map(|(idx, p)| (idx, p.diligence, p.id))
                    .collect();
                candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
                let mut promoted = 0usize;
                for (idx, _, _) in candidates.into_iter().take(3) {
                    let p = &mut ctx.world.people[idx];
                    p.role = HumanRole::Healer;
                    p.skill = p.skill.saturating_add(15).min(100);
                    p.work_x = 18;
                    p.work_y = 12;
                    p.log_event(ctx.tick, "Commissioned as town healer");
                    promoted += 1;
                }

                let mut is_canal_district = [false; 256];
                if let Some(dgrid) = ctx.world.districts.get(&rid) {
                    for cell in &dgrid.cells {
                        if cell.x < 16 && cell.y < 16 && cell.kind == DistrictTileKind::Canal {
                            is_canal_district[(cell.y as usize) * 16 + (cell.x as usize)] = true;
                        }
                    }
                }
                let mut sanitized_cells = 0usize;
                if let Some(bio) = ctx.world.biospheres.get_mut(&rid) {
                    let w = bio.width as usize;
                    let h = bio.height as usize;
                    for y in 0..h {
                        let canal_band = y == 20 || y == 21;
                        let dy_row = (y / 2).min(15) * 16;
                        for x in 0..w {
                            let di = dy_row + (x / 2).min(15);
                            if canal_band || is_canal_district[di] {
                                let cell = &mut bio.cells[y * w + x];
                                if cell.pathogen_load > 0 {
                                    cell.pathogen_load /= 2;
                                    if cell.pathogen_load == 0 {
                                        cell.pathogen_id = 0;
                                    }
                                    sanitized_cells += 1;
                                }
                            }
                        }
                    }
                }

                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::HealerTreatedOutbreak,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "commissioned_healers": promoted,
                        "sanitized_cells": sanitized_cells,
                        "summary": format!(
                            "Commissioned {promoted} local healers and sanitized canal water in {rname}."
                        ),
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "commissioned {promoted} healers and sanitized {sanitized_cells} canal cells in {rname}"
                    ),
                })
            }
            "quarantine" => {
                let actor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&order.actor_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| order.actor_id.to_string());
                let until_tick = ctx.tick + 20;
                self.quarantined_until.insert(rid, until_tick);
                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "summary": format!(
                            "{actor_name} enacted a 20-tick public health quarantine in {rname}."
                        ),
                        "until_tick": until_tick,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("enacted public health quarantine in {rname} until t{until_tick}"),
                })
            }
            "sponsor_festival" => {
                if let Err(reason) = charge_civic_coin(ctx.world, order.actor_id, rid, 45.0) {
                    return Some(OrderOutcome::Rejected { reason });
                }
                let mut boosted = 0usize;
                let mut mood_sum: i64 = 0;
                for p in &mut ctx.world.people {
                    if p.alive && p.region_id == rid {
                        p.mood = p.mood.saturating_add(18).min(100);
                        p.stress = p.stress.saturating_sub(10);
                        boosted += 1;
                        mood_sum += p.mood as i64;
                    }
                }
                for est in ctx.world.graph.estates.values_mut() {
                    if est.region_id == rid {
                        est.unrest = (est.unrest - 0.14).max(0.02);
                    }
                }
                self.last_festival_tick.insert(rid, ctx.tick);
                let avg_mood = if boosted > 0 {
                    mood_sum / (boosted as i64)
                } else {
                    0
                };
                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::TownFestivalHeld,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "sponsored_by": order.actor_id,
                        "avg_mood": avg_mood,
                        "alive": boosted,
                        "summary": format!("Civic harvest festival sponsored in {rname}."),
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("sponsored harvest festival in {rname} ({boosted} citizens celebrated)"),
                })
            }
            _ => None,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;
        let world = &mut *ctx.world;
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();

        // Precompute O(1) per-region lookups
        if tick == 1 || tick % 12 == 0 || self.housing_capacity_cache.is_empty() {
            self.housing_capacity_cache = compute_region_housing_capacities(world, &rids);
        }
        let mut alive_count_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
        for p in &world.people {
            if p.alive {
                *alive_count_by_region.entry(p.region_id).or_insert(0) += 1;
            }
        }
        let mut has_workplaces_by_region: BTreeMap<RegionId, bool> = BTreeMap::new();
        for wp in &world.workplaces {
            has_workplaces_by_region.insert(wp.region_id, true);
        }

        let mut primary_site_by_region: BTreeMap<RegionId, SiteId> = BTreeMap::new();
        let mut food_cost_by_region: BTreeMap<RegionId, i32> = BTreeMap::new();
        let mut food_price_by_region: BTreeMap<RegionId, f64> = BTreeMap::new();
        let mut has_food_by_region: BTreeMap<RegionId, bool> = BTreeMap::new();
        let mut inv_food_by_region: BTreeMap<RegionId, i64> = BTreeMap::new();
        let has_closed_loop = !world.region_inventories.is_empty();
        let mut under_construction_by_region: BTreeMap<RegionId, (u8, u8)> = BTreeMap::new();
        let mut unrest_acc: BTreeMap<RegionId, (f64, usize)> = BTreeMap::new();
        for est in world.graph.estates.values() {
            let e = unrest_acc.entry(est.region_id).or_insert((0.0, 0));
            e.0 += est.unrest;
            e.1 += 1;
        }
        let mut target_mood_by_region: BTreeMap<RegionId, i8> = BTreeMap::new();

        for &rid in &rids {
            if let Some(sid) = world.graph.region_primary_site(rid) {
                primary_site_by_region.insert(rid, sid);
                let fprice = world
                    .markets
                    .get(&sid)
                    .and_then(|m| m.prices.get(&ResourceKind::Food).copied())
                    .unwrap_or(1.0);
                food_price_by_region.insert(rid, fprice);
                food_cost_by_region.insert(rid, (fprice * 4.0).round().clamp(2.0, 24.0) as i32);
            } else {
                food_price_by_region.insert(rid, 1.0);
                food_cost_by_region.insert(rid, 4);
            }
            let inv_food: i64 = world
                .region_inventories
                .get(&rid)
                .map(|inv| {
                    inv.get(CommodityKind::Bread) as i64
                        + inv.get(CommodityKind::Grain) as i64
                        + inv.get(CommodityKind::Livestock) as i64
                })
                .unwrap_or(0);
            let legacy_food: i64 = world
                .truth
                .get_measured(rid, "stocks.food")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let has_food = inv_food > 0 || legacy_food > 0;
            has_food_by_region.insert(rid, has_food);
            inv_food_by_region.insert(rid, inv_food);

            if let Some(grid) = world.districts.get(&rid) {
                if let Some(cell) = grid.cells.iter().find(|c| !c.is_complete()) {
                    under_construction_by_region.insert(rid, (cell.x, cell.y));
                }
            }
            let fprice = food_price_by_region.get(&rid).copied().unwrap_or(1.0);
            let avg_unrest = unrest_acc
                .get(&rid)
                .map(|&(s, c)| if c > 0 { s / (c as f64) } else { 0.15 })
                .unwrap_or(0.15);
            let active_ob = self.active_outbreak.get(&rid).copied().unwrap_or(false);
            let has_storm = world
                .truth
                .entities
                .get(&rid)
                .map(|t| t.symptoms.contains("sym:glass_storm"))
                .unwrap_or(false);
            let alive_cnt = alive_count_by_region.get(&rid).copied().unwrap_or(0);
            let capacity = self
                .housing_capacity_cache
                .get(&rid)
                .copied()
                .unwrap_or(200)
                .max(24);
            let region_tax = world.region_taxes.get(&rid).copied().unwrap_or(0.20);

            let mut base_target: i32 = 58;
            if !has_food {
                base_target -= 26;
            } else if inv_food > 0 && inv_food < ((alive_cnt as i64) / 4).max(8) && legacy_food < 40
            {
                base_target -= 10;
            } else if fprice <= 1.25 {
                base_target += 6;
            } else if fprice >= 2.2 {
                base_target -= 14;
            } else if fprice >= 1.6 {
                base_target -= 7;
            }
            if region_tax > 0.25 {
                base_target -= ((region_tax - 0.25) * 80.0).round() as i32;
            }
            if alive_cnt > capacity {
                let excess_pct = ((alive_cnt - capacity) * 100) / capacity;
                base_target -= ((excess_pct as i32) / 3).min(24);
            }
            base_target -= (avg_unrest * 22.0).round() as i32;
            if active_ob {
                base_target -= 14;
            }
            if has_storm {
                base_target -= 8;
            }
            target_mood_by_region.insert(rid, base_target.clamp(-45, 68) as i8);
        }

        // Snapshot symptomatic citizens per region: (person_idx, home_x, home_y)
        let mut sick_by_region: BTreeMap<RegionId, Vec<(usize, u8, u8)>> = BTreeMap::new();
        for (idx, p) in world.people.iter().enumerate() {
            if p.alive && p.infection_stage == InfectionStage::Symptomatic {
                sick_by_region
                    .entry(p.region_id)
                    .or_default()
                    .push((idx, p.home_x, p.home_y));
            }
        }

        let mut strain_new_cases: BTreeMap<u16, u32> = BTreeMap::new();
        let mut healer_actions: Vec<(usize, usize)> = Vec::new();
        let mut completed_buildings: Vec<(RegionId, DistrictTileKind, u8, u8, String)> = Vec::new();
        let mut hauled_units: BTreeMap<(SiteId, ResourceKind), i64> = BTreeMap::new();
        let mut social_buckets: BTreeMap<(RegionId, u8, u8), Vec<usize>> = BTreeMap::new();
        let mut deaths_to_settle: Vec<(u32, RegionId, u32, f64, Option<u32>)> = Vec::new();
        let mut migrated_wp_removals: Vec<(u32, u32)> = Vec::new();

        let people_len = world.people.len();
        for i in 0..people_len {
            let p = &mut world.people[i];
            if !p.alive {
                continue;
            }

            // 1. Biological Needs & Immunology
            p.hunger = p.hunger.saturating_add(4);
            p.thirst = p.thirst.saturating_add(5);
            p.energy = p.energy.saturating_sub(3);

            let eq_base = target_mood_by_region
                .get(&p.region_id)
                .copied()
                .unwrap_or(52) as i32;
            let health_adj = if p.health > 200 {
                4
            } else if p.health < 80 {
                -20
            } else if p.health < 140 {
                -12
            } else {
                0
            };
            let stress_adj = -((p.stress as i32) / 5);
            let hunger_adj = if p.hunger >= 180 {
                -18
            } else if p.hunger >= 140 {
                -6
            } else {
                0
            };
            let unemployment_adj = if has_workplaces_by_region
                .get(&p.region_id)
                .copied()
                .unwrap_or(false)
                && p.workplace_id.is_none()
                && matches!(
                    p.role,
                    HumanRole::Farmer
                        | HumanRole::Builder
                        | HumanRole::Stonecutter
                        | HumanRole::Baker
                        | HumanRole::Trader
                ) {
                -8
            } else {
                0
            };
            let trait_spread = ((p.id % 11) as i32) - 5;
            let personal_target = (eq_base
                + health_adj
                + stress_adj
                + hunger_adj
                + unemployment_adj
                + trait_spread)
                .clamp(-45, 78) as i8;

            if p.hunger > 180 || p.thirst > 180 {
                p.mood = p.mood.saturating_sub(3).max(-100);
                p.stress = p.stress.saturating_add(3).min(100);
            } else if p.hunger < 90 && p.thirst < 90 && p.health > 180 {
                if p.mood < personal_target.saturating_add(8).min(85)
                    && (tick + p.id as u64) % 3 == 0
                {
                    p.mood = p.mood.saturating_add(1).min(100);
                }
                p.stress = p.stress.saturating_sub(1);
            }

            // Gentle natural mood regression every 15 ticks toward living equilibrium target (~25..65 base)
            if tick > 0 && tick % 15 == 0 {
                if p.mood > personal_target.saturating_add(15) {
                    p.mood = p.mood.saturating_sub(4).max(personal_target);
                } else if p.mood > personal_target {
                    p.mood = p.mood.saturating_sub(2).max(personal_target);
                } else if p.mood < personal_target.saturating_sub(15) {
                    p.mood = p.mood.saturating_add(3).min(personal_target);
                } else if p.mood < personal_target {
                    p.mood = p.mood.saturating_add(1).min(personal_target);
                }
            }

            match p.infection_stage {
                InfectionStage::Healthy => {}
                InfectionStage::Incubating => {
                    p.infection_timer = p.infection_timer.saturating_sub(1);
                    if p.infection_timer == 0 {
                        p.infection_stage = InfectionStage::Symptomatic;
                        let shed = world
                            .pathogen_strains
                            .get(&p.infection_strain)
                            .map(|s| s.shedding_ticks)
                            .unwrap_or(10);
                        p.infection_timer = shed.max(4);
                        *strain_new_cases.entry(p.infection_strain).or_insert(0) += 1;
                    }
                }
                InfectionStage::Symptomatic => {
                    let (sev, sname) = world
                        .pathogen_strains
                        .get(&p.infection_strain)
                        .map(|s| (s.severity, s.name.as_str()))
                        .unwrap_or((24, "fever"));
                    let drain = (sev / 12).max(1);
                    p.health = p.health.saturating_sub(drain);
                    p.infection_timer = p.infection_timer.saturating_sub(1);
                    if p.infection_timer == 0 {
                        let recovered_strain = p.infection_strain;
                        let recovered_name = sname.to_string();
                        p.infection_stage = InfectionStage::Healthy;
                        p.infection_strain = 0;
                        if recovered_strain != 0 && !p.immune_strains.contains(&recovered_strain) {
                            if p.immune_strains.len() >= 4 {
                                p.immune_strains.remove(0);
                            }
                            p.immune_strains.push(recovered_strain);
                        }
                        p.mood = p.mood.saturating_add(8).min(100);
                        p.log_event(tick, format!("Recovered from {recovered_name}"));
                    }
                }
            }

            if p.health == 0 || p.hunger >= 250 {
                p.alive = false;
                let cause = if p.hunger >= 250 && p.health == 0 {
                    "Succumbed to starvation and illness"
                } else if p.hunger >= 250 {
                    "Succumbed to famine"
                } else {
                    "Succumbed to illness"
                };
                p.log_event(tick, cause);
                let estate_coin = p.coin_savings;
                p.coin_savings = 0.0;
                let old_wp = p.workplace_id.take();
                deaths_to_settle.push((p.id, p.region_id, p.household_id, estate_coin, old_wp));
                continue;
            }

            let rid = p.region_id;
            let in_quarantine = self
                .quarantined_until
                .get(&rid)
                .copied()
                .unwrap_or(0)
                > tick;

            // Desperate Migration (Rare, Organic)
            if p.hunger > 225
                && p.mood < -50
                && tick % 20 == 0
                && !(in_quarantine && p.infection_stage == InfectionStage::Symptomatic)
            {
                let nbs = world.graph.neighbor_regions(rid);
                let cur_price = food_price_by_region.get(&rid).copied().unwrap_or(1.0);
                let best_dest = nbs
                    .into_iter()
                    .filter_map(|nb| {
                        let np = food_price_by_region.get(&nb).copied().unwrap_or(1.0);
                        if np < cur_price {
                            Some((nb, np))
                        } else {
                            None
                        }
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
                    .map(|(nb, _)| nb);

                if let Some(dest_rid) = best_dest {
                    if let Some(old_wp_id) = p.workplace_id.take() {
                        migrated_wp_removals.push((old_wp_id, p.id));
                    }
                    p.fsm_state = HumanFsmState::Migrating;
                    p.region_id = dest_rid;
                    p.x = 14;
                    p.y = 14;
                    p.target_x = p.home_x;
                    p.target_y = p.home_y;
                    if let Some(anc) = world.worldmap.settlement_anchor(dest_rid) {
                        p.home_wx = anc.x;
                        p.home_wy = anc.y;
                        p.world_x = anc.x as f32;
                        p.world_y = anc.y as f32;
                    }
                    p.hunger = p.hunger.saturating_sub(30);
                    let dest_name = world
                        .graph
                        .regions
                        .get(&dest_rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| dest_rid.to_string());
                    p.activity_label = format!("Migrated to {dest_name}");
                    p.log_event(tick, format!("Migrated to {dest_name} seeking bread"));
                    continue;
                }
            }

            // 2 & 3. Classical Human FSM Priority Selection, Movement (up to 2 Manhattan tiles), & Work
            let mut chosen_patient: Option<usize> = None;
            let mut chosen_build_cell: Option<(u8, u8)> = None;

            if p.infection_stage == InfectionStage::Symptomatic && (in_quarantine || p.health < 165) {
                // Priority 1: SickAtHome
                p.fsm_state = HumanFsmState::SickAtHome;
                p.target_x = p.home_x;
                p.target_y = p.home_y;
            } else if p.thirst >= 145 {
                // Priority 2: FetchingWater
                if p.fsm_state != HumanFsmState::FetchingWater || p.target_y != 20 {
                    p.target_x = p.x.clamp(4, 26);
                    p.target_y = 20;
                }
                p.fsm_state = HumanFsmState::FetchingWater;
            } else if p.hunger >= 150 {
                // Priority 3: BuyingFood
                p.fsm_state = HumanFsmState::BuyingFood;
                p.target_x = 16;
                p.target_y = 16;
            } else if p.energy <= 55 {
                // Priority 4: RestingHome
                p.fsm_state = HumanFsmState::RestingHome;
                p.target_x = p.home_x;
                p.target_y = p.home_y;
            } else if p.role == HumanRole::Healer
                && sick_by_region
                    .get(&rid)
                    .map(|list| list.iter().any(|&(sidx, _, _)| sidx != i))
                    .unwrap_or(false)
            {
                // Priority 5: HealingNeighbor
                let list = &sick_by_region[&rid];
                let start = (p.id as usize) % list.len();
                let mut picked = None;
                for offset in 0..list.len() {
                    let cand = list[(start + offset) % list.len()];
                    if cand.0 != i {
                        picked = Some(cand);
                        break;
                    }
                }
                if let Some((pat_idx, px, py)) = picked {
                    p.fsm_state = HumanFsmState::HealingNeighbor;
                    p.target_x = px;
                    p.target_y = py;
                    chosen_patient = Some(pat_idx);
                }
            } else if matches!(p.role, HumanRole::Builder | HumanRole::Stonecutter)
                && under_construction_by_region.contains_key(&rid)
            {
                // Priority 6: BuildingTile
                let (cx, cy) = under_construction_by_region[&rid];
                p.fsm_state = HumanFsmState::BuildingTile;
                p.target_x = cx.saturating_mul(2).min(31);
                p.target_y = cy.saturating_mul(2).min(31);
                chosen_build_cell = Some((cx, cy));
            } else if p.carrying.is_some() {
                // Priority 7: HaulingGoods
                p.fsm_state = HumanFsmState::HaulingGoods;
                p.target_x = 14;
                p.target_y = 13;
            } else {
                // Priority 8: Normal day work (and occasional socializing for town professions)
                let can_socialize = matches!(
                    p.role,
                    HumanRole::Baker
                        | HumanRole::Trader
                        | HumanRole::Scribe
                        | HumanRole::Guard
                        | HumanRole::Elder
                ) && p.energy > 120
                    && p.hunger < 100
                    && ((tick + p.id as u64) % 5 == 0
                        || p.fsm_state == HumanFsmState::Socializing);

                if can_socialize {
                    p.fsm_state = HumanFsmState::Socializing;
                    if p.id % 2 == 0 {
                        p.target_x = 16;
                        p.target_y = 16;
                    } else {
                        p.target_x = 18;
                        p.target_y = 12;
                    }
                } else {
                    p.fsm_state = HumanFsmState::Working;
                    p.target_x = p.work_x;
                    p.target_y = p.work_y;
                }
            }

            // Move up to 2 Manhattan tiles toward target
            step_toward(&mut p.x, &mut p.y, p.target_x, p.target_y, 2);
            let arrived = p.x == p.target_x && p.y == p.target_y;

            // Execute arrival / active state behavior
            match p.fsm_state {
                HumanFsmState::SickAtHome => {
                    if arrived {
                        p.energy = p.energy.saturating_add(12).min(240);
                        p.health = p.health.saturating_add(3);
                    }
                    if in_quarantine {
                        if p.hunger > 90 && has_food_by_region.get(&rid).copied().unwrap_or(false) {
                            p.hunger = 35;
                        }
                        if p.thirst > 90 {
                            p.thirst = 35;
                        }
                    }
                    if p.infection_strain != 0 {
                        if let Some(bio) = world.biospheres.get_mut(&rid) {
                            let bx = p.x.min(bio.width.saturating_sub(1));
                            let by = p.y.min(bio.height.saturating_sub(1));
                            let cell = bio.get_mut(bx, by);
                            if cell.pathogen_id == 0 || cell.pathogen_id == p.infection_strain {
                                cell.pathogen_id = p.infection_strain;
                                cell.pathogen_load = cell.pathogen_load.saturating_add(12).min(95);
                            }
                        }
                    }
                }
                HumanFsmState::FetchingWater => {
                    if arrived {
                        p.thirst = 12;
                        p.health = p.health.saturating_add(2);
                        if p.infection_stage == InfectionStage::Healthy {
                            if let Some(bio) = world.biospheres.get(&rid) {
                                let bx = p.x.min(bio.width.saturating_sub(1));
                                let by = p.y.min(bio.height.saturating_sub(1));
                                let cell = bio.get(bx, by);
                                if cell.pathogen_load > 28
                                    && cell.pathogen_id != 0
                                    && !p.immune_strains.contains(&cell.pathogen_id)
                                {
                                    let inc = world
                                        .pathogen_strains
                                        .get(&cell.pathogen_id)
                                        .map(|s| s.incubation_ticks)
                                        .unwrap_or(4);
                                    p.infection_strain = cell.pathogen_id;
                                    p.infection_stage = InfectionStage::Incubating;
                                    p.infection_timer = inc.max(1);
                                    p.log_event(tick, "Fell ill after drinking at the canal");
                                }
                            }
                        }
                    }
                }
                HumanFsmState::BuyingFood => {
                    if arrived {
                        let has_food = has_food_by_region.get(&rid).copied().unwrap_or(false);
                        let inv_food = inv_food_by_region.get(&rid).copied().unwrap_or(0);
                        if has_food {
                            let food_cost = food_cost_by_region.get(&rid).copied().unwrap_or(4);
                            if p.coin >= food_cost {
                                p.coin -= food_cost;
                            }
                            if has_closed_loop && inv_food < 4 {
                                // Graduated rationing when food stocks are very thin (< 4):
                                // hunger drops partially to 90 instead of binary 12 vs 250 wipeout.
                                p.hunger = p.hunger.min(90);
                                p.mood = p.mood.saturating_sub(1).max(-100);
                            } else {
                                p.hunger = 12;
                                p.mood = p.mood.saturating_add(3).min(95);
                            }
                        } else {
                            // Empty granary & bazaar: no free food out of thin air!
                            p.mood = p.mood.saturating_sub(3).max(-100);
                            p.stress = p.stress.saturating_add(4).min(100);
                        }
                    }
                    social_buckets
                        .entry((rid, p.x / 2, p.y / 2))
                        .or_default()
                        .push(i);
                }
                HumanFsmState::RestingHome => {
                    if arrived {
                        p.energy = p.energy.saturating_add(38).min(240);
                        p.health = p.health.saturating_add(4);
                    }
                }
                HumanFsmState::HealingNeighbor => {
                    if arrived {
                        if let Some(pat_idx) = chosen_patient {
                            healer_actions.push((i, pat_idx));
                        }
                    }
                }
                HumanFsmState::BuildingTile => {
                    if arrived {
                        if let Some((cx, cy)) = chosen_build_cell {
                            if let Some(grid) = world.districts.get_mut(&rid) {
                                let mut finished_kind: Option<DistrictTileKind> = None;
                                if let Some(cell) =
                                    grid.cells.iter_mut().find(|c| c.x == cx && c.y == cy)
                                {
                                    if !cell.is_complete() {
                                        cell.progress =
                                            cell.progress.saturating_add(1).min(cell.total_work);
                                        p.coin += 4;
                                        p.skill = p.skill.saturating_add(1).min(100);
                                        if cell.is_complete() {
                                            finished_kind = Some(cell.kind);
                                        }
                                    }
                                }
                                if let Some(kind) = finished_kind {
                                    p.log_event(
                                        tick,
                                        format!("Built {} at ({},{})", kind.as_str(), cx, cy),
                                    );
                                    completed_buildings.push((rid, kind, cx, cy, p.name.clone()));
                                    if let Some(next_cell) =
                                        grid.cells.iter().find(|c| !c.is_complete())
                                    {
                                        under_construction_by_region
                                            .insert(rid, (next_cell.x, next_cell.y));
                                    } else {
                                        under_construction_by_region.remove(&rid);
                                    }
                                }
                            }
                        }
                    }
                }
                HumanFsmState::HaulingGoods => {
                    if arrived {
                        if let Some((kind, qty)) = p.carrying.take() {
                            let res = match kind {
                                CarryKind::Grain | CarryKind::Bread => ResourceKind::Food,
                                CarryKind::WaterJar => ResourceKind::Water,
                                CarryKind::Stone => ResourceKind::Salvage,
                                CarryKind::Spores | CarryKind::Herbs => ResourceKind::Spores,
                            };
                            if let Some(&sid) = primary_site_by_region.get(&rid) {
                                *hauled_units.entry((sid, res)).or_insert(0) += qty as i64;
                            }
                            p.coin += 5;
                        }
                    }
                }
                HumanFsmState::Socializing => {
                    if arrived {
                        p.mood = p.mood.saturating_add(2).min(95);
                        p.stress = p.stress.saturating_sub(4);
                    }
                    social_buckets
                        .entry((rid, p.x / 2, p.y / 2))
                        .or_default()
                        .push(i);
                }
                HumanFsmState::Working => {
                    if arrived {
                        match p.role {
                            HumanRole::Farmer => {
                                if let Some(bio) = world.biospheres.get_mut(&rid) {
                                    let bx = p.x.min(bio.width.saturating_sub(1));
                                    let by = p.y.min(bio.height.saturating_sub(1));
                                    let cell = bio.get_mut(bx, by);
                                    if cell.organism == OrganismKind::GrainCrop
                                        && cell.biomass >= 140
                                    {
                                        cell.biomass = 45;
                                        p.carrying = Some((CarryKind::Grain, 6));
                                    } else {
                                        if cell.organism == OrganismKind::None && cell.salt < 120 {
                                            cell.organism = OrganismKind::GrainCrop;
                                            cell.biomass = 45;
                                        } else if cell.organism == OrganismKind::GrainCrop {
                                            cell.biomass = cell.biomass.saturating_add(18);
                                        }
                                        cell.water = cell.water.saturating_add(6).min(240);
                                    }
                                }
                            }
                            HumanRole::WaterBearer => {
                                p.carrying = Some((CarryKind::WaterJar, 6));
                            }
                            HumanRole::Stonecutter => {
                                p.carrying = Some((CarryKind::Stone, 3));
                            }
                            HumanRole::Builder => {
                                p.coin += 3;
                            }
                            HumanRole::SporeForager => {
                                if let Some(bio) = world.biospheres.get_mut(&rid) {
                                    let bx = p.x.min(bio.width.saturating_sub(1));
                                    let by = p.y.min(bio.height.saturating_sub(1));
                                    let cell = bio.get_mut(bx, by);
                                    if matches!(
                                        cell.organism,
                                        OrganismKind::SporeCap | OrganismKind::AmberMycelia
                                    ) && cell.biomass >= 80
                                    {
                                        cell.biomass = cell.biomass.saturating_sub(60);
                                        p.carrying = Some((CarryKind::Spores, 3));
                                    } else {
                                        cell.organic = cell.organic.saturating_add(3);
                                        if (tick + p.id as u64) % 2 == 0 {
                                            p.carrying = Some((CarryKind::Spores, 3));
                                        }
                                    }
                                }
                            }
                            HumanRole::Baker
                            | HumanRole::Trader
                            | HumanRole::Scribe
                            | HumanRole::Guard
                            | HumanRole::Elder => {
                                p.coin += 4;
                                if p.mood < personal_target.saturating_add(12).min(90) {
                                    p.mood = p.mood.saturating_add(1).min(95);
                                }
                                if p.role == HumanRole::Scribe && tick % 20 == 0 {
                                    let lit = world.region_literacy.entry(rid).or_insert(0.30);
                                    *lit = (*lit + 0.0005).min(0.95);
                                }
                            }
                            HumanRole::Healer => {
                                p.coin += 3;
                                if p.mood < personal_target.saturating_add(12).min(90) {
                                    p.mood = p.mood.saturating_add(1).min(95);
                                }
                            }
                        }
                    }
                }
                HumanFsmState::Migrating => {}
            }
        }

        // Remove migrated citizens from their former workplaces and settle deceased estates
        for (old_wp_id, pid) in migrated_wp_removals {
            if let Some(wp) = world.workplaces.iter_mut().find(|w| w.id == old_wp_id) {
                wp.worker_ids.retain(|&id| id != pid);
            }
        }
        if !deaths_to_settle.is_empty() {
            settle_deceased_estates(world, deaths_to_settle);
        }

        // Apply strain total case counts
        for (strain_id, delta) in strain_new_cases {
            if let Some(strain) = world.pathogen_strains.get_mut(&strain_id) {
                strain.total_cases = strain.total_cases.saturating_add(delta);
            }
        }

        // Apply Healer treatments & HealerSaved social bonds
        for (healer_idx, patient_idx) in healer_actions {
            if healer_idx == patient_idx
                || healer_idx >= world.people.len()
                || patient_idx >= world.people.len()
            {
                continue;
            }
            if !world.people[healer_idx].alive || !world.people[patient_idx].alive {
                continue;
            }
            let healer_id = world.people[healer_idx].id;
            let healer_name = world.people[healer_idx].name.clone();
            let patient_id = world.people[patient_idx].id;
            let patient_name = world.people[patient_idx].name.clone();

            {
                let patient = &mut world.people[patient_idx];
                patient.health = patient.health.saturating_add(32);
                patient.infection_timer = patient.infection_timer.saturating_sub(3);
                patient.mood = patient.mood.saturating_add(6).min(100);
                patient.add_or_strengthen_tie(healer_id, TieKind::HealerSaved, 45);
                patient.log_event(tick, format!("Treated by Healer {healer_name}"));
            }
            {
                let healer = &mut world.people[healer_idx];
                healer.coin += 5;
                healer.skill = healer.skill.saturating_add(1).min(100);
                healer.add_or_strengthen_tie(patient_id, TieKind::HealerSaved, 35);
                healer.log_event(tick, format!("Treated {patient_name}"));
            }
        }

        // Emit BuildingCompleted for any tile finished directly by human builders
        for (rid, kind, x, y, builder_name) in completed_buildings {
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
                tick,
                "people.v1",
                EventKind::BuildingCompleted,
                rid,
                vec![],
                serde_json::json!({
                    "kind": kind.as_str(),
                    "x": x,
                    "y": y,
                    "builder": builder_name,
                }),
                tier,
            );
            if kind == DistrictTileKind::Archive {
                if let Some(arc) = world
                    .graph
                    .archives
                    .values_mut()
                    .find(|a| a.region_id == rid)
                {
                    arc.capacity_slots = arc.capacity_slots.saturating_add(4);
                }
            }
        }

        // Push aggregated physical stock deltas from individual citizen hauling
        for ((sid, res), units) in hauled_units {
            if units <= 0 {
                continue;
            }
            let scaled = match res {
                ResourceKind::Food | ResourceKind::Water => (units / 12).clamp(1, 3),
                ResourceKind::Salvage | ResourceKind::Spores => (units / 6).clamp(1, 2),
            };
            world.pending_stock_deltas.push((sid, res, scaled));
        }

        // Socializing friend ties & bounded airborne pathogen spread
        for ((bucket_rid, _, _), indices) in social_buckets {
            if indices.len() < 2 {
                continue;
            }
            let bucket_quarantined = self
                .quarantined_until
                .get(&bucket_rid)
                .copied()
                .unwrap_or(0)
                > tick;
            let limit = indices.len().min(6);
            for k in 0..(limit - 1) {
                let a = indices[k];
                let b = indices[k + 1];
                let (id_a, stage_a, strain_a) = (
                    world.people[a].id,
                    world.people[a].infection_stage,
                    world.people[a].infection_strain,
                );
                let (id_b, stage_b, strain_b) = (
                    world.people[b].id,
                    world.people[b].infection_stage,
                    world.people[b].infection_strain,
                );

                world.people[a].add_or_strengthen_tie(id_b, TieKind::Friend, 8);
                world.people[a].mood = world.people[a].mood.saturating_add(2).min(95);
                world.people[b].add_or_strengthen_tie(id_a, TieKind::Friend, 8);
                world.people[b].mood = world.people[b].mood.saturating_add(2).min(95);

                // Airborne spread a -> b or b -> a
                let pairs = [(stage_a, strain_a, b), (stage_b, strain_b, a)];
                for (src_stage, src_strain, dst_idx) in pairs {
                    if src_stage == InfectionStage::Symptomatic
                        && src_strain != 0
                        && world.people[dst_idx].infection_stage == InfectionStage::Healthy
                        && !world.people[dst_idx].immune_strains.contains(&src_strain)
                    {
                        let strain_info = world
                            .pathogen_strains
                            .get(&src_strain)
                            .map(|s| (s.airborne, s.incubation_ticks, s.name.clone()));
                        if let Some((airborne, inc, sname)) = strain_info {
                            if airborne >= 20 {
                                let mut prob = (airborne as f64 / 360.0).clamp(0.04, 0.22);
                                if bucket_quarantined {
                                    prob *= 0.15;
                                }
                                if ctx.rng.gen_bool(prob) {
                                    let dst = &mut world.people[dst_idx];
                                    dst.infection_strain = src_strain;
                                    dst.infection_stage = InfectionStage::Incubating;
                                    dst.infection_timer = inc.max(1);
                                    dst.log_event(tick, format!("Caught {sname} in the crowd"));
                                }
                            }
                        }
                    }
                }
            }
        }

        // 4. Grounded Community Events & Macro Cohort Alignment (every 20 ticks)
        if tick > 0 && tick % 20 == 0 {
            let mut active_by_strain: BTreeMap<u16, u32> = BTreeMap::new();
            let mut reg_stats: BTreeMap<RegionId, (usize, usize, i64, u64)> = BTreeMap::new();

            for p in &world.people {
                if !p.alive {
                    continue;
                }
                if p.infection_strain != 0
                    && matches!(
                        p.infection_stage,
                        InfectionStage::Incubating | InfectionStage::Symptomatic
                    )
                {
                    *active_by_strain.entry(p.infection_strain).or_insert(0) += 1;
                }
                let entry = reg_stats.entry(p.region_id).or_insert((0, 0, 0, 0));
                entry.0 += 1;
                if p.infection_stage == InfectionStage::Symptomatic {
                    entry.1 += 1;
                }
                entry.2 += p.mood as i64;
                entry.3 += p.health as u64;
            }

            for (sid, strain) in world.pathogen_strains.iter_mut() {
                strain.active_cases = active_by_strain.get(sid).copied().unwrap_or(0);
            }

            let mut festival_regions: Vec<RegionId> = Vec::new();
            for &rid in &rids {
                let Some(&(alive_cnt, sick_cnt, mood_sum, health_sum)) = reg_stats.get(&rid) else {
                    continue;
                };
                if alive_cnt == 0 {
                    continue;
                }
                let sick_pct = (sick_cnt * 100) / alive_cnt;
                let avg_mood = mood_sum / (alive_cnt as i64);
                let avg_health = (health_sum as f64) / ((alive_cnt as f64) * 255.0);

                // Outbreak declaration / recovery
                let ob_ready = self
                    .last_outbreak_tick
                    .get(&rid)
                    .map(|&last| tick.saturating_sub(last) >= 50)
                    .unwrap_or(true);
                if sick_pct >= 12 && ob_ready {
                    self.last_outbreak_tick.insert(rid, tick);
                    self.active_outbreak.insert(rid, true);
                    ctx.bus.emit(
                        tick,
                        "people.v1",
                        EventKind::OutbreakDeclared,
                        rid,
                        vec![],
                        serde_json::json!({
                            "sick": sick_cnt,
                            "alive": alive_cnt,
                            "sick_pct": sick_pct,
                        }),
                        ChronicleTier::Notable,
                    );
                } else if self.active_outbreak.get(&rid).copied().unwrap_or(false) && sick_pct <= 4
                {
                    self.active_outbreak.insert(rid, false);
                    ctx.bus.emit(
                        tick,
                        "people.v1",
                        EventKind::HealerTreatedOutbreak,
                        rid,
                        vec![],
                        serde_json::json!({
                            "sick": sick_cnt,
                            "alive": alive_cnt,
                        }),
                        ChronicleTier::Notable,
                    );
                }

                // Town Festival Held (grounded post-harvest celebration with >= 120-tick cooldown & mood < 80 cap)
                let fest_ready = self
                    .last_festival_tick
                    .get(&rid)
                    .map(|&last| tick.saturating_sub(last) >= 120)
                    .unwrap_or(true);
                let post_harvest_window =
                    matches!(world.season(), Season::SporeRains | Season::StaticCold)
                        || food_price_by_region.get(&rid).copied().unwrap_or(1.5) <= 1.25;
                if avg_mood >= 25
                    && avg_mood < 80
                    && sick_pct < 8
                    && tick >= 60
                    && fest_ready
                    && post_harvest_window
                    && ((tick / 20) + rid.0) % 3 == 0
                {
                    self.last_festival_tick.insert(rid, tick);
                    festival_regions.push(rid);
                    for est in world.graph.estates.values_mut() {
                        if est.region_id == rid {
                            est.unrest = (est.unrest - 0.10).max(0.02);
                        }
                    }
                    ctx.bus.emit(
                        tick,
                        "people.v1",
                        EventKind::TownFestivalHeld,
                        rid,
                        vec![],
                        serde_json::json!({
                            "avg_mood": avg_mood,
                            "alive": alive_cnt,
                        }),
                        ChronicleTier::Notable,
                    );
                }

                // Gently blend PopCohort health/militancy toward living citizens
                let target_militancy = ((40.0 - avg_mood as f64) / 140.0).clamp(0.04, 0.75);
                if let Some(&sid) = primary_site_by_region.get(&rid) {
                    if let Some(cohorts) = world.pops.get_mut(&sid) {
                        for c in cohorts.iter_mut() {
                            c.health = (c.health * 0.90 + avg_health * 0.10).clamp(0.15, 0.98);
                            c.militancy =
                                (c.militancy * 0.94 + target_militancy * 0.06).clamp(0.02, 0.95);
                        }
                    }
                }
            }

            if !festival_regions.is_empty() {
                for p in &mut world.people {
                    if p.alive && festival_regions.contains(&p.region_id) {
                        p.mood = p.mood.saturating_add(10).min(100);
                    }
                }
            }
        }

        // 5. Real Generational Lifecycle (every 45 ticks)
        if tick > 0 && tick % 45 == 0 {
            let mut id_to_idx: BTreeMap<u32, usize> = BTreeMap::new();
            let mut deceased_kin: Vec<(String, Vec<u32>)> = Vec::new();
            let mut old_age_deaths: Vec<(u32, RegionId, u32, f64, Option<u32>)> = Vec::new();

            for (idx, p) in world.people.iter_mut().enumerate() {
                if !p.alive {
                    continue;
                }
                id_to_idx.insert(p.id, idx);
                p.age_seasons = p.age_seasons.saturating_add(1);
                if p.age_seasons >= 260 {
                    let wear: u8 = if p.age_seasons >= 320 { 10 } else { 4 };
                    p.health = p.health.saturating_sub(wear);
                }
                let pass_prob: f64 = if p.age_seasons >= 400 {
                    1.0
                } else if p.age_seasons >= 360 {
                    0.45
                } else if p.age_seasons >= 320 {
                    if p.health < 120 { 0.24 } else { 0.14 }
                } else if p.age_seasons >= 260 {
                    if p.health < 100 { 0.09 } else { 0.035 }
                } else {
                    0.0
                };
                if pass_prob > 0.0 && (pass_prob >= 1.0 || ctx.rng.gen_bool(pass_prob)) {
                    p.alive = false;
                    p.log_event(tick, "Passed away peacefully surrounded by kin");
                    let estate_coin = p.coin_savings;
                    p.coin_savings = 0.0;
                    let old_wp = p.workplace_id.take();
                    old_age_deaths.push((p.id, p.region_id, p.household_id, estate_coin, old_wp));
                    let family_ids: Vec<u32> = p
                        .ties
                        .iter()
                        .filter(|t| t.kind == TieKind::Family)
                        .map(|t| t.other_id)
                        .collect();
                    if !family_ids.is_empty() {
                        deceased_kin.push((p.name.clone(), family_ids));
                    }
                }
            }

            if !old_age_deaths.is_empty() {
                settle_deceased_estates(world, old_age_deaths);
            }

            for (deceased_name, family_ids) in deceased_kin {
                for fid in family_ids {
                    if let Some(&fidx) = id_to_idx.get(&fid) {
                        let kin = &mut world.people[fidx];
                        if kin.alive {
                            kin.log_event(tick, format!("Remembered {deceased_name} fondly"));
                        }
                    }
                }
            }

            let mut alive_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            let mut households_by_region: BTreeMap<RegionId, BTreeMap<u32, Vec<usize>>> =
                BTreeMap::new();
            for (idx, p) in world.people.iter().enumerate() {
                if !p.alive {
                    continue;
                }
                *alive_by_region.entry(p.region_id).or_insert(0) += 1;
                households_by_region
                    .entry(p.region_id)
                    .or_default()
                    .entry(p.household_id)
                    .or_default()
                    .push(idx);
            }

            for &rid in &rids {
                let mut alive_cnt = alive_by_region.get(&rid).copied().unwrap_or(0);
                if alive_cnt >= 320 {
                    continue;
                }
                let Some(hh_map) = households_by_region.get(&rid) else {
                    continue;
                };
                let rname = world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());

                let mut happy_hhs: Vec<(usize, u32, Vec<usize>)> = Vec::new();
                for (&hh_id, members) in hh_map {
                    if members.is_empty() {
                        continue;
                    }
                    let count = members.len() as i32;
                    let avg_mood = members
                        .iter()
                        .map(|&idx| world.people[idx].mood as i32)
                        .sum::<i32>()
                        / count;
                    let avg_hunger = members
                        .iter()
                        .map(|&idx| world.people[idx].hunger as i32)
                        .sum::<i32>()
                        / count;
                    if avg_mood >= 10 && avg_hunger < 130 {
                        happy_hhs.push((members.len(), hh_id, members.clone()));
                    }
                }
                happy_hhs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

                for (_, hh_id, members) in happy_hhs.into_iter().take(4) {
                    if alive_cnt >= 320 {
                        break;
                    }
                    let parent = &world.people[members[0]];
                    let surname = parent
                        .name
                        .split_whitespace()
                        .last()
                        .unwrap_or("Siltborn")
                        .to_string();
                    let home_x = parent.home_x;
                    let home_y = parent.home_y;
                    let (home_wx, home_wy, world_x, world_y) =
                        if parent.home_wx != 0 || parent.home_wy != 0 {
                            (parent.home_wx, parent.home_wy, parent.world_x, parent.world_y)
                        } else if let Some(anc) = world.worldmap.settlement_anchor(rid) {
                            (anc.x, anc.y, anc.x as f32, anc.y as f32)
                        } else {
                            (0, 0, 0.0, 0.0)
                        };
                    let creed = parent.creed.clone();
                    let member_ids: Vec<u32> = members.iter().map(|&idx| world.people[idx].id).collect();
                    let existing_firsts: Vec<String> = members
                        .iter()
                        .filter_map(|&idx| world.people[idx].name.split_whitespace().next())
                        .map(|s| s.to_string())
                        .collect();

                    // Strictly conserve coin_savings on birth by splitting up to 12.0 from parents' household
                    let mut endowed = 0.0f64;
                    let target_endowment = 12.0f64;
                    for &m_idx in &members {
                        if endowed >= target_endowment {
                            break;
                        }
                        let avail = (world.people[m_idx].coin_savings * 0.5).max(0.0);
                        let take = round2((target_endowment - endowed).min(avail));
                        if take > 0.0 {
                            world.people[m_idx].coin_savings =
                                round2((world.people[m_idx].coin_savings - take).max(0.0));
                            endowed = round2(endowed + take);
                        }
                    }

                    if world.next_person_id == 0 {
                        world.next_person_id = (world.people.len() as u32) + 1;
                    }
                    let new_id = world.next_person_id;
                    world.next_person_id = world.next_person_id.saturating_add(1);

                    let mut fidx = (new_id as usize + ctx.rng.gen_range(0..YOUNG_FIRST_NAMES.len()))
                        % YOUNG_FIRST_NAMES.len();
                    for _ in 0..YOUNG_FIRST_NAMES.len() {
                        if !existing_firsts.iter().any(|s| s == YOUNG_FIRST_NAMES[fidx]) {
                            break;
                        }
                        fidx = (fidx + 1) % YOUNG_FIRST_NAMES.len();
                    }
                    let fname = YOUNG_FIRST_NAMES[fidx];

                    let role = APPRENTICE_ROLES[ctx.rng.gen_range(0..APPRENTICE_ROLES.len())];
                    let (work_x, work_y) = match role {
                        HumanRole::Farmer => (
                            ctx.rng.gen_range(8u8..=21u8),
                            if ctx.rng.gen_bool(0.5) { 18 } else { 22 },
                        ),
                        HumanRole::WaterBearer => (ctx.rng.gen_range(6u8..=24u8), 20),
                        HumanRole::Stonecutter => (22, 10),
                        HumanRole::Builder => (ctx.rng.gen_range(10u8..=22u8), 14),
                        HumanRole::Baker | HumanRole::Trader => (16, 16),
                        HumanRole::SporeForager => (
                            ctx.rng.gen_range(4u8..=26u8),
                            ctx.rng.gen_range(24u8..=28u8),
                        ),
                        HumanRole::Scribe => (12, 10),
                        HumanRole::Healer | HumanRole::Elder => (18, 12),
                        HumanRole::Guard => (14, 14),
                    };

                    let aptitudes = seed_newborn_aptitudes(world.seed, new_id, &world.people, &members);

                    let mut apprentice = Person {
                        id: new_id,
                        name: format!("{fname} {surname}"),
                        age_seasons: ctx.rng.gen_range(56u16..=72u16),
                        household_id: hh_id,
                        region_id: rid,
                        x: home_x,
                        y: home_y,
                        home_x,
                        home_y,
                        work_x,
                        work_y,
                        target_x: work_x,
                        target_y: work_y,
                        role,
                        creed,
                        fsm_state: HumanFsmState::RestingHome,
                        hunger: 25,
                        thirst: 25,
                        energy: 210,
                        health: 235,
                        mood: 30,
                        stress: 10,
                        honesty: ctx.rng.gen_range(60..=95),
                        diligence: ctx.rng.gen_range(50..=92),
                        sociability: ctx.rng.gen_range(40..=90),
                        skill: ctx.rng.gen_range(15..=40),
                        coin: 18,
                        coin_savings: endowed,
                        carrying: None,
                        infection_strain: 0,
                        infection_stage: InfectionStage::Healthy,
                        infection_timer: 0,
                        immune_strains: Vec::new(),
                        ties: Vec::new(),
                        journal: Vec::new(),
                        alive: true,
                        aptitudes,
                        skills: Vec::new(),
                        workplace_id: None,
                        world_x,
                        world_y,
                        home_wx,
                        home_wy,
                        emergent_title: String::new(),
                        activity_label: String::new(),
                    };
                    apprentice.log_event(tick, format!("Came of age in {rname}"));
                    for &mid in &member_ids {
                        apprentice.add_or_strengthen_tie(mid, TieKind::Family, 85);
                    }
                    for &m_idx in &members {
                        world.people[m_idx].add_or_strengthen_tie(new_id, TieKind::Family, 85);
                    }
                    world.people.push(apprentice);
                    alive_cnt += 1;
                }
            }
        }

        // 6. Waning Immunity across Decades (every 450 ticks)
        if tick > 0 && tick % 450 == 0 {
            for p in &mut world.people {
                if p.alive && !p.immune_strains.is_empty() && ctx.rng.gen_bool(0.35) {
                    p.immune_strains.remove(0);
                }
            }
        }

        // 7. Periodic Corpse Pruning (every 180 ticks after tick 300): prune long-dead non-notable
        // citizens (>300 ticks dead) while preserving living citizens, governors, and tech inventors.
        if tick > 300 && tick % 180 == 0 {
            let mut protected_ids: BTreeSet<u32> = BTreeSet::new();
            for ch in world.graph.characters.values() {
                if let Some(pid) = ch.person_id {
                    protected_ids.insert(pid);
                }
            }
            for bp in &world.tech_blueprints {
                if let Some(pid) = bp.inventor_person_id {
                    protected_ids.insert(pid);
                }
            }
            for lv in &world.levies {
                if lv.status != LevyStatus::Demobilized {
                    for &pid in &lv.member_person_ids {
                        protected_ids.insert(pid);
                    }
                }
            }
            for cv in &world.pioneer_convoys {
                if !cv.intercepted {
                    for &pid in &cv.settler_person_ids {
                        protected_ids.insert(pid);
                    }
                }
            }
            world.people.retain(|p| {
                p.alive
                    || protected_ids.contains(&p.id)
                    || tick.saturating_sub(last_journal_tick(p)) < 300
            });
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let mut stats: BTreeMap<RegionId, (i64, i64, i64, i64)> = BTreeMap::new();
        for p in &world.people {
            if !p.alive {
                continue;
            }
            let e = stats.entry(p.region_id).or_insert((0, 0, 0, 0));
            e.0 += 1;
            if p.infection_stage == InfectionStage::Symptomatic {
                e.1 += 1;
            }
            e.2 += p.mood as i64;
            if p.fsm_state == HumanFsmState::BuildingTile {
                e.3 += 1;
            }
        }

        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            let (count, sick, mood_sum, building) = stats.get(&rid).copied().unwrap_or((0, 0, 0, 0));
            let avg_mood = if count > 0 { mood_sum / count } else { 0 };
            world
                .truth
                .set_measured(rid, "people.count", FieldValue::Int(count));
            world
                .truth
                .set_measured(rid, "people.sick", FieldValue::Int(sick));
            world
                .truth
                .set_measured(rid, "people.avg_mood", FieldValue::Int(avg_mood));
            world
                .truth
                .set_measured(rid, "people.building", FieldValue::Int(building));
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

#[cfg(test)]
mod pass3a_tests {
    use super::*;
    use crate::default_v1_modules;

    #[test]
    fn citizen_death_conserves_and_inherits_coin_savings() {
        let cfg = LegendsConfig {
            region_count: 4,
            actor_count: 2,
            prehistory_years: 100,
        };
        let (w, b) = LegendsGenerator::generate("pass3a_coin_inherit", 30304, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        // Find a household with at least 2 living members in the same region
        let mut hh_members: BTreeMap<(RegionId, u32), Vec<usize>> = BTreeMap::new();
        for (idx, p) in engine.world.people.iter().enumerate() {
            if p.alive {
                hh_members
                    .entry((p.region_id, p.household_id))
                    .or_default()
                    .push(idx);
            }
        }
        let ((rid, _hh_id), members) = hh_members
            .into_iter()
            .find(|(_, v)| v.len() >= 2)
            .expect("expected a multi-member household");

        let dying_idx = members[0];
        let heir_idx = members[1];
        let dying_id = engine.world.people[dying_idx].id;
        let heir_id = engine.world.people[heir_idx].id;

        engine.world.people[dying_idx].coin_savings = 42.50;
        engine.world.people[dying_idx].health = 0; // triggers immediate non-age death (p.health == 0 || p.hunger >= 250)
        let heir_before = engine.world.people[heir_idx].coin_savings;

        engine.step_n(1);

        let deceased = engine
            .world
            .people
            .iter()
            .find(|p| p.id == dying_id)
            .unwrap();
        let heir = engine
            .world
            .people
            .iter()
            .find(|p| p.id == heir_id)
            .unwrap();
        assert!(!deceased.alive, "expected health == 0 citizen to die");
        assert_eq!(
            deceased.coin_savings, 0.0,
            "expected deceased citizen coin_savings zeroed after inheritance"
        );
        assert!(
            (heir.coin_savings - (heir_before + 42.50)).abs() < 0.01,
            "expected living household member to inherit 42.50 coin_savings (before={heir_before:.2}, after={:.2})",
            heir.coin_savings
        );

        // Now test treasury escheat when the LAST living member of a household dies
        let sole_hh_id = 999_999u32;
        let sole_pid = engine.world.next_person_id;
        engine.world.next_person_id += 1;
        let owner_aid = engine
            .world
            .graph
            .region_controller
            .get(&rid)
            .copied()
            .flatten()
            .expect("expected controlled region");
        let treasury_before = engine
            .world
            .currencies
            .get(&owner_aid)
            .map(|c| c.treasury_coin)
            .unwrap_or(0.0);
        let mut lone = engine.world.people[heir_idx].clone();
        lone.id = sole_pid;
        lone.household_id = sole_hh_id;
        lone.alive = true;
        lone.health = 200;
        lone.hunger = 250; // triggers starvation death
        lone.coin_savings = 30.0;
        lone.workplace_id = None;
        engine.world.people.push(lone);

        engine.step_n(1);

        let lone_after = engine
            .world
            .people
            .iter()
            .find(|p| p.id == sole_pid)
            .unwrap();
        let treasury_after = engine
            .world
            .currencies
            .get(&owner_aid)
            .map(|c| c.treasury_coin)
            .unwrap_or(0.0);
        assert!(!lone_after.alive, "expected hunger >= 250 citizen to die");
        assert_eq!(lone_after.coin_savings, 0.0);
        assert!(
            treasury_after >= treasury_before + 29.99,
            "expected lone deceased coin_savings to escheat to region owner treasury (before={treasury_before:.2}, after={treasury_after:.2})"
        );
    }

    #[test]
    fn empty_food_stock_prevents_free_buying_food_and_migration_clears_workplace() {
        let cfg = LegendsConfig {
            region_count: 4,
            actor_count: 2,
            prehistory_years: 100,
        };
        let (w, b) = LegendsGenerator::generate("pass3a_famine_mig", 30305, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let rid = engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&r| !engine.world.graph.neighbor_regions(r).is_empty())
            .expect("expected region with neighbor");
        let sid = engine.world.graph.region_primary_site(rid).unwrap();

        // Drain all Bread/Grain/Livestock & legacy food in rid (and again right before Tick 2 in case
        // any Farmer hauled grain during Tick 1).
        if let Some(inv) = engine.world.region_inventories.get_mut(&rid) {
            inv.stocks.insert(CommodityKind::Bread, 0);
            inv.stocks.insert(CommodityKind::Grain, 0);
            inv.stocks.insert(CommodityKind::Livestock, 0);
        }
        engine
            .world
            .pending_stock_deltas
            .push((sid, ResourceKind::Food, -100_000));
        engine.step_n(1);
        engine.world.pending_stock_deltas.retain(|&(s, r, _)| !(s == sid && r == ResourceKind::Food));
        engine
            .world
            .pending_stock_deltas
            .push((sid, ResourceKind::Food, -100_000));
        if let Some(inv) = engine.world.region_inventories.get_mut(&rid) {
            inv.stocks.insert(CommodityKind::Bread, 0);
            inv.stocks.insert(CommodityKind::Grain, 0);
            inv.stocks.insert(CommodityKind::Livestock, 0);
        }

        // Put one citizen right at the bazaar (16, 16) with hunger = 170 and healthy thirst
        let test_pid = engine
            .world
            .people
            .iter()
            .find(|p| p.alive && p.region_id == rid)
            .map(|p| p.id)
            .unwrap();
        if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == test_pid) {
            p.x = 16;
            p.y = 16;
            p.hunger = 170;
            p.thirst = 20;
            p.energy = 200;
            p.health = 220;
        }
        engine.step_n(1);

        let after = engine
            .world
            .people
            .iter()
            .find(|p| p.id == test_pid)
            .unwrap();
        assert!(
            after.hunger >= 170,
            "expected BuyingFood with 0 town food stock NOT to reset hunger to 12 (got hunger={})",
            after.hunger
        );

        // Now verify desperate migration removes citizen from old Workplace.worker_ids and updates home_wx/wy
        let dest_nb = engine.world.graph.neighbor_regions(rid)[0];
        let dest_sid = engine.world.graph.region_primary_site(dest_nb).unwrap();
        // Advance to tick 19 so next step is tick 20 (migration check)
        let rem = 19u64.saturating_sub(engine.world.tick);
        if rem > 0 {
            engine.step_n(rem);
        }
        if let Some(mkt) = engine.world.markets.get_mut(&sid) {
            mkt.prices.insert(ResourceKind::Food, 3.5);
        }
        if let Some(mkt) = engine.world.markets.get_mut(&dest_sid) {
            mkt.prices.insert(ResourceKind::Food, 0.75);
        }
        let mig_wp_id = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.region_id == rid && !w.worker_ids.is_empty())
            .map(|w| w.id);
        if let Some(wp_id) = mig_wp_id {
            let mig_pid = engine
                .world
                .workplaces
                .iter()
                .find(|w| w.id == wp_id)
                .unwrap()
                .worker_ids[0];
            if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == mig_pid) {
                p.alive = true;
                p.region_id = rid;
                p.workplace_id = Some(wp_id);
                p.hunger = 232;
                p.health = 200;
                p.mood = -80;
            }
            engine.step_n(1);
            let migrated = engine
                .world
                .people
                .iter()
                .find(|p| p.id == mig_pid)
                .unwrap();
            assert_ne!(migrated.region_id, rid, "expected starving desperate citizen to migrate");
            assert!(migrated.workplace_id.is_none(), "expected migrated citizen workplace_id cleared");
            let old_wp = engine
                .world
                .workplaces
                .iter()
                .find(|w| w.id == wp_id)
                .unwrap();
            assert!(
                !old_wp.worker_ids.contains(&mig_pid),
                "expected migrated citizen removed from old Workplace.worker_ids"
            );
            if let Some(dest_anc) = engine.world.worldmap.settlement_anchor(migrated.region_id) {
                assert_eq!(migrated.home_wx, dest_anc.x);
                assert_eq!(migrated.home_wy, dest_anc.y);
            }
        }
    }

    #[test]
    fn newborn_apprentices_receive_nonzero_deterministic_aptitudes() {
        let cfg = LegendsConfig {
            region_count: 4,
            actor_count: 2,
            prehistory_years: 100,
        };
        let (mut w, b) = LegendsGenerator::generate("v271_newborn_aptitudes", 30306, &cfg);
        let max_initial_id = w.people.iter().map(|p| p.id).max().unwrap_or(0);
        // Ensure living parents have happy mood, low hunger, non-zero home coords, and real aptitudes
        for p in &mut w.people {
            if p.alive {
                p.mood = 45;
                p.hunger = 20;
                p.thirst = 20;
                p.health = 230;
                if p.home_wx == 0 && p.home_wy == 0 {
                    p.home_wx = 64;
                    p.home_wy = 64;
                }
                if p.aptitudes.strength == 0 {
                    p.aptitudes = Aptitudes {
                        strength: 55,
                        dexterity: 60,
                        wit: 65,
                        attunement: 50,
                        presence: 58,
                    };
                }
            }
        }
        // Trigger generational birth cycle at tick 45 with PeopleV1 alone
        w.tick = 44;
        let mut engine = SimEngine::new(w, b, vec![Box::new(PeopleV1::default())]);
        engine.step_n(1);

        let newborns: Vec<&Person> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.id > max_initial_id)
            .collect();
        assert!(
            !newborns.is_empty(),
            "expected at least one newborn apprentice spawned at tick 45"
        );
        for nb in newborns {
            assert!(
                (30..=85).contains(&nb.aptitudes.strength)
                    && (30..=85).contains(&nb.aptitudes.dexterity)
                    && (30..=85).contains(&nb.aptitudes.wit)
                    && (30..=85).contains(&nb.aptitudes.attunement)
                    && (30..=85).contains(&nb.aptitudes.presence),
                "expected newborn {} to have non-zero aptitudes in 30..=85, got {:?}",
                nb.id,
                nb.aptitudes
            );
        }
    }
}
