use crate::graph::EntityLocation;
use crate::truth::compute_epistemic_diff;
use crate::world::WorldState;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsciiCell {
    pub ch: char,
    pub fg: String,
    pub bg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsciiMapGrid {
    pub width: usize,
    pub height: usize,
    pub tick: u64,
    pub lens: String,
    pub rows: Vec<Vec<AsciiCell>>,
}

const FACTION_FG: &[&str] = &[
    "#e09a3e", // ochre
    "#52b2a5", // oxidized copper
    "#8ec06c", // spore moss
    "#d97892", // rose-clay
    "#7ca4eb", // slate blue
    "#e0c056", // brass
    "#d47d4e", // terracotta
    "#a28ede", // dusk violet
];

const FACTION_BG: &[&str] = &[
    "#17120b",
    "#0c1616",
    "#10170d",
    "#190f13",
    "#0e131c",
    "#16130b",
    "#18110c",
    "#120f1a",
];

/// Shared Dwarf Fortress / Caves of Qud monospace world renderer.
/// Powers both the clickable Web Spectator canvas and the Ratatui `silt-tui` map.
pub fn render_ascii_world(
    world: &WorldState,
    width: usize,
    height: usize,
    lens: &str,
    belief_actor: Option<ActorId>,
) -> AsciiMapGrid {
    let w = width.clamp(48, 128);
    let h = height.clamp(20, 56);

    let mut rows = vec![
        vec![
            AsciiCell {
                ch: ' ',
                fg: "#2a251f".into(),
                bg: "#0b0a08".into(),
                region_id: None,
                entity_id: None,
            };
            w
        ];
        h
    ];

    if world.graph.regions.is_empty() {
        return AsciiMapGrid {
            width: w,
            height: h,
            tick: world.tick,
            lens: lens.to_string(),
            rows,
        };
    }

    // Actor color lookup
    let actor_idx: BTreeMap<ActorId, usize> = world
        .graph
        .actors
        .keys()
        .enumerate()
        .map(|(i, &id)| (id, i))
        .collect();

    // Optional Truth-vs-Belief diff per region for `belief` lens
    let mut region_belief_cat: BTreeMap<RegionId, EpistemicDiffCategory> = BTreeMap::new();
    if let Some(aid) = belief_actor {
        if let Some(ledger) = world.ledgers.get(&aid) {
            let diff = compute_epistemic_diff(world.tick, aid, &world.graph, &world.truth, ledger);
            let mut per_reg: BTreeMap<RegionId, Vec<EpistemicDiffCategory>> = BTreeMap::new();
            for item in diff.discrepancies {
                if item.entity_kind == EntityKind::Region {
                    per_reg.entry(item.entity_id).or_default().push(item.category);
                }
            }
            for (rid, cats) in per_reg {
                let chosen = if cats.contains(&EpistemicDiffCategory::Deceived) {
                    EpistemicDiffCategory::Deceived
                } else if cats.contains(&EpistemicDiffCategory::Stale) {
                    EpistemicDiffCategory::Stale
                } else {
                    EpistemicDiffCategory::Blind
                };
                region_belief_cat.insert(rid, chosen);
            }
        }
    }

    // Precompute street food price & dominant creed per region for `market` & `creed` lenses
    let region_food_prices: BTreeMap<RegionId, f64> = world
        .graph
        .regions
        .keys()
        .map(|&rid| (rid, region_street_food_price(world, rid)))
        .collect();
    let region_creeds: BTreeMap<RegionId, (String, f64)> = world
        .graph
        .regions
        .keys()
        .map(|&rid| (rid, region_creed_summary(world, rid)))
        .collect();

    // Map region world coords onto grid coordinates with comfortable margin
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for r in world.graph.regions.values() {
        min_x = min_x.min(r.coords.0);
        max_x = max_x.max(r.coords.0);
        min_y = min_y.min(r.coords.1);
        max_y = max_y.max(r.coords.1);
    }
    let span_x = (max_x - min_x).max(1) as f64;
    let span_y = (max_y - min_y).max(1) as f64;
    let pad_x = 9.0;
    let pad_y = 4.0;
    let usable_w = (w as f64 - pad_x * 2.0).max(1.0);
    let usable_h = (h as f64 - pad_y * 2.0).max(1.0);

    let mut reg_grid_pos: BTreeMap<RegionId, (usize, usize)> = BTreeMap::new();
    for (&rid, r) in &world.graph.regions {
        let gx = (pad_x + ((r.coords.0 - min_x) as f64 / span_x) * usable_w).round() as usize;
        let gy = (pad_y + ((r.coords.1 - min_y) as f64 / span_y) * usable_h).round() as usize;
        reg_grid_pos.insert(rid, (gx.min(w - 2).max(1), gy.min(h - 3).max(1)));
    }

    // 1. Voronoi territory ownership with subtle deterministic edge jitter
    let mut owner_grid: Vec<Vec<Option<RegionId>>> = vec![vec![None; w]; h];
    let mut ctrl_grid: Vec<Vec<Option<ActorId>>> = vec![vec![None; w]; h];
    let reg_list: Vec<(RegionId, f64, f64)> = reg_grid_pos
        .iter()
        .map(|(&rid, &(gx, gy))| (rid, gx as f64, gy as f64))
        .collect();

    for y in 0..h {
        for x in 0..w {
            let mut best_r = None;
            let mut best_d = f64::MAX;
            for &(rid, rx, ry) in &reg_list {
                // Aspect ratio correction (monospace cells are ~2x taller than wide)
                let dx = (x as f64 - rx) * 0.52;
                let dy = y as f64 - ry;
                let jitter = (cell_hash(x, y, rid.0 ^ world.seed) % 100) as f64 * 0.010;
                let d = (dx * dx + dy * dy).sqrt() + jitter;
                if d < best_d {
                    best_d = d;
                    best_r = Some(rid);
                }
            }
            if best_d < 13.5 {
                owner_grid[y][x] = best_r;
                if let Some(rid) = best_r {
                    ctrl_grid[y][x] = world.graph.region_controller.get(&rid).copied().flatten();
                }
            }
        }
    }

    // Precompute faction frontier edge mask so box-drawing borders (`─│┌┐└┘`) connect cleanly
    let mut faction_edge: Vec<Vec<bool>> = vec![vec![false; w]; h];
    let mut region_edge: Vec<Vec<bool>> = vec![vec![false; w]; h];
    for y in 0..h {
        for x in 0..w {
            let Some(rid) = owner_grid[y][x] else { continue };
            let ctrl = ctrl_grid[y][x];
            for &(dx, dy) in &[(1isize, 0), (-1, 0), (0, 1), (0, -1)] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    faction_edge[y][x] = true;
                    region_edge[y][x] = true;
                } else {
                    let n_rid = owner_grid[ny as usize][nx as usize];
                    if n_rid != Some(rid) {
                        region_edge[y][x] = true;
                    }
                    if n_rid.is_none() || ctrl_grid[ny as usize][nx as usize] != ctrl {
                        faction_edge[y][x] = true;
                    }
                }
            }
        }
    }

    // 2. Fill each cell with calm dark terrain stippling, lens tints & crisp territory borders
    for y in 0..h {
        for x in 0..w {
            let Some(rid) = owner_grid[y][x] else {
                // Outer desert wasteland margin (very quiet)
                let ch = if cell_hash(x, y, 7) % 23 == 0 { '.' } else { ' ' };
                rows[y][x] = AsciiCell {
                    ch,
                    fg: "#201d18".into(),
                    bg: "#0b0a08".into(),
                    region_id: None,
                    entity_id: None,
                };
                continue;
            };

            let ctrl = ctrl_grid[y][x];
            let tdata = world.truth.entities.get(&rid);
            let sal = tdata.and_then(|t| t.hidden.get("eco.salinity")).and_then(|v| v.as_f64()).unwrap_or(0.25);
            let wt = tdata.and_then(|t| t.hidden.get("eco.water_table")).and_then(|v| v.as_f64()).unwrap_or(0.50);
            let sp = tdata.and_then(|t| t.hidden.get("eco.spore_density")).and_then(|v| v.as_f64()).unwrap_or(0.20);
            let unr = tdata.and_then(|t| t.measured.get("unrest")).and_then(|v| v.as_f64()).unwrap_or(0.10);
            let storm = tdata.map(|t| t.symptoms.contains("sym:glass_storm")).unwrap_or(false);

            let (faction_fg, faction_bg) = match ctrl.and_then(|a| actor_idx.get(&a).copied()) {
                Some(idx) => (
                    FACTION_FG[idx % FACTION_FG.len()],
                    FACTION_BG[idx % FACTION_BG.len()],
                ),
                None => ("#696053", "#12100d"),
            };

            let mut bg = faction_bg.to_string();
            let mut fg = "#2e2922".to_string();
            let mut border_fg = faction_fg.to_string();

            // Lens-specific tinting (kept deep so labels, borders & pieces read crisply)
            match lens {
                "salinity" => {
                    bg = if sal > 0.55 { "#2b2517".into() } else if sal > 0.38 { "#201b12".into() } else { "#0f1913".into() };
                    fg = if sal > 0.55 { "#8a7c58".into() } else if sal > 0.38 { "#66593d".into() } else { "#355440".into() };
                    border_fg = if sal > 0.55 { "#e8d29b".into() } else if sal > 0.38 { "#bda362".into() } else { "#5f9970".into() };
                }
                "water" => {
                    bg = if wt > 0.55 { "#0d2122".into() } else if wt > 0.35 { "#161b14".into() } else { "#24130d".into() };
                    fg = if wt > 0.55 { "#397a75".into() } else if wt > 0.35 { "#4f5e41".into() } else { "#7a412a".into() };
                    border_fg = if wt > 0.55 { "#52b2a5".into() } else if wt > 0.35 { "#8ea66e".into() } else { "#d47348".into() };
                }
                "unrest" => {
                    bg = if unr > 0.60 { "#2b1010".into() } else if unr > 0.35 { "#241b0f".into() } else { "#0f1a13".into() };
                    fg = if unr > 0.60 { "#8c3b38".into() } else if unr > 0.35 { "#785d29".into() } else { "#38573d".into() };
                    border_fg = if unr > 0.60 { "#e2584f".into() } else if unr > 0.35 { "#f0c451".into() } else { "#6fa676".into() };
                }
                "market" => {
                    let fp = region_food_prices.get(&rid).copied().unwrap_or(1.0);
                    if fp > 2.2 {
                        bg = "#2c0f0e".into();
                        fg = "#873836".into();
                        border_fg = "#e2584f".into();
                    } else if fp >= 1.3 {
                        bg = "#241c0e".into();
                        fg = "#7d642e".into();
                        border_fg = "#f0c451".into();
                    } else {
                        bg = "#0f1c14".into();
                        fg = "#3a6948".into();
                        border_fg = "#8ec06c".into();
                    }
                }
                "creed" => {
                    let (dom, _) = region_creeds
                        .get(&rid)
                        .map(|(d, m)| (d.as_str(), *m))
                        .unwrap_or(("cistern_orthodox", 0.0));
                    let (_, cfg, cbg) = creed_palette(dom);
                    border_fg = cfg.into();
                    bg = cbg.into();
                    fg = "#3a3530".into();
                }
                "belief" => {
                    match region_belief_cat.get(&rid) {
                        Some(EpistemicDiffCategory::Deceived) => {
                            bg = "#2c0f0e".into();
                            fg = "#873836".into();
                            border_fg = "#ff6b66".into();
                        }
                        Some(EpistemicDiffCategory::Stale) => {
                            bg = "#241c0e".into();
                            fg = "#7d642e".into();
                            border_fg = "#f0c451".into();
                        }
                        Some(EpistemicDiffCategory::Blind) => {
                            bg = "#0e0d0c".into();
                            fg = "#2b2722".into();
                            border_fg = "#4d463e".into();
                        }
                        None => {
                            bg = "#101c15".into();
                            fg = "#385e46".into();
                            border_fg = "#8ec06c".into();
                        }
                    }
                }
                _ => {}
            }

            let hval = cell_hash(x, y, rid.0 ^ 0xA5A5);
            let roll = (hval % 100) as f64 / 100.0;

            let ch = if faction_edge[y][x] {
                // Crisp connected box-drawing frontier border in faction-tinted ink
                let same_fe = |nx: isize, ny: isize| -> bool {
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        return false;
                    }
                    let (ux, uy) = (nx as usize, ny as usize);
                    faction_edge[uy][ux] && ctrl_grid[uy][ux] == ctrl
                };
                let u = same_fe(x as isize, y as isize - 1);
                let d = same_fe(x as isize, y as isize + 1);
                let l = same_fe(x as isize - 1, y as isize);
                let r = same_fe(x as isize + 1, y as isize);
                fg = border_fg;
                match (u, d, l, r) {
                    (true, true, true, true) => '┼',
                    (false, true, false, true) => '┌',
                    (false, true, true, false) => '┐',
                    (true, false, false, true) => '└',
                    (true, false, true, false) => '┘',
                    (true, true, false, true) => '├',
                    (true, true, true, false) => '┤',
                    (false, true, true, true) => '┬',
                    (true, false, true, true) => '┴',
                    (true, _, false, false) | (_, true, false, false) => '│',
                    (false, false, true, _) | (false, false, _, true) => '─',
                    _ => '·',
                }
            } else if region_edge[y][x] {
                // Subtle internal province border between regions of the same faction
                fg = "#3d352a".into();
                '·'
            } else if storm && (hval % 11 == 0) {
                fg = "#ffe066".into();
                bg = "#1e170b".into();
                '⚡'
            } else if sal > 0.44 && roll < (sal - 0.36).clamp(0.04, 0.42) {
                if lens == "terrain" {
                    fg = if sal > 0.62 {
                        "#b8a576".into()
                    } else if sal > 0.52 {
                        "#8c7d5c".into()
                    } else {
                        "#5e5440".into()
                    };
                }
                if sal > 0.62 { '▓' } else if sal > 0.50 { '▒' } else { '░' }
            } else if wt > 0.54 && roll > 0.87 {
                if lens == "terrain" {
                    fg = "#356e6a".into();
                }
                '~'
            } else if sp > 0.48 && (hval % 15 == 0) {
                if lens == "terrain" {
                    fg = "#59753d".into();
                }
                '*'
            } else {
                // Calm, low-contrast biome stippling so borders, labels & pieces pop
                let (bch, bfg) = match world.graph.regions[&rid].biome_tag.as_str() {
                    "glass_badlands" if hval % 11 == 0 => ('^', "#2e2620"),
                    "spore_fen" if hval % 10 == 0 => ('"', "#283028"),
                    "dried_sea" if hval % 12 == 0 => ('_', "#2e2922"),
                    "sluice_valley" if hval % 13 == 0 => (',', "#252e2c"),
                    _ if hval % 18 == 0 => ('.', "#2b2620"),
                    _ => (' ', "#2b2620"),
                };
                if lens == "terrain" {
                    fg = bfg.into();
                }
                bch
            };

            rows[y][x] = AsciiCell {
                ch,
                fg,
                bg,
                region_id: Some(rid.0),
                entity_id: None,
            };
        }
    }

    // 3. Rasterize typed Routes between region centers (quiet when safe, vivid when hazardous)
    for route in world.graph.routes.values() {
        let (Some(&(x0, y0)), Some(&(x1, y1))) = (
            reg_grid_pos.get(&route.from_region),
            reg_grid_pos.get(&route.to_region),
        ) else {
            continue;
        };
        let hazard = world
            .truth
            .get_measured(route.id, "route_hazard")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.10);
        let (rch, rfg) = match route.route_kind {
            RouteKind::Canal => ('≈', if hazard > 0.45 { "#e2584f" } else { "#346e69" }),
            RouteKind::Pass => ('^', if hazard > 0.45 { "#e2584f" } else { "#5e5448" }),
            RouteKind::SaltFlat => ('·', if hazard > 0.45 { "#e2584f" } else { "#6b614e" }),
            RouteKind::SporeTrail => (',', if hazard > 0.45 { "#e2584f" } else { "#4a6636" }),
            RouteKind::Road => ('─', if hazard > 0.45 { "#e2584f" } else { "#5c4a33" }),
        };
        for (px, py) in bresenham(x0, y0, x1, y1) {
            if (px == x0 && py == y0) || (px == x1 && py == y1) {
                continue;
            }
            if px < w && py < h {
                // Keep crisp faction frontier corners intact; stamp route on interior/crossing
                rows[py][px].ch = rch;
                rows[py][px].fg = rfg.into();
            }
        }
    }

    // 4. Stamp Site landmarks, Clean Human Region Labels & Coup Markers around region centers
    for (&rid, &(cx, cy)) in &reg_grid_pos {
        let reg = &world.graph.regions[&rid];
        let ctrl = world.graph.region_controller.get(&rid).copied().flatten();
        let accent = ctrl
            .and_then(|a| actor_idx.get(&a).copied())
            .map(|i| FACTION_FG[i % FACTION_FG.len()])
            .unwrap_or("#d4c8b2");

        // Primary settlement hub
        rows[cy][cx].ch = '⌂';
        rows[cy][cx].fg = accent.into();
        rows[cy][cx].bg = "#120f0c".into();
        rows[cy][cx].entity_id = Some(rid.0);

        // Secondary site glyphs immediately around settlement
        let offsets: &[(isize, isize)] = &[(2, 0), (-2, 0), (0, -1), (2, -1)];
        let mut slot = 0usize;
        for &sid in &reg.site_ids {
            let Some(site) = world.graph.sites.get(&sid) else { continue };
            let (gch, gfg) = match site.site_kind {
                SiteKind::Sluice => ('≡', "#52b2a5"),
                SiteKind::Archive => ('▤', "#f0c451"),
                SiteKind::Ruin => ('Ω', "#b794e6"),
                SiteKind::Shrine => ('†', "#8ec06c"),
                _ => continue,
            };
            if let Some(&(ox, oy)) = offsets.get(slot) {
                slot += 1;
                let nx = (cx as isize + ox).clamp(0, (w - 1) as isize) as usize;
                let ny = (cy as isize + oy).clamp(0, (h - 1) as isize) as usize;
                rows[ny][nx].ch = gch;
                rows[ny][nx].fg = gfg.into();
                rows[ny][nx].bg = "#120f0c".into();
                rows[ny][nx].entity_id = Some(sid.0);
            }
        }

        // Plotting coup indicator (vivid crimson pop)
        let plotting = world
            .graph
            .office_assignment
            .get(&(rid, OfficeKind::Governor))
            .and_then(|cid| world.graph.characters.get(cid))
            .map(|c| c.plotting_coup)
            .unwrap_or(false);
        if plotting && cx >= 1 && cy >= 1 {
            rows[cy - 1][cx - 1].ch = '✦';
            rows[cy - 1][cx - 1].fg = "#ff4540".into();
            rows[cy - 1][cx - 1].bg = "#2b0d0c".into();
        }

        // Clean human region name + 1 crisp overlay indicator directly below settlement
        let tdata = world.truth.entities.get(&rid);
        let unr = tdata
            .and_then(|t| t.measured.get("unrest"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let sal = tdata
            .and_then(|t| t.hidden.get("eco.salinity"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.25);
        let wt = tdata
            .and_then(|t| t.hidden.get("eco.water_table"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.50);
        let food_days = tdata
            .and_then(|t| t.measured.get("reported_food_days"))
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)));

        let clean_name: String = reg.name.trim().chars().take(12).collect();
        let (indicator, ind_fg): (String, &str) = match lens {
            "market" => {
                let fp = region_food_prices.get(&rid).copied().unwrap_or(1.0);
                let fg = if fp > 2.2 {
                    "#ff6b66"
                } else if fp >= 1.3 {
                    "#f0c451"
                } else {
                    "#8ec06c"
                };
                (format!("${fp:.1}"), fg)
            }
            "creed" => {
                let (dom, min_sh) = region_creeds
                    .get(&rid)
                    .map(|(d, m)| (d.as_str(), *m))
                    .unwrap_or(("cistern_orthodox", 0.0));
                let (ctag, cfg, _) = creed_palette(dom);
                let star = if min_sh > 0.20 { "*" } else { "" };
                (format!("[{ctag}]{star}"), cfg)
            }
            "salinity" => {
                let pct = (sal * 100.0).round() as i64;
                let fg = if sal > 0.55 {
                    "#ff827d"
                } else if sal > 0.38 {
                    "#f0c451"
                } else {
                    "#8ec06c"
                };
                (format!("{pct}%"), fg)
            }
            "water" => {
                let pct = (wt * 100.0).round() as i64;
                let fg = if wt <= 0.25 {
                    "#ff6b66"
                } else if wt <= 0.42 {
                    "#f0c451"
                } else {
                    "#52b2a5"
                };
                (format!("{pct}%"), fg)
            }
            "unrest" => {
                if unr > 0.65 {
                    ("UNR!".to_string(), "#ff5a54")
                } else {
                    let pct = (unr * 100.0).round() as i64;
                    let fg = if unr > 0.35 { "#f0c451" } else { "#8ec06c" };
                    (format!("{pct}%"), fg)
                }
            }
            "belief" => match region_belief_cat.get(&rid) {
                Some(EpistemicDiffCategory::Deceived) => ("DEC!".to_string(), "#ff5a54"),
                Some(EpistemicDiffCategory::Stale) => ("STL".to_string(), "#f0c451"),
                Some(EpistemicDiffCategory::Blind) => ("BLD".to_string(), "#786e60"),
                None => ("OK".to_string(), "#8ec06c"),
            },
            _ => {
                if unr > 0.65 {
                    ("UNR!".to_string(), "#ff5a54")
                } else if let Some(fd) = food_days {
                    let fg = if fd < 10 {
                        "#ff5a54"
                    } else if fd < 18 {
                        "#f0c451"
                    } else {
                        "#9a8e79"
                    };
                    (format!("{fd}d"), fg)
                } else {
                    (String::new(), "#9a8e79")
                }
            }
        };

        if cy + 1 < h {
            let name_chars: Vec<char> = clean_name.chars().collect();
            let ind_chars: Vec<char> = indicator.chars().collect();
            let sep_len = if ind_chars.is_empty() { 0 } else { 1 };
            let total_len = name_chars.len() + sep_len + ind_chars.len();
            let max_start = w.saturating_sub(total_len + 1);
            let start_x = cx.saturating_sub(total_len / 2).clamp(1, max_start.max(1));

            let mut cursor = start_x;
            for ch in name_chars {
                if cursor < w && rows[cy + 1][cursor].ch != '⌂' {
                    rows[cy + 1][cursor].ch = ch;
                    rows[cy + 1][cursor].fg = "#efe6d2".into();
                    rows[cy + 1][cursor].bg = "#110f0c".into();
                    rows[cy + 1][cursor].region_id = Some(rid.0);
                }
                cursor += 1;
            }
            if sep_len == 1 {
                if cursor < w && rows[cy + 1][cursor].ch != '⌂' {
                    rows[cy + 1][cursor].ch = ' ';
                    rows[cy + 1][cursor].bg = "#110f0c".into();
                    rows[cy + 1][cursor].region_id = Some(rid.0);
                }
                cursor += 1;
            }
            for ch in ind_chars {
                if cursor < w && rows[cy + 1][cursor].ch != '⌂' {
                    rows[cy + 1][cursor].ch = ch;
                    rows[cy + 1][cursor].fg = ind_fg.into();
                    rows[cy + 1][cursor].bg = "#110f0c".into();
                    rows[cy + 1][cursor].region_id = Some(rid.0);
                }
                cursor += 1;
            }
        }
    }

    // 5. Stamp Moving Entities (Caravans ♦, Armies ⚔, Couriers ✉, Refugees ☻) in crisp high-contrast ink
    for car in world.graph.caravans.values().filter(|c| c.active) {
        if let Some((ex, ey)) = entity_grid_pos(&car.location, &reg_grid_pos) {
            let y = ey.saturating_sub(1);
            rows[y][ex].ch = '♦';
            rows[y][ex].fg = "#ffd44d".into();
            rows[y][ex].bg = "#171209".into();
            rows[y][ex].entity_id = Some(car.id.0);
        }
    }
    for army in world.graph.armies.values().filter(|a| a.active) {
        if let Some((ex, ey)) = entity_grid_pos(&army.location, &reg_grid_pos) {
            let x = ex.saturating_sub(1);
            rows[ey][x].ch = '⚔';
            rows[ey][x].fg = "#7ab8ff".into();
            rows[ey][x].bg = "#0d1521".into();
            rows[ey][x].entity_id = Some(army.id.0);
        }
    }
    for co in world.graph.couriers.values().filter(|c| c.active) {
        if let Some((ex, ey)) = entity_grid_pos(&co.location, &reg_grid_pos) {
            let x = (ex + 1).min(w - 1);
            rows[ey][x].ch = '✉';
            rows[ey][x].fg = if co.is_bureaucratic { "#f0a642".into() } else { "#ff5252".into() };
            rows[ey][x].bg = if co.is_bureaucratic { "#1c130a".into() } else { "#240d0d".into() };
            rows[ey][x].entity_id = Some(co.id.0);
        }
    }
    for rw in world.graph.refugees.values().filter(|r| r.active) {
        if let Some((ex, ey)) = entity_grid_pos(&rw.location, &reg_grid_pos) {
            let (rx, ry) = match rw.location {
                EntityLocation::OnRoute { .. } => (ex, ey),
                _ => ((ex + 1).min(w - 1), ey.saturating_sub(1)),
            };
            rows[ry][rx].ch = '☻';
            rows[ry][rx].fg = "#ff9436".into();
            rows[ry][rx].bg = "#1f1209".into();
            rows[ry][rx].entity_id = Some(rw.id.0);
        }
    }

    AsciiMapGrid {
        width: w,
        height: h,
        tick: world.tick,
        lens: lens.to_string(),
        rows,
    }
}

fn region_street_food_price(world: &WorldState, rid: RegionId) -> f64 {
    if let Some(sid) = world.graph.region_primary_site(rid) {
        if let Some(mkt) = world.markets.get(&sid) {
            if let Some(&p) = mkt.prices.get(&ResourceKind::Food) {
                return p;
            }
        }
    }
    world
        .truth
        .get_measured(rid, "market.food_price")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0)
}

fn region_creed_summary(world: &WorldState, rid: RegionId) -> (String, f64) {
    let mut by_creed: BTreeMap<&str, i64> = BTreeMap::new();
    let mut total: i64 = 0;
    if let Some(reg) = world.graph.regions.get(&rid) {
        for &sid in &reg.site_ids {
            if let Some(cohorts) = world.pops.get(&sid) {
                for c in cohorts {
                    if c.size > 0 {
                        *by_creed.entry(c.creed.as_str()).or_insert(0) += c.size;
                        total += c.size;
                    }
                }
            }
        }
    }
    if total > 0 {
        let (dom, dom_sz) = by_creed
            .into_iter()
            .max_by_key(|&(_, sz)| sz)
            .unwrap_or(("cistern_orthodox", total));
        let minority_share = ((total - dom_sz) as f64 / total as f64).clamp(0.0, 1.0);
        return (dom.to_string(), minority_share);
    }
    let dom = world
        .truth
        .get_measured(rid, "pop.dominant_creed")
        .and_then(|v| v.as_str())
        .unwrap_or("cistern_orthodox")
        .to_string();
    let min_sh = world
        .truth
        .get_measured(rid, "pop.minority_share")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    (dom, min_sh)
}

fn creed_palette(creed: &str) -> (&'static str, &'static str, &'static str) {
    let lower = creed.to_ascii_lowercase();
    if lower.contains("spore") || lower.contains("mystic") {
        ("S", "#d182e8", "#26142c")
    } else if lower.contains("salt") || lower.contains("ascetic") {
        ("A", "#e8bc54", "#2b2211")
    } else if lower.contains("cistern") || lower.contains("orthodox") {
        ("C", "#62c7e6", "#10232b")
    } else {
        ("?", "#b8b0a0", "#1e1c1a")
    }
}

fn entity_grid_pos(
    loc: &EntityLocation,
    reg_pos: &BTreeMap<RegionId, (usize, usize)>,
) -> Option<(usize, usize)> {
    match *loc {
        EntityLocation::AtSite { region_id, .. } | EntityLocation::InRegion { region_id } => {
            reg_pos.get(&region_id).copied()
        }
        EntityLocation::OnRoute { from, to, progress, total, .. } => {
            let &(x0, y0) = reg_pos.get(&from)?;
            let &(x1, y1) = reg_pos.get(&to)?;
            let t = (progress as f64 / total.max(1) as f64).clamp(0.15, 0.85);
            let x = (x0 as f64 + (x1 as f64 - x0 as f64) * t).round() as usize;
            let y = (y0 as f64 + (y1 as f64 - y0 as f64) * t).round() as usize;
            Some((x, y))
        }
    }
}

fn bresenham(x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<(usize, usize)> {
    let mut pts = Vec::new();
    let (mut x, mut y) = (x0 as isize, y0 as isize);
    let (tx, ty) = (x1 as isize, y1 as isize);
    let dx = (tx - x).abs();
    let sx = if x < tx { 1 } else { -1 };
    let dy = -(ty - y).abs();
    let sy = if y < ty { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        pts.push((x as usize, y as usize));
        if x == tx && y == ty {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    pts
}

fn cell_hash(x: usize, y: usize, salt: u64) -> u64 {
    let mut v = ((x as u64) << 32) ^ (y as u64) ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    v ^= v >> 33;
    v = v.wrapping_mul(0xff51afd7ed558ccd);
    v ^= v >> 33;
    v
}

/// Format a numeric time-series into a crisp Unicode sparkline (`▁▂▃▄▅▆▇█`).
pub fn sparkline(values: &[f64]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    if values.is_empty() {
        return String::new();
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (max - min).max(1e-6);
    values
        .iter()
        .map(|&v| {
            let idx = (((v - min) / span) * 7.0).round().clamp(0.0, 7.0) as usize;
            BARS[idx]
        })
        .collect()
}
