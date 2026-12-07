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
    "#e59f4b", // ochre
    "#63bdb3", // alkali teal
    "#96bd70", // spore olive
    "#d47a94", // rose-clay
    "#86a8e8", // slate blue
    "#d6b85a", // brass
    "#c97f55", // terracotta
    "#9f8cd6", // dusk violet
];

const FACTION_BG: &[&str] = &[
    "#23190f",
    "#112120",
    "#182113",
    "#24151a",
    "#141a26",
    "#221d10",
    "#241711",
    "#1a1624",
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
                fg: "#4a4238".into(),
                bg: "#100e0c".into(),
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
    let pad_x = 8.0;
    let pad_y = 4.0;
    let usable_w = (w as f64 - pad_x * 2.0).max(1.0);
    let usable_h = (h as f64 - pad_y * 2.0).max(1.0);

    let mut reg_grid_pos: BTreeMap<RegionId, (usize, usize)> = BTreeMap::new();
    for (&rid, r) in &world.graph.regions {
        let gx = (pad_x + ((r.coords.0 - min_x) as f64 / span_x) * usable_w).round() as usize;
        let gy = (pad_y + ((r.coords.1 - min_y) as f64 / span_y) * usable_h).round() as usize;
        reg_grid_pos.insert(rid, (gx.min(w - 2).max(1), gy.min(h - 2).max(1)));
    }

    // 1. Voronoi territory ownership with subtle deterministic edge jitter
    let mut owner_grid: Vec<Vec<Option<RegionId>>> = vec![vec![None; w]; h];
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
                let jitter = (cell_hash(x, y, rid.0 ^ world.seed) % 100) as f64 * 0.012;
                let d = (dx * dx + dy * dy).sqrt() + jitter;
                if d < best_d {
                    best_d = d;
                    best_r = Some(rid);
                }
            }
            if best_d < 13.5 {
                owner_grid[y][x] = best_r;
            }
        }
    }

    // 2. Fill each cell with terrain/ecology/lens glyphs and faction borders
    for y in 0..h {
        for x in 0..w {
            let Some(rid) = owner_grid[y][x] else {
                // Outer desert wasteland margin
                let ch = if cell_hash(x, y, 7) % 17 == 0 { '.' } else { ' ' };
                rows[y][x] = AsciiCell {
                    ch,
                    fg: "#2a251f".into(),
                    bg: "#0e0c0a".into(),
                    region_id: None,
                    entity_id: None,
                };
                continue;
            };

            let ctrl = world.graph.region_controller.get(&rid).copied().flatten();
            let is_border = [(1isize, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    return true;
                }
                owner_grid[ny as usize][nx as usize] != Some(rid)
            });

            let tdata = world.truth.entities.get(&rid);
            let sal = tdata.and_then(|t| t.hidden.get("eco.salinity")).and_then(|v| v.as_f64()).unwrap_or(0.25);
            let wt = tdata.and_then(|t| t.hidden.get("eco.water_table")).and_then(|v| v.as_f64()).unwrap_or(0.50);
            let sp = tdata.and_then(|t| t.hidden.get("eco.spore_density")).and_then(|v| v.as_f64()).unwrap_or(0.20);
            let unr = tdata.and_then(|t| t.measured.get("unrest")).and_then(|v| v.as_f64()).unwrap_or(0.10);
            let storm = tdata.map(|t| t.symptoms.contains("sym:glass_storm")).unwrap_or(false);

            let (mut fg, mut bg) = match ctrl.and_then(|a| actor_idx.get(&a).copied()) {
                Some(idx) => (
                    FACTION_FG[idx % FACTION_FG.len()].to_string(),
                    FACTION_BG[idx % FACTION_BG.len()].to_string(),
                ),
                None => ("#786e60".to_string(), "#161411".to_string()),
            };

            // Lens-specific tinting
            match lens {
                "salinity" => {
                    bg = if sal > 0.55 { "#3b3524".into() } else if sal > 0.38 { "#2b2518".into() } else { "#142019".into() };
                    fg = if sal > 0.55 { "#efe0b4".into() } else if sal > 0.38 { "#c7ad6d".into() } else { "#6aa37b".into() };
                }
                "water" => {
                    bg = if wt > 0.55 { "#102829".into() } else if wt > 0.35 { "#1d2219".into() } else { "#2c1811".into() };
                    fg = if wt > 0.55 { "#62cfc7".into() } else if wt > 0.35 { "#9eb37c".into() } else { "#d47348".into() };
                }
                "unrest" => {
                    bg = if unr > 0.60 { "#341414".into() } else if unr > 0.35 { "#2c2112".into() } else { "#142118".into() };
                    fg = if unr > 0.60 { "#f0625d".into() } else if unr > 0.35 { "#e6b44c".into() } else { "#77ad7e".into() };
                }
                "market" => {
                    let fp = region_food_prices.get(&rid).copied().unwrap_or(1.0);
                    if fp > 2.2 {
                        bg = "#3b1312".into();
                        fg = "#ff6b66".into();
                    } else if fp >= 1.3 {
                        bg = "#2d2412".into();
                        fg = "#ebc059".into();
                    } else {
                        bg = "#142419".into();
                        fg = "#74c98b".into();
                    }
                }
                "creed" => {
                    let (dom, _) = region_creeds
                        .get(&rid)
                        .map(|(d, m)| (d.as_str(), *m))
                        .unwrap_or(("cistern_orthodox", 0.0));
                    let (_, cfg, cbg) = creed_palette(dom);
                    fg = cfg.into();
                    bg = cbg.into();
                }
                "belief" => {
                    match region_belief_cat.get(&rid) {
                        Some(EpistemicDiffCategory::Deceived) => {
                            bg = "#3b1312".into();
                            fg = "#ff6b66".into();
                        }
                        Some(EpistemicDiffCategory::Stale) => {
                            bg = "#2d2412".into();
                            fg = "#ebc059".into();
                        }
                        Some(EpistemicDiffCategory::Blind) => {
                            bg = "#121110".into();
                            fg = "#4d463e".into();
                        }
                        None => {
                            bg = "#15241b".into();
                            fg = "#7ec495".into();
                        }
                    }
                }
                _ => {}
            }

            let hval = cell_hash(x, y, rid.0 ^ 0xA5A5);
            let roll = (hval % 100) as f64 / 100.0;

            let ch = if is_border {
                // Soft territory border
                let same_ctrl_nb = [(1isize, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dy)| {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        return false;
                    }
                    owner_grid[ny as usize][nx as usize]
                        .and_then(|o| world.graph.region_controller.get(&o).copied().flatten())
                        == ctrl
                });
                if same_ctrl_nb { '·' } else { ':' }
            } else if storm && (hval % 11 == 0) {
                fg = "#ffd56b".into();
                '⚡'
            } else if sal > 0.42 && roll < (sal - 0.32).clamp(0.05, 0.55) {
                if lens == "terrain" {
                    fg = "#d6c89e".into();
                }
                if sal > 0.62 { '▓' } else if sal > 0.50 { '▒' } else { '░' }
            } else if wt > 0.52 && roll > 0.84 {
                if lens == "terrain" {
                    fg = "#58b8b0".into();
                }
                '~'
            } else if sp > 0.45 && (hval % 13 == 0) {
                if lens == "terrain" {
                    fg = "#a3c965".into();
                }
                '*'
            } else {
                match world.graph.regions[&rid].biome_tag.as_str() {
                    "glass_badlands" if hval % 9 == 0 => '^',
                    "spore_fen" if hval % 8 == 0 => '"',
                    "dried_sea" if hval % 10 == 0 => '_',
                    "sluice_valley" if hval % 11 == 0 => ',',
                    _ if hval % 14 == 0 => '.',
                    _ => ' ',
                }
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

    // 3. Rasterize typed Routes between region centers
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
            RouteKind::Canal => ('≈', if hazard > 0.45 { "#e0704a" } else { "#4aa39c" }),
            RouteKind::Pass => ('^', if hazard > 0.45 { "#e0604a" } else { "#9c8d7a" }),
            RouteKind::SaltFlat => ('·', if hazard > 0.45 { "#e0704a" } else { "#b5a688" }),
            RouteKind::SporeTrail => (',', if hazard > 0.45 { "#e0704a" } else { "#7aa158" }),
            RouteKind::Road => ('─', if hazard > 0.45 { "#e0604a" } else { "#9e7b4b" }),
        };
        for (px, py) in bresenham(x0, y0, x1, y1) {
            if (px == x0 && py == y0) || (px == x1 && py == y1) {
                continue;
            }
            if px < w && py < h {
                rows[py][px].ch = rch;
                rows[py][px].fg = rfg.into();
            }
        }
    }

    // 4. Stamp Site landmarks, Region IDs & coup markers around region centers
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
        rows[cy][cx].entity_id = Some(rid.0);

        // Secondary site glyphs immediately around settlement
        let offsets: &[(isize, isize)] = &[(2, 0), (-2, 0), (0, -1), (2, -1)];
        let mut slot = 0usize;
        for &sid in &reg.site_ids {
            let Some(site) = world.graph.sites.get(&sid) else { continue };
            let (gch, gfg) = match site.site_kind {
                SiteKind::Sluice => ('≡', "#63d1c8"),
                SiteKind::Archive => ('▤', "#f2d68a"),
                SiteKind::Ruin => ('Ω', "#b08ad9"),
                SiteKind::Shrine => ('†', "#9fd175"),
                _ => continue,
            };
            if let Some(&(ox, oy)) = offsets.get(slot) {
                slot += 1;
                let nx = (cx as isize + ox).clamp(0, (w - 1) as isize) as usize;
                let ny = (cy as isize + oy).clamp(0, (h - 1) as isize) as usize;
                rows[ny][nx].ch = gch;
                rows[ny][nx].fg = gfg.into();
                rows[ny][nx].entity_id = Some(sid.0);
            }
        }

        // Plotting coup indicator
        let plotting = world
            .graph
            .office_assignment
            .get(&(rid, OfficeKind::Governor))
            .and_then(|cid| world.graph.characters.get(cid))
            .map(|c| c.plotting_coup)
            .unwrap_or(false);
        if plotting && cx >= 1 && cy >= 1 {
            rows[cy - 1][cx - 1].ch = '✦';
            rows[cy - 1][cx - 1].fg = "#ff4d4d".into();
        }

        // Crisp short label directly below settlement (lens-aware for `market` and `creed`)
        let (label, label_fg): (String, &str) = match lens {
            "market" => {
                let fp = region_food_prices.get(&rid).copied().unwrap_or(1.0);
                let short_name: String = reg
                    .name
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(4)
                    .collect();
                let lfg = if fp > 2.2 {
                    "#ff8c87"
                } else if fp >= 1.3 {
                    "#ffd56b"
                } else {
                    "#a8ebb8"
                };
                (format!("e{}:{short_name}${fp:.1}", rid.0), lfg)
            }
            "creed" => {
                let (dom, min_sh) = region_creeds
                    .get(&rid)
                    .map(|(d, m)| (d.as_str(), *m))
                    .unwrap_or(("cistern_orthodox", 0.0));
                let (ctag, cfg, _) = creed_palette(dom);
                let short_name: String = reg
                    .name
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(4)
                    .collect();
                let star = if min_sh > 0.20 { "*" } else { "" };
                (format!("e{}:{short_name}[{ctag}{star}]", rid.0), cfg)
            }
            _ => {
                let short_name: String = reg
                    .name
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(6)
                    .collect();
                (format!("e{}:{short_name}", rid.0), "#f0e6d2")
            }
        };
        if cy + 1 < h {
            let label_len = label.chars().count();
            let start_x = cx.saturating_sub(label_len / 2);
            for (i, ch) in label.chars().enumerate() {
                let lx = start_x + i;
                if lx < w {
                    rows[cy + 1][lx].ch = ch;
                    rows[cy + 1][lx].fg = label_fg.into();
                    rows[cy + 1][lx].region_id = Some(rid.0);
                }
            }
        }
    }

    // 5. Stamp Moving Entities (Caravans ♦, Armies ⚔, Couriers ✉, Refugees ☻)
    for car in world.graph.caravans.values().filter(|c| c.active) {
        if let Some((ex, ey)) = entity_grid_pos(&car.location, &reg_grid_pos) {
            let y = ey.saturating_sub(1);
            rows[y][ex].ch = '♦';
            rows[y][ex].fg = "#f2c64d".into();
            rows[y][ex].entity_id = Some(car.id.0);
        }
    }
    for army in world.graph.armies.values().filter(|a| a.active) {
        if let Some((ex, ey)) = entity_grid_pos(&army.location, &reg_grid_pos) {
            let x = ex.saturating_sub(1);
            rows[ey][x].ch = '⚔';
            rows[ey][x].fg = "#8cb8ff".into();
            rows[ey][x].entity_id = Some(army.id.0);
        }
    }
    for co in world.graph.couriers.values().filter(|c| c.active) {
        if let Some((ex, ey)) = entity_grid_pos(&co.location, &reg_grid_pos) {
            let x = (ex + 1).min(w - 1);
            rows[ey][x].ch = '✉';
            rows[ey][x].fg = if co.is_bureaucratic { "#e59f4b".into() } else { "#ff5959".into() };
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
            rows[ry][rx].fg = "#ff9e3d".into();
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
