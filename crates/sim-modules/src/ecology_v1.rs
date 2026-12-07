use policy_dsl::PolicyAction;
use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionEcoState {
    pub water_table: f64,
    pub salinity: f64,
    pub fertility: f64,
    pub spore_density: f64,
    pub storm_ticks: u32,
    pub sluice_stress: f64,
    pub last_yield_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingExperiment {
    pub exp_id: u64,
    pub actor_id: ActorId,
    pub region_id: RegionId,
    pub action: String,
    pub resolves_at_tick: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct EcologyV1 {
    pub regions: BTreeMap<RegionId, RegionEcoState>,
    pub experiments: Vec<PendingExperiment>,
    pub next_exp_id: u64,
}

impl SimModule for EcologyV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "ecology.v1".to_string(),
            slot: Some("ecology_agriculture".to_string()),
            phase: TickPhase::Environment,
            depends_on: vec![],
            metrics: vec![
                MetricDescriptor {
                    key: "eco.water_table".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Hidden,
                    unit: "ratio".into(),
                    policy_readable: false,
                },
                MetricDescriptor {
                    key: "eco.salinity".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Hidden,
                    unit: "ratio".into(),
                    policy_readable: false,
                },
                MetricDescriptor {
                    key: "eco.yield_ratio".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "route_hazard".into(),
                    entity_kind: EntityKind::Route,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![
                SymptomDescriptor {
                    token: "sym:soil_crust_white".into(),
                    gloss: "Pale mineral crust on irrigated fields".into(),
                },
                SymptomDescriptor {
                    token: "sym:water_bitter".into(),
                    gloss: "Wells taste sharp and metallic".into(),
                },
                SymptomDescriptor {
                    token: "sym:spore_amber_haze".into(),
                    gloss: "Dense golden spores drifting downwind".into(),
                },
                SymptomDescriptor {
                    token: "sym:sluice_groan".into(),
                    gloss: "Vibration and heat from ancient sluice".into(),
                },
                SymptomDescriptor {
                    token: "sym:glass_storm".into(),
                    gloss: "Abrasive silica winds grounding couriers".into(),
                },
            ],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "experiment".into(),
                    summary: "Run empirical field trial in region (region, action)".into(),
                },
                OrderVerbSpec {
                    verb: "repair_infra".into(),
                    summary: "Repair pre-collapse sluices and relieve sluice_stress (region, amount?)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec {
                    name: "apply_treatment".into(),
                    arity: 1,
                    summary: "Apply field treatment tag across region".into(),
                },
                ActionSpec {
                    name: "repair_infra".into(),
                    arity: 1,
                    summary: "Maintain pre-collapse sluices with salvage".into(),
                },
            ],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for rid in rids {
            let biome = ctx.world.graph.regions[&rid].biome_tag.as_str();
            let (wt, sal, sp): (f64, f64, f64) = match biome {
                "alkali_steppe" => (0.48, 0.34, 0.18),
                "dried_sea" => (0.38, 0.42, 0.12),
                "spore_fen" => (0.68, 0.16, 0.48),
                "sluice_valley" => (0.64, 0.24, 0.22),
                _ => (0.44, 0.30, 0.25),
            };
            self.regions.insert(
                rid,
                RegionEcoState {
                    water_table: (wt + ctx.rng.gen_range(-0.08f64..0.08f64)).clamp(0.15, 0.95),
                    salinity: (sal + ctx.rng.gen_range(-0.05f64..0.08f64)).clamp(0.05, 0.85),
                    fertility: ctx.rng.gen_range(0.55f64..0.88f64),
                    spore_density: (sp + ctx.rng.gen_range(-0.05f64..0.10f64)).clamp(0.05, 0.85),
                    storm_ticks: 0,
                    sluice_stress: ctx.rng.gen_range(0.15..0.45),
                    last_yield_ratio: 0.80,
                },
            );
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "experiment" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing region entity id".into(),
                    });
                };
                let Some(action) = order.params.get("action").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing experiment action tag".into(),
                    });
                };
                if ctx.world.graph.region_controller.get(&rid).copied().flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control target region".into(),
                    });
                }
                self.next_exp_id += 1;
                let eid = self.next_exp_id;
                self.experiments.push(PendingExperiment {
                    exp_id: eid,
                    actor_id: order.actor_id,
                    region_id: rid,
                    action: action.to_string(),
                    resolves_at_tick: ctx.tick + 4,
                });
                Some(OrderOutcome::Accepted {
                    note: format!("exp:{eid} scheduled for tick {}", ctx.tick + 4),
                })
            }
            "repair_infra" | "repair" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing region entity id".into(),
                    });
                };
                if ctx.world.graph.region_controller.get(&rid).copied().flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control target region".into(),
                    });
                }
                let amount = order
                    .params
                    .get("amount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(2)
                    .clamp(1, 20);
                let scale = (amount as f64 / 2.0).clamp(0.5, 3.0);
                let Some(st) = self.regions.get_mut(&rid) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown region {rid}"),
                    });
                };
                st.sluice_stress = (st.sluice_stress - 0.25 * scale).max(0.05);
                let new_stress = st.sluice_stress;

                if let Some(reg) = ctx.world.graph.regions.get(&rid) {
                    let sids = reg.site_ids.clone();
                    for sid in sids {
                        if let Some(site) = ctx.world.graph.sites.get_mut(&sid) {
                            if site.site_kind == SiteKind::Sluice {
                                site.integrity = (site.integrity + 0.18 * scale).min(1.0);
                                let recently_repaired = site
                                    .biography
                                    .last()
                                    .map(|ev| {
                                        ev.action == "repaired"
                                            && ctx.tick.saturating_sub(ev.tick) < 30
                                    })
                                    .unwrap_or(false);
                                if !recently_repaired {
                                    push_site_biography(
                                        site,
                                        ctx.tick,
                                        Some(order.actor_id),
                                        "repaired",
                                        format!(
                                            "Sluice reinforced by salvage crews (integrity {:.2})",
                                            site.integrity
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }
                if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                    ctx.world
                        .pending_stock_deltas
                        .push((sid, ResourceKind::Salvage, -(amount * 2).min(20)));
                }
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "repaired sluice infrastructure in {rid} (amount={amount}, stress={new_stress:.2})"
                    ),
                })
            }
            _ => None,
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        match action.action_name.as_str() {
            "apply_treatment" => {
                let tag = action.arg_str(0, "tag").unwrap_or("").to_string();
                if let Some(st) = self.regions.get_mut(&action.target_entity) {
                    apply_treatment_effect(st, &tag, &ctx.world.physics);
                    let has_salt_sinkhole = ctx
                        .world
                        .graph
                        .regions
                        .get(&action.target_entity)
                        .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::SaltSinkhole))
                        .unwrap_or(false);
                    if has_salt_sinkhole {
                        st.fertility = st.fertility.min(0.62);
                    }
                    ctx.world
                        .region_treatments
                        .entry(action.target_entity)
                        .or_default()
                        .push(tag);
                    return true;
                }
                false
            }
            "repair_infra" => {
                if let Some(st) = self.regions.get_mut(&action.target_entity) {
                    st.sluice_stress = (st.sluice_stress - 0.25).max(0.05);
                    if let Some(reg) = ctx.world.graph.regions.get(&action.target_entity) {
                        let sids = reg.site_ids.clone();
                        for sid in sids {
                            if let Some(site) = ctx.world.graph.sites.get_mut(&sid) {
                                if site.site_kind == SiteKind::Sluice {
                                    site.integrity = (site.integrity + 0.18).min(1.0);
                                    let recently_repaired = site
                                        .biography
                                        .last()
                                        .map(|ev| {
                                            ev.action == "repaired"
                                                && ctx.tick.saturating_sub(ev.tick) < 30
                                        })
                                        .unwrap_or(false);
                                    if !recently_repaired {
                                        push_site_biography(
                                            site,
                                            ctx.tick,
                                            Some(action.actor_id),
                                            "repaired",
                                            format!(
                                                "Sluice reinforced by salvage crews (integrity {:.2})",
                                                site.integrity
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let season = ctx.world.season();
        let physics = ctx.world.physics.clone();
        let rids: Vec<RegionId> = self.regions.keys().copied().collect();

        // 1. Resolve matured empirical experiments
        let mut remaining = Vec::new();
        for exp in std::mem::take(&mut self.experiments) {
            if ctx.tick >= exp.resolves_at_tick {
                let mut scar_formed_salt = false;
                let mut final_salinity = 0.0;
                let outcome_str = if let Some(st) = self.regions.get_mut(&exp.region_id) {
                    let prev_sal = st.salinity;
                    let prev_sp = st.spore_density;
                    apply_treatment_effect(st, &exp.action, &physics);
                    final_salinity = st.salinity;
                    if exp.action.eq_ignore_ascii_case(&physics.alkali_aggravant) && st.salinity > 0.72 {
                        scar_formed_salt = true;
                    }
                    let d_sal = st.salinity - prev_sal;
                    let d_sp = st.spore_density - prev_sp;
                    let is_known_tag = exp.action.eq_ignore_ascii_case(&physics.alkali_remedy)
                        || exp.action.eq_ignore_ascii_case(&physics.alkali_aggravant)
                        || exp.action.eq_ignore_ascii_case(&physics.spore_stabilizer)
                        || exp.action.eq_ignore_ascii_case(&physics.spore_blight_trigger);
                    let sal_sym = if d_sal < -0.05 {
                        " sym:-soil_crust_white"
                    } else if d_sal > 0.05 {
                        " sym:soil_crust_white"
                    } else {
                        ""
                    };
                    let spore_sym = if d_sp < -0.05 {
                        " sym:-spore_amber_haze"
                    } else if d_sp > 0.05 {
                        " sym:spore_amber_haze"
                    } else {
                        ""
                    };
                    let empirical_note = if !is_known_tag {
                        if st.spore_density > 0.45 && st.salinity > 0.40 {
                            " | note: soil salinity & white crust showed no shift; airborne amber spores remained unaltered (try ash/fallow/leach/gypsum soil trials, brine/mist/smoke/chalk/shade spore protocols, or excavated ruin tablets)"
                        } else if st.spore_density > 0.45 {
                            " | note: soil salinity & white crust showed no shift; airborne amber spores remained unaltered (try brine/mist, smoke, chalk, or shade protocols, or excavated ruin tablets)"
                        } else {
                            " | note: soil salinity & white crust showed no shift; airborne amber spores remained unaltered (try ash, fallow, leach, or gypsum soil protocols, or excavated ruin tablets)"
                        }
                    } else {
                        ""
                    };
                    format!(
                        "exp:{} act={} @{} -> obs:salinity={:+.2} obs:spores={:+.2}{}{}{}",
                        exp.exp_id,
                        exp.action,
                        exp.region_id,
                        d_sal,
                        d_sp,
                        sal_sym,
                        spore_sym,
                        empirical_note
                    )
                } else {
                    format!("exp:{} failed: unknown region", exp.exp_id)
                };
                if scar_formed_salt {
                    let already_scarred = ctx
                        .world
                        .graph
                        .regions
                        .get(&exp.region_id)
                        .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::SaltSinkhole))
                        .unwrap_or(true);
                    if !already_scarred {
                        let rname = ctx
                            .world
                            .graph
                            .regions
                            .get(&exp.region_id)
                            .map(|r| r.name.clone())
                            .unwrap_or_else(|| exp.region_id.to_string());
                        let summary = format!(
                            "Aggravant trial ({}) collapsed saline crust in {} into a permanent salt sinkhole (salinity {:.2})",
                            exp.action, rname, final_salinity
                        );
                        if let Some(region) = ctx.world.graph.regions.get_mut(&exp.region_id) {
                            region.scars.push(WorldScar {
                                kind: WorldScarKind::SaltSinkhole,
                                formed_tick: ctx.tick,
                                summary: summary.clone(),
                            });
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "ecology.v1",
                            EventKind::WorldScarFormed,
                            exp.region_id,
                            vec![exp.actor_id],
                            serde_json::json!({
                                "scar": WorldScarKind::SaltSinkhole.as_str(),
                                "summary": summary,
                            }),
                            ChronicleTier::Historic,
                        );
                    }
                }
                let has_salt_sinkhole = ctx
                    .world
                    .graph
                    .regions
                    .get(&exp.region_id)
                    .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::SaltSinkhole))
                    .unwrap_or(false);
                if has_salt_sinkhole {
                    if let Some(st) = self.regions.get_mut(&exp.region_id) {
                        st.fertility = st.fertility.min(0.62);
                    }
                }
                if let Some(ledger) = ctx.world.ledgers.get_mut(&exp.actor_id) {
                    ledger.experiment_log.push(outcome_str.clone());
                    ledger.pending_alerts.push(WakeAlert {
                        tick: ctx.tick,
                        actor_id: exp.actor_id,
                        severity: AlertSeverity::Med,
                        tag: "experiment_done".into(),
                        entity_id: Some(exp.region_id),
                        detail: outcome_str.clone(),
                    });
                }
                ctx.bus.emit(
                    ctx.tick,
                    "ecology.v1",
                    EventKind::ExperimentResolved,
                    exp.region_id,
                    vec![exp.actor_id],
                    serde_json::json!({ "actor": exp.actor_id, "result": outcome_str }),
                    ChronicleTier::Minor,
                );
            } else {
                remaining.push(exp);
            }
        }
        self.experiments = remaining;

        // 2. Basin-level hydrological drift (shared aquifer depletion!)
        let mut basin_avg_water: BTreeMap<u32, (f64, usize)> = BTreeMap::new();
        for &rid in &rids {
            let b = ctx.world.graph.regions[&rid].basin_id;
            let entry = basin_avg_water.entry(b).or_insert((0.0, 0));
            entry.0 += self.regions[&rid].water_table;
            entry.1 += 1;
        }

        // 3. Per-region ecology, storms, spores & pre-collapse sluices
        let conflict_regions: BTreeSet<RegionId> = ctx
            .bus
            .events_of_kind(EventKind::BattleResolved)
            .chain(ctx.bus.events_of_kind(EventKind::CoupLaunched))
            .map(|e| e.primary_entity)
            .collect();
        let mut spore_spreads: Vec<(RegionId, f64)> = Vec::new();
        for &rid in &rids {
            let basin = ctx.world.graph.regions[&rid].basin_id;
            let (bsum, bcnt) = basin_avg_water[&basin];
            let basin_mean = bsum / (bcnt.max(1) as f64);

            let has_active_sluice = ctx.world.graph.regions[&rid].site_ids.iter().any(|sid| {
                ctx.world
                    .graph
                    .sites
                    .get(sid)
                    .map(|s| s.site_kind == SiteKind::Sluice && s.integrity > 0.30)
                    .unwrap_or(false)
            });

            let st = self.regions.get_mut(&rid).unwrap();

            // Seasonal climate forcing (softened dry-season salinization so fertile basins remain oases while arid basins dry out organically)
            match season {
                Season::Dry => {
                    let arid = st.water_table < 0.52;
                    st.water_table = (st.water_table - if arid { 0.0042 } else { 0.0028 }).max(0.12);
                    let dry_sal = if arid { 0.0025 } else { 0.0012 };
                    st.salinity = (st.salinity + dry_sal).min(0.95);
                }
                Season::AlkaliWind => {
                    let wind_sal = if st.water_table < 0.52 { 0.0036 } else { 0.0024 };
                    st.salinity = (st.salinity + wind_sal).min(0.95);
                    if st.storm_ticks == 0 && ctx.rng.gen_bool(0.05) {
                        st.storm_ticks = ctx.rng.gen_range(4..=10);
                        ctx.bus.emit(
                            ctx.tick,
                            "ecology.v1",
                            EventKind::StormFormed,
                            rid,
                            vec![],
                            serde_json::json!({ "duration": st.storm_ticks }),
                            ChronicleTier::Minor,
                        );
                    }
                }
                Season::SporeRains => {
                    st.water_table = (st.water_table + 0.0052).min(0.95);
                    st.salinity = (st.salinity - 0.0044).max(0.05);
                    st.spore_density = (st.spore_density + 0.008).min(0.95);
                }
                Season::StaticCold => {
                    st.water_table = (st.water_table + 0.0010).min(0.95);
                    st.salinity = (st.salinity - 0.0010).max(0.05);
                    st.spore_density = (st.spore_density - 0.006).max(0.05);
                }
            }

            // Shared aquifer pull
            st.water_table = (st.water_table * 0.96 + basin_mean * 0.04).clamp(0.10, 0.95);
            if st.water_table < 0.30 {
                st.salinity = (st.salinity + 0.0025).min(0.95);
                if ctx.tick % 30 == 0 {
                    ctx.bus.emit(
                        ctx.tick,
                        "ecology.v1",
                        EventKind::AquiferShifted,
                        rid,
                        vec![],
                        serde_json::json!({ "basin": basin, "water_table": st.water_table }),
                        ChronicleTier::Notable,
                    );
                }
            }

            let in_glass_storm = st.storm_ticks > 0;
            if st.storm_ticks > 0 {
                st.storm_ticks -= 1;
            }

            // Extreme dry-season salinity collapses fields into a permanent SaltSinkhole
            if season == Season::Dry && st.salinity >= 0.92 {
                let already_scarred = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::SaltSinkhole))
                    .unwrap_or(true);
                if !already_scarred {
                    let rname = ctx
                        .world
                        .graph
                        .regions
                        .get(&rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| rid.to_string());
                    let summary = format!(
                        "Extreme dry-season salinization ({:.2}) opened a permanent salt sinkhole in {}",
                        st.salinity, rname
                    );
                    if let Some(region) = ctx.world.graph.regions.get_mut(&rid) {
                        region.scars.push(WorldScar {
                            kind: WorldScarKind::SaltSinkhole,
                            formed_tick: ctx.tick,
                            summary: summary.clone(),
                        });
                    }
                    ctx.bus.emit(
                        ctx.tick,
                        "ecology.v1",
                        EventKind::WorldScarFormed,
                        rid,
                        vec![],
                        serde_json::json!({
                            "scar": WorldScarKind::SaltSinkhole.as_str(),
                            "summary": summary,
                        }),
                        ChronicleTier::Historic,
                    );
                }
            }

            // Conflict under a silica glass storm vitrifies adjacent approaches permanently
            if in_glass_storm && conflict_regions.contains(&rid) {
                let already_scarred = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::VitrifiedPass))
                    .unwrap_or(true);
                if !already_scarred {
                    let rname = ctx
                        .world
                        .graph
                        .regions
                        .get(&rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| rid.to_string());
                    let summary = format!(
                        "Conflict under silica glass storm fused approaches of {} into a vitrified pass",
                        rname
                    );
                    if let Some(region) = ctx.world.graph.regions.get_mut(&rid) {
                        region.scars.push(WorldScar {
                            kind: WorldScarKind::VitrifiedPass,
                            formed_tick: ctx.tick,
                            summary: summary.clone(),
                        });
                    }
                    ctx.bus.emit(
                        ctx.tick,
                        "ecology.v1",
                        EventKind::WorldScarFormed,
                        rid,
                        vec![],
                        serde_json::json!({
                            "scar": WorldScarKind::VitrifiedPass.as_str(),
                            "summary": summary,
                        }),
                        ChronicleTier::Historic,
                    );
                }
            }

            // Sluice operation vs. hidden tolerance wear
            if has_active_sluice {
                st.water_table = (st.water_table + 0.004).min(0.95);
                st.sluice_stress += 0.004;
                if st.sluice_stress > physics.sluice_stress_threshold {
                    // Sluice wears and can fail!
                    let sids = ctx.world.graph.regions[&rid].site_ids.clone();
                    let mut ruptured_sluices: Vec<(SiteId, String)> = Vec::new();
                    for sid in sids {
                        if let Some(site) = ctx.world.graph.sites.get_mut(&sid) {
                            if site.site_kind == SiteKind::Sluice {
                                site.integrity = (site.integrity - 0.04).max(0.0);
                                if site.integrity <= 0.30 {
                                    let sname = site.name.clone();
                                    push_site_biography(
                                        site,
                                        ctx.tick,
                                        None,
                                        "ruptured",
                                        format!(
                                            "Sluice ruptured under pressure stress ({:.2})",
                                            st.sluice_stress
                                        ),
                                    );
                                    ruptured_sluices.push((sid, sname.clone()));
                                    ctx.bus.emit(
                                        ctx.tick,
                                        "ecology.v1",
                                        EventKind::InfrastructureFailed,
                                        sid,
                                        vec![rid],
                                        serde_json::json!({ "region": rid, "site": sname }),
                                        ChronicleTier::Historic,
                                    );
                                }
                            }
                        }
                    }
                    for (sid, sname) in ruptured_sluices {
                        let already_scarred = ctx
                            .world
                            .graph
                            .regions
                            .get(&rid)
                            .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::CollapsedAquifer))
                            .unwrap_or(true);
                        if !already_scarred {
                            let summary = format!(
                                "Rupture of {} collapsed the underlying aquifer permanently",
                                sname
                            );
                            if let Some(region) = ctx.world.graph.regions.get_mut(&rid) {
                                region.scars.push(WorldScar {
                                    kind: WorldScarKind::CollapsedAquifer,
                                    formed_tick: ctx.tick,
                                    summary: summary.clone(),
                                });
                            }
                            ctx.bus.emit(
                                ctx.tick,
                                "ecology.v1",
                                EventKind::WorldScarFormed,
                                rid,
                                vec![sid],
                                serde_json::json!({
                                    "scar": WorldScarKind::CollapsedAquifer.as_str(),
                                    "summary": summary,
                                }),
                                ChronicleTier::Historic,
                            );
                        }
                    }
                }
            }

            // Enforce permanent WorldScar ecological ceilings
            if let Some(region) = ctx.world.graph.regions.get(&rid) {
                if region.scars.iter().any(|s| s.kind == WorldScarKind::CollapsedAquifer) {
                    st.water_table = st.water_table.min(0.55);
                }
                if region.scars.iter().any(|s| s.kind == WorldScarKind::SaltSinkhole) {
                    st.fertility = st.fertility.min(0.62);
                }
            }

            // Spore cloud drift across routes
            if st.spore_density > 0.68 && ctx.rng.gen_bool(0.06) {
                let nbs = ctx.world.graph.neighbor_regions(rid);
                if !nbs.is_empty() {
                    let target = nbs[ctx.rng.gen_range(0..nbs.len())];
                    spore_spreads.push((target, 0.08));
                    ctx.bus.emit(
                        ctx.tick,
                        "ecology.v1",
                        EventKind::SporeCloudDrifted,
                        target,
                        vec![rid],
                        serde_json::json!({ "from": rid, "to": target }),
                        ChronicleTier::Minor,
                    );
                }
            }

            // Harvest cycle every 10 ticks
            if ctx.tick % 10 == 0 {
                let sal_pen = (st.salinity * physics.salinity_yield_penalty).min(0.80);
                let water_fac = (st.water_table / 0.55).clamp(0.20, 1.15);
                let blight_pen = if st.spore_density > 0.72 { 0.35 } else { 0.0 };
                let yield_ratio = (st.fertility * water_fac * (1.0 - sal_pen) * (1.0 - blight_pen)).clamp(0.10, 1.25);
                st.last_yield_ratio = yield_ratio;

                let food_out = (yield_ratio * 115.0).round() as i64;
                let water_out = (st.water_table * 95.0).round() as i64;
                let spores_out = (st.spore_density * 40.0).round() as i64;
                let salvage_out = 12i64;

                if yield_ratio < 0.44 {
                    ctx.bus.emit(
                        ctx.tick,
                        "ecology.v1",
                        EventKind::HarvestFailed,
                        rid,
                        vec![],
                        serde_json::json!({
                            "food": food_out,
                            "water": water_out,
                            "spores": spores_out,
                            "salvage": salvage_out,
                            "yield_ratio": yield_ratio,
                        }),
                        ChronicleTier::Notable,
                    );
                } else {
                    ctx.bus.emit(
                        ctx.tick,
                        "ecology.v1",
                        EventKind::HarvestProduced,
                        rid,
                        vec![],
                        serde_json::json!({
                            "food": food_out,
                            "water": water_out,
                            "spores": spores_out,
                            "salvage": salvage_out,
                            "yield_ratio": yield_ratio,
                        }),
                        ChronicleTier::Silent,
                    );
                }
            }
        }

        for (target, delta) in spore_spreads {
            if let Some(st) = self.regions.get_mut(&target) {
                st.spore_density = (st.spore_density + delta).min(0.95);
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        for (&rid, st) in &self.regions {
            world.truth.set_hidden(rid, "eco.water_table", FieldValue::Float(st.water_table));
            world.truth.set_hidden(rid, "eco.salinity", FieldValue::Float(st.salinity));
            world.truth.set_hidden(rid, "eco.spore_density", FieldValue::Float(st.spore_density));
            world.truth.set_hidden(rid, "eco.sluice_stress", FieldValue::Float(st.sluice_stress));
            world.truth.set_measured(rid, "eco.yield_ratio", FieldValue::Float(st.last_yield_ratio));

            if st.salinity > 0.45 {
                world.truth.add_symptom(rid, "sym:soil_crust_white");
            }
            if st.water_table < 0.38 {
                world.truth.add_symptom(rid, "sym:water_bitter");
            }
            if st.spore_density > 0.55 {
                world.truth.add_symptom(rid, "sym:spore_amber_haze");
            }
            if st.sluice_stress > 0.55 {
                world.truth.add_symptom(rid, "sym:sluice_groan");
            }
            if st.storm_ticks > 0 {
                world.truth.add_symptom(rid, "sym:glass_storm");
            }
        }

        // Route hazards reflect endpoint storms, vitrified pass scars, and salt/spore terrain
        let routes: Vec<(RouteId, RegionId, RegionId, RouteKind)> = world
            .graph
            .routes
            .values()
            .map(|r| (r.id, r.from_region, r.to_region, r.route_kind))
            .collect();
        for (route_id, a, b, kind) in routes {
            let storm = self.regions.get(&a).map(|s| s.storm_ticks > 0).unwrap_or(false)
                || self.regions.get(&b).map(|s| s.storm_ticks > 0).unwrap_or(false);
            let vitrified = world
                .graph
                .regions
                .get(&a)
                .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::VitrifiedPass))
                .unwrap_or(false)
                || world
                    .graph
                    .regions
                    .get(&b)
                    .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::VitrifiedPass))
                    .unwrap_or(false);
            let base: f64 = match kind {
                RouteKind::Pass => 0.25,
                RouteKind::SaltFlat | RouteKind::SporeTrail => 0.20,
                RouteKind::Road => 0.10,
                RouteKind::Canal => 0.08,
            };
            let mut hazard = base;
            if storm {
                hazard += 0.45;
            }
            if vitrified {
                hazard += 0.10;
            }
            let hazard = hazard.min(0.95);
            world.truth.set_measured(route_id, "route_hazard", FieldValue::Float(hazard));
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

fn apply_treatment_effect(st: &mut RegionEcoState, action: &str, physics: &WorldPhysicsProfile) {
    if action.eq_ignore_ascii_case(&physics.alkali_remedy) {
        st.salinity = (st.salinity - 0.16).max(0.05);
        st.fertility = (st.fertility + 0.06).min(1.0);
    } else if action.eq_ignore_ascii_case(&physics.alkali_aggravant) {
        st.salinity = (st.salinity + 0.14).min(0.95);
    } else if action.eq_ignore_ascii_case(&physics.spore_stabilizer) {
        st.spore_density = (st.spore_density - 0.14).max(0.10);
        st.fertility = (st.fertility + 0.04).min(1.0);
    } else if action.eq_ignore_ascii_case(&physics.spore_blight_trigger) {
        st.spore_density = (st.spore_density + 0.18).min(0.95);
    } else {
        // Unrelated trial produces minor neutral variance
        st.fertility = (st.fertility - 0.01).max(0.20);
    }
}

fn push_site_biography(
    site: &mut Site,
    tick: u64,
    actor: Option<ActorId>,
    action: &str,
    detail: String,
) {
    site.biography.push(ProvenanceEvent {
        tick,
        actor,
        action: action.to_string(),
        detail,
    });
    if site.biography.len() > 12 {
        let excess = site.biography.len() - 12;
        site.biography.drain(0..excess);
    }
}
