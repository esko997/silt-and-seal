use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PopsV1 {
    pub last_schism_tick: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub last_refugee_departure_tick: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub contagion_immune_until: BTreeMap<RegionId, u64>,
}

const SECT_PREFIXES: &[&str] = &[
    "Brine-Fasters",
    "Glass-Veiled",
    "Silt-Tithers",
    "Ash-Scribes",
    "Cistern-Breakers",
    "Amber-Cantors",
    "Hollow-Watchers",
    "Salt-Sworn",
];

const SECT_COLORS: &[&str] = &[
    "#d96be8", "#e89f43", "#57d6c8", "#e86868", "#9ce062", "#c49cff",
];

const ALL_TENETS: [SectTenet; 6] = [
    SectTenet::RefusesCanalTax,
    SectTenet::HoardsSpores,
    SectTenet::ProtectsArchives,
    SectTenet::PacifistLevy,
    SectTenet::ZealousMilitia,
    SectTenet::BlackMarketGuild,
];

fn build_procedural_sect(
    rid: RegionId,
    region_name: &str,
    tick: u64,
    existing_count: usize,
) -> SectDefinition {
    let h = rid.0.wrapping_mul(2_654_435_761) ^ tick.wrapping_mul(40_503);
    let prefix = SECT_PREFIXES[(h as usize) % SECT_PREFIXES.len()];
    let color_hex = SECT_COLORS[existing_count % SECT_COLORS.len()].to_string();
    let t1 = ALL_TENETS[(h as usize) % ALL_TENETS.len()];
    let mut tenets = vec![t1];
    if (h >> 4) % 3 != 0 {
        let mut idx2 = ((h >> 8) as usize + 1) % ALL_TENETS.len();
        if ALL_TENETS[idx2] == t1 {
            idx2 = (idx2 + 1) % ALL_TENETS.len();
        }
        let mut t2 = ALL_TENETS[idx2];
        if (t1 == SectTenet::PacifistLevy && t2 == SectTenet::ZealousMilitia)
            || (t1 == SectTenet::ZealousMilitia && t2 == SectTenet::PacifistLevy)
        {
            t2 = ALL_TENETS[(idx2 + 1) % ALL_TENETS.len()];
            if t2 == t1 {
                t2 = ALL_TENETS[(idx2 + 2) % ALL_TENETS.len()];
            }
        }
        tenets.push(t2);
    }
    SectDefinition {
        id: format!("sect_{}_{}", rid.0, tick),
        name: format!("{prefix} of {region_name}"),
        origin_region: rid,
        formed_tick: tick,
        tenets,
        color_hex,
    }
}

fn state_creed_for_region(world: &WorldState, rid: RegionId) -> &'static str {
    if let Some(owner) = world.graph.region_controller.get(&rid).copied().flatten() {
        let tags = world
            .graph
            .actors
            .get(&owner)
            .map(|a| a.doctrine_tags.as_slice())
            .unwrap_or(&[]);
        if tags.iter().any(|t| t.contains("spore")) {
            return "spore_mystic";
        }
        return "cistern_orthodox";
    }
    match world.graph.regions.get(&rid).map(|r| r.biome_tag.as_str()) {
        Some("spore_fen") => "spore_mystic",
        Some("dried_sea" | "glass_badlands") => "salt_ascetic",
        _ => "cistern_orthodox",
    }
}

fn site_avg_militancy(world: &WorldState, sid: SiteId) -> f64 {
    let Some(cohorts) = world.pops.get(&sid) else {
        return 0.20;
    };
    let mut total = 0i64;
    let mut wsum = 0.0;
    for c in cohorts {
        let sz = c.size.max(0);
        total += sz;
        wsum += (sz as f64) * c.militancy;
    }
    if total == 0 {
        0.20
    } else {
        wsum / total as f64
    }
}

fn site_avg_survival(world: &WorldState, sid: SiteId) -> f64 {
    let Some(cohorts) = world.pops.get(&sid) else {
        return 0.65;
    };
    let mut total = 0i64;
    let mut wsum = 0.0;
    for c in cohorts {
        let sz = c.size.max(0);
        total += sz;
        wsum += (sz as f64) * c.need_survival;
    }
    if total == 0 {
        0.65
    } else {
        wsum / total as f64
    }
}

impl SimModule for PopsV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "pops.v1".to_string(),
            slot: Some("pops".to_string()),
            phase: TickPhase::SocietyAndPolitics,
            depends_on: vec![],
            metrics: vec![
                MetricDescriptor {
                    key: "pop.total".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "people".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "pop.dominant_creed".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "creed".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "pop.minority_share".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "pop.need_survival".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "pop.militancy".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "pop.literacy".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![SymptomDescriptor {
                token: "sym:spore_cough".into(),
                gloss: "Refugee-borne spore cough spreading across settlements".into(),
            }],
            order_verbs: vec![],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn tick(&mut self, ctx: &mut TickCtx) {
        // 0. Tick down active refugee-borne spore-cough contagion timers & grant 120-tick post-contagion immunity
        let mut expired_contagion: Vec<RegionId> = Vec::new();
        ctx.world.region_contagion_ticks.retain(|&rid, ticks| {
            *ticks = ticks.saturating_sub(1);
            if *ticks == 0 {
                expired_contagion.push(rid);
                false
            } else {
                true
            }
        });
        for rid in expired_contagion {
            self.contagion_immune_until.insert(rid, ctx.tick + 120);
        }
        self.contagion_immune_until
            .retain(|_, until| *until > ctx.tick);

        // A. Merge arrived physical RefugeeWaves
        let wave_ids: Vec<EntityId> = ctx.world.graph.refugees.keys().copied().collect();
        for wid in wave_ids {
            let Some(wave) = ctx.world.graph.refugees.get(&wid).cloned() else {
                continue;
            };
            let physically_arrived = wave.active
                && wave.path.is_empty()
                && matches!(
                    wave.location,
                    EntityLocation::InRegion { .. } | EntityLocation::AtSite { .. }
                )
                && wave.location.current_region() == wave.dest_region;
            if !physically_arrived {
                continue;
            }

            if let Some(wm) = ctx.world.graph.refugees.get_mut(&wid) {
                wm.active = false;
            }

            if let Some(dest_sid) = ctx.world.graph.region_primary_site(wave.dest_region) {
                let cohorts = ctx.world.pops.entry(dest_sid).or_default();
                if let Some(existing) = cohorts
                    .iter_mut()
                    .find(|c| c.profession == wave.profession && c.creed == wave.creed)
                {
                    existing.size += wave.size;
                    existing.militancy = (existing.militancy + 0.05).min(1.0);
                } else {
                    for c in cohorts.iter_mut() {
                        c.militancy = (c.militancy + 0.02).min(1.0);
                    }
                    cohorts.push(PopCohort {
                        site_id: dest_sid,
                        region_id: wave.dest_region,
                        profession: wave.profession,
                        creed: wave.creed.clone(),
                        size: wave.size,
                        wealth: 8.0,
                        literacy: 0.25,
                        health: 0.65,
                        need_survival: 0.55,
                        need_everyday: 0.40,
                        need_status: 0.25,
                        militancy: 0.28,
                    });
                    cohorts.sort_by(|a, b| {
                        a.profession
                            .cmp(&b.profession)
                            .then_with(|| a.creed.cmp(&b.creed))
                    });
                }
            }

            ctx.bus.emit(
                ctx.tick,
                "pops.v1",
                EventKind::RefugeeArrived,
                wid,
                vec![wave.origin_region, wave.dest_region],
                serde_json::json!({
                    "origin": wave.origin_region,
                    "dest": wave.dest_region,
                    "profession": wave.profession.as_str(),
                    "creed": wave.creed,
                    "size": wave.size,
                }),
                ChronicleTier::Minor,
            );

            if wave.carries_spore_cough {
                let dest_immune = self
                    .contagion_immune_until
                    .get(&wave.dest_region)
                    .copied()
                    .unwrap_or(0)
                    > ctx.tick;
                if !dest_immune {
                    let prev_ticks = ctx
                        .world
                        .region_contagion_ticks
                        .get(&wave.dest_region)
                        .copied()
                        .unwrap_or(0);
                    ctx.world.region_contagion_ticks.insert(wave.dest_region, 35);
                    if prev_ticks == 0 {
                        ctx.bus.emit(
                            ctx.tick,
                            "pops.v1",
                            EventKind::ContagionSpread,
                            wave.dest_region,
                            vec![wid, wave.origin_region],
                            serde_json::json!({
                                "origin": wave.origin_region,
                                "size": wave.size,
                                "symptom": "sym:spore_cough",
                            }),
                            ChronicleTier::Notable,
                        );
                    }
                }
            }
        }

        // Prune extinct 0-POP sects every 35 ticks instead of freezing religious evolution at a hard cap
        if ctx.tick % 35 == 0 && !ctx.world.sects.is_empty() {
            let mut active_creeds: BTreeSet<String> = BTreeSet::new();
            for site_cohorts in ctx.world.pops.values() {
                for c in site_cohorts {
                    if c.size > 0 {
                        active_creeds.insert(c.creed.clone());
                    }
                }
            }
            let tick_now = ctx.tick;
            ctx.world.sects.retain(|sect_id, sect| {
                active_creeds.contains(sect_id) || tick_now.saturating_sub(sect.formed_tick) < 70
            });
        }

        // B. Update every Site's PopCohorts, Creed Schism/Assimilation, and Refugee Spawning
        let mut active_waves = ctx
            .world
            .graph
            .refugees
            .values()
            .filter(|w| w.active)
            .count();

        let capital_regions: BTreeSet<RegionId> = ctx
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .filter_map(|a| ctx.world.graph.actor_capital_region(a.id))
            .collect();

        let mut rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        if !rids.is_empty() {
            let rot = ((ctx.tick / 25) as usize) % rids.len();
            rids.rotate_left(rot);
        }
        let max_active_waves = rids.len().clamp(6, 16);
        for &rid in &rids {
            let Some(sid) = ctx.world.graph.region_primary_site(rid) else {
                continue;
            };
            let state_creed = state_creed_for_region(ctx.world, rid);
            let region_name = ctx
                .world
                .graph
                .regions
                .get(&rid)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| rid.to_string());
            let region_tax = ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.20);
            let has_archive = ctx
                .world
                .graph
                .archives
                .values()
                .any(|a| a.region_id == rid && !a.entries.is_empty());

            let has_contagion = ctx
                .world
                .region_contagion_ticks
                .get(&rid)
                .copied()
                .unwrap_or(0)
                > 0;
            let (has_spore_sym, has_water_bitter, has_soil_crust, has_glass_storm) = ctx
                .world
                .truth
                .entities
                .get(&rid)
                .map(|t| {
                    (
                        t.symptoms.contains("sym:spore_cough")
                            || t.symptoms.contains("sym:spore_amber_haze"),
                        t.symptoms.contains("sym:water_bitter"),
                        t.symptoms.contains("sym:soil_crust_white"),
                        t.symptoms.contains("sym:glass_storm"),
                    )
                })
                .unwrap_or((false, false, false, false));
            let has_spore_or_contagion = has_spore_sym || has_contagion;

            if let Some(cohorts) = ctx.world.pops.get_mut(&sid) {
                let total_pop: i64 = cohorts.iter().map(|c| c.size.max(0)).sum();
                let scribes_pop: i64 = cohorts
                    .iter()
                    .filter(|c| c.profession == Profession::Scribes)
                    .map(|c| c.size.max(0))
                    .sum();
                let scribes_share = if total_pop > 0 {
                    scribes_pop as f64 / total_pop as f64
                } else {
                    0.0
                };
                let archive_bonus = if has_archive { 0.08 } else { 0.0 };
                let base_lit_target =
                    (0.15 + 0.85 * (scribes_share * 6.0).min(0.85) + archive_bonus).clamp(0.05, 0.98);

                for c in cohorts.iter_mut() {
                    // Health
                    let mut h_delta = 0.0;
                    if c.need_survival > 0.65 {
                        h_delta += 0.006;
                    } else if c.need_survival < 0.45 {
                        h_delta -= 0.015;
                    }
                    if has_spore_or_contagion {
                        h_delta -= 0.008;
                    }
                    if has_water_bitter {
                        h_delta -= 0.006;
                    }
                    if has_glass_storm {
                        h_delta -= 0.004;
                    }
                    c.health = (c.health + h_delta).clamp(0.10, 1.0);

                    // Literacy
                    let prof_mult = match c.profession {
                        Profession::Scribes => 1.35,
                        Profession::Clergy => 1.20,
                        Profession::WaterKeepers => 1.05,
                        Profession::Farmers => 0.78,
                        _ => 0.95,
                    };
                    let target_lit = (base_lit_target * prof_mult).clamp(0.05, 0.98);
                    c.literacy = (c.literacy * 0.97 + target_lit * 0.03).clamp(0.05, 0.98);

                    // Militancy
                    let mut mil_delta = 0.0;
                    if c.need_survival < 0.55 {
                        mil_delta += (0.55 - c.need_survival) * 0.06;
                    }
                    if region_tax > 0.30 {
                        mil_delta += (region_tax - 0.30) * 0.08;
                    }
                    if c.creed != state_creed && c.need_everyday < 0.55 {
                        mil_delta += 0.012;
                    }
                    if has_soil_crust && c.profession == Profession::Farmers {
                        mil_delta += 0.004;
                    }
                    if c.need_survival > 0.72 && region_tax <= 0.25 && mil_delta <= 0.0 {
                        mil_delta -= 0.010;
                    }
                    c.militancy = (c.militancy + mil_delta).clamp(0.02, 1.0);

                    // Natural growth / attrition every 10 ticks
                    if ctx.tick % 10 == 0 {
                        if c.size > 0 && c.health > 0.70 && c.need_survival > 0.65 {
                            let rate = ctx.rng.gen_range(0.005..=0.015);
                            let grow = ((c.size as f64) * rate).round().max(1.0) as i64;
                            c.size = (c.size + grow).min(2500);
                        } else if c.need_survival < 0.35 && c.size > 0 {
                            let rate = ctx.rng.gen_range(0.01..=0.03);
                            let loss = ((c.size as f64) * rate).round().max(1.0) as i64;
                            let min_floor = if capital_regions.contains(&rid) { 5 } else { 0 };
                            c.size = (c.size - loss).max(min_floor);
                        }
                    }
                }
                if ctx.tick % 10 == 0 {
                    cohorts.retain(|c| c.size > 0);
                }

                // Creed Schism / Peaceful Assimilation every 35 ticks
                if ctx.tick % 35 == 0 {
                    let last_schism = self.last_schism_tick.get(&rid).copied().unwrap_or(0);
                    let schism_ready = last_schism == 0 || ctx.tick.saturating_sub(last_schism) >= 80;
                    let militant_min = cohorts
                        .iter()
                        .enumerate()
                        .find(|(_, c)| c.creed != state_creed && c.militancy > 0.68 && c.size >= 35)
                        .map(|(idx, c)| (idx, c.profession, c.creed.clone()));

                    if schism_ready {
                        if let Some((min_idx, min_prof, min_creed)) = militant_min {
                            let maj_idx = cohorts
                                .iter()
                                .enumerate()
                                .filter(|(_, c)| c.creed == state_creed && c.size >= 40)
                                .max_by_key(|(_, c)| (c.profession == min_prof, c.size))
                                .map(|(i, _)| i);
                            if let Some(mi) = maj_idx {
                                let frac = ctx.rng.gen_range(0.05..=0.12);
                                let conv = ((cohorts[mi].size as f64) * frac)
                                    .round()
                                    .max(5.0) as i64;
                                let actual_conv = conv.min(cohorts[mi].size - 15).max(0);
                                if actual_conv > 0 {
                                    cohorts[mi].size -= actual_conv;
                                    let target_prof = cohorts[mi].profession;
                                    if let Some(dest_c) = cohorts.iter_mut().find(|c| {
                                        c.profession == target_prof && c.creed == min_creed
                                    }) {
                                        dest_c.size += actual_conv;
                                    } else {
                                        cohorts[min_idx].size += actual_conv;
                                    }
                                    self.last_schism_tick.insert(rid, ctx.tick);
                                    ctx.bus.emit(
                                        ctx.tick,
                                        "pops.v1",
                                        EventKind::CreedSchism,
                                        rid,
                                        vec![sid],
                                        serde_json::json!({
                                            "region": rid,
                                            "minority_creed": min_creed,
                                            "converted": actual_conv,
                                        }),
                                        ChronicleTier::Notable,
                                    );

                                    // D5: Mutating Local Sects — mint procedural sect with mechanical tenets
                                    let region_has_sect = ctx
                                        .world
                                        .sects
                                        .values()
                                        .any(|s| s.origin_region == rid);
                                    if ctx.world.sects.len() < 24 && !region_has_sect {
                                        let sect = build_procedural_sect(
                                            rid,
                                            &region_name,
                                            ctx.tick,
                                            ctx.world.sects.len(),
                                        );
                                        let sect_id = sect.id.clone();
                                        let sect_name = sect.name.clone();
                                        let tenet_strs: Vec<&'static str> =
                                            sect.tenets.iter().map(|t| t.as_str()).collect();
                                        ctx.world.sects.insert(sect_id.clone(), sect);
                                        cohorts[min_idx].creed = sect_id.clone();
                                        cohorts.sort_by(|a, b| {
                                            a.profession
                                                .cmp(&b.profession)
                                                .then_with(|| a.creed.cmp(&b.creed))
                                        });
                                        ctx.bus.emit(
                                            ctx.tick,
                                            "pops.v1",
                                            EventKind::SectFounded,
                                            rid,
                                            vec![sid],
                                            serde_json::json!({
                                                "sect_id": sect_id,
                                                "name": sect_name,
                                                "tenets": tenet_strs,
                                            }),
                                            ChronicleTier::Historic,
                                        );
                                    }
                                }
                            }
                        }
                    }

                    // Peaceful assimilation toward state creed when calm and well-fed
                    let mut assim_moves: Vec<(usize, Profession, i64)> = Vec::new();
                    for (idx, c) in cohorts.iter().enumerate() {
                        if c.creed != state_creed
                            && c.militancy < 0.20
                            && c.need_survival > 0.78
                            && c.size > 20
                        {
                            let amt = ((c.size as f64) * 0.02).round().max(1.0) as i64;
                            let safe_amt = amt.min(c.size - 15).max(0);
                            if safe_amt > 0 {
                                assim_moves.push((idx, c.profession, safe_amt));
                            }
                        }
                    }
                    for (from_idx, prof, amt) in assim_moves {
                        if let Some(maj_idx) = cohorts
                            .iter()
                            .position(|c| c.profession == prof && c.creed == state_creed)
                        {
                            cohorts[from_idx].size -= amt;
                            cohorts[maj_idx].size += amt;
                        }
                    }
                }
            }

            // Physical Refugee Wave Spawning every 25 ticks (scaled cap, 75-tick departure cooldown,
            // average-vs-average destination comparison, no contagious/worse-survival ping-pong)
            let depart_ready = self
                .last_refugee_departure_tick
                .get(&rid)
                .map(|&last| ctx.tick.saturating_sub(last) >= 75)
                .unwrap_or(true);
            if ctx.tick % 25 == 0 && active_waves < max_active_waves && depart_ready {
                let candidate = ctx.world.pops.get(&sid).and_then(|cohorts| {
                    cohorts
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| {
                            c.size >= 60 && (c.need_survival < 0.42 || c.militancy > 0.78)
                        })
                        .max_by(|(_, a), (_, b)| {
                            let score_a = (1.0 - a.need_survival) + a.militancy;
                            let score_b = (1.0 - b.need_survival) + b.militancy;
                            score_a
                                .partial_cmp(&score_b)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .map(|(idx, c)| (idx, c.profession, c.creed.clone(), c.size))
                });

                if let Some((cohort_idx, prof, creed, size)) = candidate {
                    let cur_food_price = ctx
                        .world
                        .markets
                        .get(&sid)
                        .and_then(|m| m.prices.get(&ResourceKind::Food).copied())
                        .unwrap_or(1.0);
                    let origin_avg_mil = site_avg_militancy(ctx.world, sid);
                    let origin_avg_surv = site_avg_survival(ctx.world, sid);
                    let nbs = ctx.world.graph.neighbor_regions(rid);
                    let mut best_nb: Option<(RegionId, f64, f64)> = None;
                    for nb in nbs {
                        // Never flee into a region with active spore-cough contagion
                        if ctx
                            .world
                            .region_contagion_ticks
                            .get(&nb)
                            .copied()
                            .unwrap_or(0)
                            > 0
                        {
                            continue;
                        }
                        let nb_sid = ctx.world.graph.region_primary_site(nb);
                        let nb_food_price = nb_sid
                            .and_then(|ns| ctx.world.markets.get(&ns))
                            .and_then(|m| m.prices.get(&ResourceKind::Food).copied())
                            .unwrap_or(1.0);
                        let nb_mil = nb_sid
                            .map(|ns| site_avg_militancy(ctx.world, ns))
                            .unwrap_or(0.20);
                        let nb_surv = nb_sid
                            .map(|ns| site_avg_survival(ctx.world, ns))
                            .unwrap_or(0.65);
                        // Exclude destinations with worse average survival than origin
                        if nb_surv < origin_avg_surv {
                            continue;
                        }
                        let better = nb_food_price + 0.10 < cur_food_price
                            || nb_mil + 0.12 < origin_avg_mil
                            || nb_surv > origin_avg_surv + 0.15;
                        if better
                            && best_nb
                                .map(|(_, bp, _)| nb_food_price < bp)
                                .unwrap_or(true)
                        {
                            best_nb = Some((nb, nb_food_price, nb_mil));
                        }
                    }

                    if let Some((dest_r, _, _)) = best_nb {
                        let frac = ctx.rng.gen_range(0.18..=0.28);
                        let wave_size = ((size as f64) * frac).round() as i64;
                        if wave_size >= 15 && size - wave_size >= 15 {
                            if let Some(cohorts) = ctx.world.pops.get_mut(&sid) {
                                cohorts[cohort_idx].size -= wave_size;
                            }
                            let wid = ctx.world.graph.alloc_id();
                            ctx.world.graph.refugees.insert(
                                wid,
                                RefugeeWave {
                                    id: wid,
                                    origin_region: rid,
                                    dest_region: dest_r,
                                    location: EntityLocation::InRegion { region_id: rid },
                                    path: vec![dest_r],
                                    profession: prof,
                                    creed: creed.clone(),
                                    size: wave_size,
                                    active: true,
                                    carries_spore_cough: has_spore_or_contagion,
                                },
                            );
                            self.last_refugee_departure_tick.insert(rid, ctx.tick);
                            active_waves += 1;
                            ctx.bus.emit(
                                ctx.tick,
                                "pops.v1",
                                EventKind::RefugeeWaveSpawned,
                                wid,
                                vec![rid, dest_r],
                                serde_json::json!({
                                    "origin": rid,
                                    "dest": dest_r,
                                    "profession": prof.as_str(),
                                    "creed": creed,
                                    "size": wave_size,
                                }),
                                ChronicleTier::Notable,
                            );
                        }
                    }
                }
            }

            // C. Bottom-Up Sync to Estates & Region Literacy
            if let Some(cohorts) = ctx.world.pops.get(&sid) {
                let mut total_pop = 0i64;
                let mut weighted_lit = 0.0;
                let mut estate_stats: BTreeMap<EstateKind, (i64, f64)> = BTreeMap::new();
                for c in cohorts {
                    let sz = c.size.max(0);
                    total_pop += sz;
                    weighted_lit += (sz as f64) * c.literacy;
                    let entry = estate_stats
                        .entry(c.profession.estate_kind())
                        .or_insert((0, 0.0));
                    entry.0 += sz;
                    entry.1 += (sz as f64) * c.militancy;
                }
                if total_pop > 0 {
                    let avg_lit = weighted_lit / total_pop as f64;
                    let cur_lit = ctx.world.region_literacy.get(&rid).copied().unwrap_or(0.35);
                    ctx.world
                        .region_literacy
                        .insert(rid, (cur_lit * 0.85 + avg_lit * 0.15).clamp(0.05, 0.98));

                    // Sync estate unrest/influence every 10 ticks so bottom-up POP distress drives
                    // PoliticsV1 without dampening multi-tick coup/crisis dynamics.
                    if ctx.tick % 10 == 0 {
                        for est in ctx.world.graph.estates.values_mut() {
                            if est.region_id != rid {
                                continue;
                            }
                            if let Some(&(epop, wmil)) = estate_stats.get(&est.estate_kind) {
                                if epop > 0 {
                                    let pop_avg_mil = wmil / epop as f64;
                                    let pop_share =
                                        (epop as f64 / total_pop as f64).clamp(0.05, 0.65);
                                    est.unrest =
                                        (est.unrest * 0.75 + pop_avg_mil * 0.25).clamp(0.02, 1.0);
                                    est.influence =
                                        (est.influence * 0.85 + pop_share * 0.15).clamp(0.05, 0.65);
                                }
                            }
                        }
                    }
                }
            }

            // D. Mechanical Sect Tenet Effects (every 30 ticks)
            if ctx.tick % 30 == 0 && !ctx.world.sects.is_empty() {
                let (spores_adherents, militia_adherents) = ctx
                    .world
                    .pops
                    .get(&sid)
                    .map(|cohorts| {
                        let mut sp = 0i64;
                        let mut mil = 0i64;
                        for c in cohorts {
                            if let Some(sect) = ctx.world.sects.get(&c.creed) {
                                let sz = c.size.max(0);
                                if sect.tenets.contains(&SectTenet::HoardsSpores) {
                                    sp += sz;
                                }
                                if sect.tenets.contains(&SectTenet::ZealousMilitia) {
                                    mil += sz;
                                }
                            }
                        }
                        (sp, mil)
                    })
                    .unwrap_or((0, 0));

                if spores_adherents >= 40 {
                    ctx.world
                        .pending_stock_deltas
                        .push((sid, ResourceKind::Spores, 8));
                }
                if militia_adherents >= 30 {
                    for est in ctx.world.graph.estates.values_mut() {
                        if est.region_id == rid {
                            est.unrest = (est.unrest - 0.03).max(0.02);
                        }
                    }
                    let controller = ctx
                        .world
                        .graph
                        .region_controller
                        .get(&rid)
                        .copied()
                        .flatten();
                    for army in ctx.world.graph.armies.values_mut() {
                        if army.active
                            && army.location.current_region() == rid
                            && Some(army.owner_actor_id) == controller
                        {
                            army.morale = (army.morale + 0.03).min(1.0);
                        }
                    }
                }
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            if world.region_contagion_ticks.get(&rid).copied().unwrap_or(0) > 0 {
                world.truth.add_symptom(rid, "sym:spore_cough");
            }
            let Some(sid) = world.graph.region_primary_site(rid) else {
                continue;
            };
            let Some(cohorts) = world.pops.get(&sid) else {
                continue;
            };
            let mut total_pop = 0i64;
            let mut w_surv = 0.0;
            let mut w_mil = 0.0;
            let mut w_lit = 0.0;
            let mut creed_totals: BTreeMap<String, i64> = BTreeMap::new();

            for c in cohorts {
                let sz = c.size.max(0);
                total_pop += sz;
                w_surv += (sz as f64) * c.need_survival;
                w_mil += (sz as f64) * c.militancy;
                w_lit += (sz as f64) * c.literacy;
                *creed_totals.entry(c.creed.clone()).or_insert(0) += sz;
            }

            let (dom_creed, dom_pop) = creed_totals
                .into_iter()
                .max_by(|(ca, sa), (cb, sb)| sa.cmp(sb).then_with(|| cb.cmp(ca)))
                .unwrap_or_else(|| ("cistern_orthodox".to_string(), 0));
            let denom = total_pop.max(1) as f64;
            let minority_share = ((total_pop - dom_pop).max(0) as f64 / denom).clamp(0.0, 1.0);
            let avg_surv = if total_pop > 0 { w_surv / denom } else { 0.0 };
            let avg_mil = if total_pop > 0 { w_mil / denom } else { 0.0 };
            let avg_lit = if total_pop > 0 { w_lit / denom } else { 0.0 };

            world.truth.set_measured(rid, "pop.total", FieldValue::Int(total_pop));
            world
                .truth
                .set_measured(rid, "pop.dominant_creed", FieldValue::Text(dom_creed));
            world
                .truth
                .set_measured(rid, "pop.minority_share", FieldValue::Float(minority_share));
            world
                .truth
                .set_measured(rid, "pop.need_survival", FieldValue::Float(avg_surv));
            world
                .truth
                .set_measured(rid, "pop.militancy", FieldValue::Float(avg_mil));
            world
                .truth
                .set_measured(rid, "pop.literacy", FieldValue::Float(avg_lit));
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
    fn refugee_ping_pong_prevented_by_average_comparison_and_contagion_immunity() {
        let cfg = LegendsConfig {
            region_count: 4,
            actor_count: 2,
            prehistory_years: 100,
        };
        let (w, b) = LegendsGenerator::generate("pass3a_no_pingpong", 30303, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        // Find two neighboring regions A and B
        let reg_a = engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&rid| !engine.world.graph.neighbor_regions(rid).is_empty())
            .expect("expected region with neighbor");
        let reg_b = engine.world.graph.neighbor_regions(reg_a)[0];
        let sid_a = engine.world.graph.region_primary_site(reg_a).unwrap();
        let sid_b = engine.world.graph.region_primary_site(reg_b).unwrap();

        // Advance to tick 24
        engine.step_n(24);

        // Give A and B IDENTICAL average militancy/survival (0.45 / 0.50) and identical food price,
        // with one outlier militant cohort in A (previously caused single-cohort vs neighbor-avg ping-pong!)
        if let Some(cohorts) = engine.world.pops.get_mut(&sid_a) {
            for (idx, c) in cohorts.iter_mut().enumerate() {
                c.size = 100;
                c.need_survival = 0.50;
                c.militancy = if idx == 0 { 0.85 } else { 0.35 };
            }
        }
        if let Some(cohorts) = engine.world.pops.get_mut(&sid_b) {
            for c in cohorts.iter_mut() {
                c.size = 100;
                c.need_survival = 0.50;
                c.militancy = 0.45;
            }
        }
        for &rid in &engine.world.graph.neighbor_regions(reg_a) {
            if let Some(ns) = engine.world.graph.region_primary_site(rid) {
                if let Some(mkt) = engine.world.markets.get_mut(&ns) {
                    mkt.prices.insert(ResourceKind::Food, 1.5);
                }
                if rid != reg_b {
                    // Mark other neighbors contagious so only reg_b is tested
                    engine.world.region_contagion_ticks.insert(rid, 30);
                }
            }
        }
        if let Some(mkt) = engine.world.markets.get_mut(&sid_a) {
            mkt.prices.insert(ResourceKind::Food, 1.5);
        }
        // Align v2 Bread/Grain commodity quotes & stocks between A and B so EconomyV1's
        // v2->SiteMarket price projection keeps food prices identical for the militancy check.
        for &rid in &[reg_a, reg_b] {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Bread, 40);
            inv.stocks.insert(CommodityKind::Grain, 40);
            if let Some(cm) = engine.world.commodity_markets.get_mut(&rid) {
                for &ck in &[CommodityKind::Bread, CommodityKind::Grain] {
                    if let Some(q) = cm.get_mut(&ck) {
                        q.spot_price = 1.5;
                        q.bid_price = 1.44;
                        q.ask_price = 1.56;
                    }
                }
            }
        }

        // Tick 25: average militancy in A is <= B's average + 0.12, so NO ping-pong wave spawns toward B
        let waves_before = engine.world.graph.refugees.len();
        engine.step_n(1);
        let spawned_to_b = engine
            .world
            .graph
            .refugees
            .values()
            .skip(waves_before)
            .any(|w| w.origin_region == reg_a && w.dest_region == reg_b);
        assert!(
            !spawned_to_b,
            "expected average-vs-average check to prevent outlier-cohort ping-pong from A to B"
        );

        // Now test 120-tick post-contagion immunity + no duplicate ContagionSpread on refresh:
        // Expire contagion in reg_b (1 -> 0 on next tick => sets 120-tick immunity)
        engine.world.region_contagion_ticks.insert(reg_b, 1);
        engine.step_n(1);
        assert_eq!(
            engine.world.region_contagion_ticks.get(&reg_b).copied().unwrap_or(0),
            0
        );

        // Deliver a contagious RefugeeWave directly at reg_b during its 120-tick immunity window
        let wid = engine.world.graph.alloc_id();
        engine.world.graph.refugees.insert(
            wid,
            RefugeeWave {
                id: wid,
                origin_region: reg_a,
                dest_region: reg_b,
                location: EntityLocation::InRegion { region_id: reg_b },
                path: vec![],
                profession: Profession::Farmers,
                creed: "cistern_orthodox".into(),
                size: 20,
                active: true,
                carries_spore_cough: true,
            },
        );
        let contagion_events_before = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::ContagionSpread && e.primary_entity == reg_b)
            .count();
        engine.step_n(1);
        let contagion_events_after = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::ContagionSpread && e.primary_entity == reg_b)
            .count();
        assert_eq!(
            engine.world.region_contagion_ticks.get(&reg_b).copied().unwrap_or(0),
            0,
            "expected post-contagion immunity to block immediate re-infection"
        );
        assert_eq!(
            contagion_events_after, contagion_events_before,
            "expected no ContagionSpread event while destination is immune"
        );
    }
}
