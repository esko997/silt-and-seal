use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::BTreeMap;

fn carry_kind_for_item(item: &str) -> CarryKind {
    match item {
        "grain" | "livestock" => CarryKind::Grain,
        "bread" | "trade_goods" => CarryKind::Bread,
        "clean_water" | "crude_oil" => CarryKind::WaterJar,
        "herbal_tonic" | "herbs" => CarryKind::Herbs,
        "scrolls" => CarryKind::Spores,
        _ => CarryKind::Stone,
    }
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

        // 2. Workplace Production, Local Supply Chains, Learning-by-Doing & Apprenticeship (every 12 ticks)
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

            // Two passes: pass 0 = raw extractors/producers, pass 1 = processors consuming local outputs
            let wp_count = ctx.world.workplaces.len();
            for pass in 0..2u8 {
                for widx in 0..wp_count {
                    let has_input = ctx.world.workplaces[widx].input_item.is_some();
                    if (pass == 0 && has_input) || (pass == 1 && !has_input) {
                        continue;
                    }

                    let wp_region = ctx.world.workplaces[widx].region_id;
                    let wp_skill_id = ctx.world.workplaces[widx].primary_skill_id;
                    let primary_apt = ctx
                        .world
                        .skill_registry
                        .get(wp_skill_id)
                        .map(|s| s.primary_aptitude)
                        .unwrap_or(APT_WIT);

                    let mut active_workers: u32 = 0;
                    let mut eff_sum: u32 = 0;
                    let mut has_master = false;
                    for &wid in &ctx.world.workplaces[widx].worker_ids {
                        if let Some(pi) = person_idx_by_id.get(wid as usize).copied().flatten() {
                            let p = &ctx.world.people[pi];
                            let apt_val = p.aptitudes.get(primary_apt) as u32;
                            let sk_val = p.skill_level(wp_skill_id) as u32;
                            eff_sum += (apt_val + sk_val).max(20);
                            if sk_val >= 70 {
                                has_master = true;
                            }
                            active_workers += 1;
                        }
                    }

                    if active_workers == 0 {
                        ctx.world.workplaces[widx].output_per_shift = 0;
                        continue;
                    }

                    let desired = (eff_sum / 45).clamp(1, 24);
                    let input_need_opt = ctx.world.workplaces[widx].input_item.clone();

                    let produced = if let Some(need_item) = input_need_opt {
                        // Replenish input_stock from same-region producers matching `need_item`
                        let cur_in = ctx.world.workplaces[widx].input_stock;
                        let target_in = (desired * 2).min(80);
                        let mut pulled: u32 = 0;
                        let mut has_matching_producer = false;
                        if cur_in < target_in {
                            let mut still_needed = target_in - cur_in;
                            for pidx in 0..wp_count {
                                if pidx == widx || still_needed == 0 {
                                    continue;
                                }
                                let prod = &mut ctx.world.workplaces[pidx];
                                if prod.region_id == wp_region && prod.output_item == need_item {
                                    has_matching_producer = true;
                                    if prod.output_stock > 0 {
                                        let take = prod.output_stock.min(still_needed);
                                        prod.output_stock -= take;
                                        pulled += take;
                                        still_needed -= take;
                                    }
                                }
                            }
                        } else {
                            has_matching_producer = ctx.world.workplaces.iter().any(|prod| {
                                prod.region_id == wp_region && prod.output_item == need_item
                            });
                        }

                        // Local natural gathering fallback for non-manufactured local inputs
                        // (riverbank clay, wild herbs, or stray timber when no Sawmill exists)
                        if cur_in + pulled < desired {
                            let gathered = match need_item.as_str() {
                                "clay" | "herbs" => desired.min(4),
                                "timber" if !has_matching_producer => 2,
                                _ => 0,
                            };
                            pulled += gathered;
                        }

                        let wp = &mut ctx.world.workplaces[widx];
                        wp.input_stock = wp.input_stock.saturating_add(pulled).min(80);
                        let made = desired.min(wp.input_stock);
                        wp.input_stock -= made;
                        made
                    } else {
                        desired
                    };

                    {
                        let wp = &mut ctx.world.workplaces[widx];
                        wp.output_per_shift = produced;
                        wp.output_stock = wp.output_stock.saturating_add(produced).min(200);
                        wp.total_produced = wp.total_produced.saturating_add(produced as u64);
                        if produced > 0 {
                            let msg = format!(
                                "t{tick}: {active_workers} workers produced {produced} {}",
                                wp.output_item
                            );
                            push_workplace_log(wp, msg);
                        }
                    }

                    // Learning-by-doing (+1 skill, +2 with a Master >= 70 present) & dynamic title update
                    let worker_snapshot = ctx.world.workplaces[widx].worker_ids.clone();
                    for wid in worker_snapshot {
                        if let Some(pi) = person_idx_by_id.get(wid as usize).copied().flatten() {
                            let p = &mut ctx.world.people[pi];
                            let cur_lvl = p.skill_level(wp_skill_id);
                            let gain: u8 = if has_master && cur_lvl < 70 { 2 } else { 1 };
                            p.bump_skill(wp_skill_id, gain);
                            refresh_person_emergent_title(
                                p,
                                Some(wp_skill_id),
                                &ctx.world.skill_registry,
                            );
                        }
                    }
                }
            }
        }

        // 3. Dynamic Wage Re-Allocation / Emergent Specialization (every 24 ticks)
        if tick > 0 && tick % 24 == 0 {
            let mut outbreak_by_region: BTreeMap<RegionId, u32> = BTreeMap::new();
            for p in &ctx.world.people {
                if p.alive && p.infection_stage == InfectionStage::Symptomatic {
                    *outbreak_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }

            // Update wage offers dynamically & apply gentle town consumption
            for wp in &mut ctx.world.workplaces {
                if matches!(
                    wp.output_item.as_str(),
                    "bread" | "clean_water" | "herbal_tonic" | "trade_goods" | "tools"
                ) && wp.output_stock > 20
                {
                    wp.output_stock = wp.output_stock.saturating_sub(2);
                }

                let sick_cnt = outbreak_by_region.get(&wp.region_id).copied().unwrap_or(0);
                if wp.kind == WorkplaceKind::Apothecary && sick_cnt > 0 {
                    wp.wage_offer = wp.wage_offer.saturating_add(8).min(45);
                } else if wp.output_stock < 8 || wp.worker_ids.is_empty() {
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
                    (cwp.wage_offer as u64) * (apt + sk + 20)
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
                    let sc = (wp.wage_offer as u64) * (apt + sk + 20);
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
