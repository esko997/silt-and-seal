use crate::ascii_map::{AsciiCell, AsciiMapGrid};
use crate::graph::{EntityLocation, OperativeKind};
use crate::truth::compute_epistemic_diff;
use crate::world::WorldState;
use protocol::*;
use std::collections::BTreeMap;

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

const BG_BASE: &str = "#110f0c";
const BG_PANEL: &str = "#171410";
const BG_HEADER: &str = "#1f1912";
const BG_ALERT: &str = "#3a1212";
const BG_STALE: &str = "#332812";
const FG_BORDER: &str = "#4b4135";
const FG_TITLE: &str = "#e59f4b";
const FG_INK: &str = "#eae0cc";
const FG_MUTED: &str = "#8f826e";
const FG_OK: &str = "#7ec495";
const FG_WARN: &str = "#e6b44c";
const FG_CRIT: &str = "#ff5e5e";

struct SiteCanvas {
    w: usize,
    h: usize,
    rows: Vec<Vec<AsciiCell>>,
}

impl SiteCanvas {
    fn new(w: usize, h: usize, rid: Option<u64>) -> Self {
        let rows = vec![
            vec![
                AsciiCell {
                    ch: ' ',
                    fg: FG_INK.into(),
                    bg: BG_BASE.into(),
                    region_id: rid,
                    entity_id: None,
                };
                w
            ];
            h
        ];
        Self { w, h, rows }
    }

    fn put(
        &mut self,
        x: usize,
        y: usize,
        ch: char,
        fg: &str,
        bg: &str,
        rid: Option<u64>,
        eid: Option<u64>,
    ) {
        if x < self.w && y < self.h {
            self.rows[y][x] = AsciiCell {
                ch,
                fg: fg.into(),
                bg: bg.into(),
                region_id: rid,
                entity_id: eid,
            };
        }
    }

    fn write_str(
        &mut self,
        x: usize,
        y: usize,
        text: &str,
        max_w: usize,
        fg: &str,
        bg: &str,
        rid: Option<u64>,
        eid: Option<u64>,
    ) {
        if y >= self.h {
            return;
        }
        for (i, ch) in text.chars().take(max_w).enumerate() {
            let px = x + i;
            if px >= self.w {
                break;
            }
            self.put(px, y, ch, fg, bg, rid, eid);
        }
    }

    fn fill_rect(&mut self, x: usize, y: usize, rw: usize, rh: usize, bg: &str, rid: Option<u64>) {
        for py in y..(y + rh).min(self.h) {
            for px in x..(x + rw).min(self.w) {
                self.put(px, py, ' ', FG_INK, bg, rid, None);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_box(
        &mut self,
        x: usize,
        y: usize,
        bw: usize,
        bh: usize,
        title: &str,
        border_fg: &str,
        title_fg: &str,
        fill_bg: &str,
        rid: Option<u64>,
    ) {
        if bw < 2 || bh < 2 {
            return;
        }
        self.fill_rect(x, y, bw, bh, fill_bg, rid);
        let x1 = x + bw - 1;
        let y1 = y + bh - 1;

        self.put(x, y, '┌', border_fg, fill_bg, rid, None);
        self.put(x1, y, '┐', border_fg, fill_bg, rid, None);
        self.put(x, y1, '└', border_fg, fill_bg, rid, None);
        self.put(x1, y1, '┘', border_fg, fill_bg, rid, None);

        for px in (x + 1)..x1 {
            self.put(px, y, '─', border_fg, fill_bg, rid, None);
            self.put(px, y1, '─', border_fg, fill_bg, rid, None);
        }
        for py in (y + 1)..y1 {
            self.put(x, py, '│', border_fg, fill_bg, rid, None);
            self.put(x1, py, '│', border_fg, fill_bg, rid, None);
        }

        if !title.is_empty() && bw > 4 {
            let label = format!(" {title} ");
            self.write_str(x + 2, y, &label, bw.saturating_sub(4), title_fg, fill_bg, rid, None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bar(
        &mut self,
        x: usize,
        y: usize,
        inner_len: usize,
        frac: f64,
        fill_fg: &str,
        empty_fg: &str,
        bg: &str,
        rid: Option<u64>,
        eid: Option<u64>,
    ) {
        let clamped = frac.clamp(0.0, 1.0);
        let filled = (clamped * inner_len as f64).round() as usize;
        self.put(x, y, '[', FG_MUTED, bg, rid, eid);
        for i in 0..inner_len {
            let (ch, fg) = if i < filled {
                ('█', fill_fg)
            } else {
                ('░', empty_fg)
            };
            self.put(x + 1 + i, y, ch, fg, bg, rid, eid);
        }
        self.put(x + 1 + inner_len, y, ']', FG_MUTED, bg, rid, eid);
    }
}

/// Renders a 72×28 (default) Dwarf Fortress / Caves of Qud local district schematic
/// for a single Region, using the shared `AsciiMapGrid` wire format.
pub fn render_ascii_site(
    world: &WorldState,
    region_id: RegionId,
    width: usize,
    height: usize,
    belief_actor: Option<ActorId>,
) -> AsciiMapGrid {
    let w = width.clamp(64, 120);
    let h = height.clamp(24, 48);

    let Some(reg) = world.graph.regions.get(&region_id) else {
        let mut canvas = SiteCanvas::new(w, h, None);
        canvas.draw_box(0, 0, w, h, "UNKNOWN REGION", FG_CRIT, FG_CRIT, BG_PANEL, None);
        canvas.write_str(
            4,
            h / 2,
            &format!("Region e{} not found in world '{}'", region_id.0, world.world_id),
            w.saturating_sub(8),
            FG_CRIT,
            BG_PANEL,
            None,
            None,
        );
        return AsciiMapGrid {
            width: w,
            height: h,
            tick: world.tick,
            lens: format!("site:e{}", region_id.0),
            rows: canvas.rows,
        };
    };

    let rid_u64 = Some(region_id.0);
    let mut canvas = SiteCanvas::new(w, h, rid_u64);

    // Controller accent color
    let ctrl = world.graph.region_controller.get(&region_id).copied().flatten();
    let actor_idx: BTreeMap<ActorId, usize> = world
        .graph
        .actors
        .keys()
        .enumerate()
        .map(|(i, &id)| (id, i))
        .collect();
    let ctrl_fg = ctrl
        .and_then(|a| actor_idx.get(&a).copied())
        .map(|i| FACTION_FG[i % FACTION_FG.len()])
        .unwrap_or("#d4c8b2");
    let ctrl_name = ctrl
        .and_then(|a| world.graph.actors.get(&a))
        .map(|a| a.name.as_str())
        .unwrap_or("Unclaimed");

    // Optional Truth-vs-Belief diff map for this region
    // field -> (believed_value, is_deceived)
    let mut belief_diffs: BTreeMap<String, (FieldValue, bool)> = BTreeMap::new();
    let mut has_deceived = false;
    if let Some(aid) = belief_actor {
        if let Some(ledger) = world.ledgers.get(&aid) {
            let diff = compute_epistemic_diff(world.tick, aid, &world.graph, &world.truth, ledger);
            for item in diff.discrepancies {
                if item.entity_id == region_id {
                    if let Some(bel) = item.believed {
                        let dec = item.category == EpistemicDiffCategory::Deceived;
                        if dec {
                            has_deceived = true;
                        }
                        belief_diffs.insert(item.field, (bel, dec));
                    }
                }
            }
        }
    }

    let tdata = world.truth.entities.get(&region_id);
    let get_m_f64 = |k: &str, def: f64| {
        tdata
            .and_then(|t| t.measured.get(k))
            .and_then(|v| v.as_f64())
            .unwrap_or(def)
    };
    let get_m_i64 = |k: &str, def: i64| {
        tdata
            .and_then(|t| t.measured.get(k))
            .and_then(|v| v.as_i64())
            .unwrap_or(def)
    };
    let get_h_f64 = |k: &str, def: f64| {
        tdata
            .and_then(|t| t.hidden.get(k))
            .and_then(|v| v.as_f64())
            .unwrap_or(def)
    };

    // =========================================================================
    // 1. HEADER BANNER (rows 0..3, full width)
    // =========================================================================
    canvas.draw_box(0, 0, w, 3, "", ctrl_fg, ctrl_fg, BG_HEADER, rid_u64);
    canvas.put(2, 1, '⌂', ctrl_fg, BG_HEADER, rid_u64, Some(region_id.0));
    let header_left = format!(
        " {} (e{}) │ B{} {} │ {} │ {} t{}",
        reg.name,
        region_id.0,
        reg.basin_id,
        reg.biome_tag,
        ctrl_name,
        season_label(world.season()),
        world.tick
    );
    let lens_badge = belief_actor.map(|aid| {
        let aname = world
            .graph
            .actors
            .get(&aid)
            .map(|a| a.name.split_whitespace().next().unwrap_or("Actor"))
            .unwrap_or("Actor");
        if has_deceived {
            (format!("LIE:{aname}"), FG_CRIT, BG_ALERT)
        } else if !belief_diffs.is_empty() {
            (format!("STALE:{aname}"), FG_WARN, BG_STALE)
        } else {
            (format!("LENS:{aname}"), FG_OK, BG_HEADER)
        }
    });
    let right_reserve = lens_badge.as_ref().map(|(s, _, _)| s.chars().count() + 3).unwrap_or(0);
    canvas.write_str(
        3,
        1,
        &header_left,
        w.saturating_sub(5 + right_reserve),
        FG_INK,
        BG_HEADER,
        rid_u64,
        Some(region_id.0),
    );
    if let Some((badge, bfg, bbg)) = lens_badge {
        let bx = w.saturating_sub(badge.chars().count() + 2);
        canvas.write_str(bx, 1, &badge, badge.chars().count(), bfg, bbg, rid_u64, None);
    }

    // Quarter + middle POPs/Market strip geometry (fits cleanly in 72x28 and >=64x24)
    let mid_x = w / 2;
    let right_w = w - mid_x;
    let top_y = 3;
    let mid_h = 5;
    let avail_h = h.saturating_sub(top_y + mid_h);
    let top_h = avail_h / 2;       // 10 at h=28
    let mid_y = top_y + top_h;     // 13 at h=28
    let bot_y = mid_y + mid_h;     // 18 at h=28
    let bot_h = h - bot_y;         // 10 at h=28

    // =========================================================================
    // 2. GRANARY & CISTERN QUARTER (top-left)
    // =========================================================================
    let granary_eid = reg
        .site_ids
        .iter()
        .copied()
        .find(|sid| {
            world
                .graph
                .sites
                .get(sid)
                .map(|s| s.site_kind == SiteKind::Granary)
                .unwrap_or(false)
        })
        .map(|s| s.0)
        .or(Some(region_id.0));

    let granary_border = if has_deceived { FG_CRIT } else { FG_BORDER };
    let granary_title = if has_deceived {
        "GRANARY & CISTERN [!LIE]"
    } else {
        "GRANARY & CISTERN"
    };
    canvas.draw_box(
        0,
        top_y,
        mid_x,
        top_h,
        granary_title,
        granary_border,
        if has_deceived { FG_CRIT } else { FG_TITLE },
        BG_PANEL,
        rid_u64,
    );

    let food = get_m_i64("stocks.food", 0);
    let food_days = get_m_i64("reported_food_days", 0);
    let water = get_m_i64("stocks.water", 0);
    let salvage = get_m_i64("stocks.salvage", 0);
    let spores = get_m_i64("stocks.spores", 0);

    let g_inner_w = mid_x.saturating_sub(2);
    let g_max_y = top_y + top_h - 1;
    let mut gy = top_y + 1;

    struct ResRow<'a> {
        label: &'a str,
        field: &'a str,
        val: i64,
        cap: f64,
        fg: &'a str,
        suffix: Option<String>,
        alt_diff_field: Option<&'a str>,
    }

    let food_fg = if food_days < 10 {
        FG_CRIT
    } else if food_days < 18 {
        FG_WARN
    } else {
        "#96bd70"
    };

    let res_rows = [
        ResRow {
            label: "Food ",
            field: "stocks.food",
            val: food,
            cap: 360.0,
            fg: food_fg,
            suffix: Some(format!("{food_days}d")),
            alt_diff_field: Some("reported_food_days"),
        },
        ResRow {
            label: "Water",
            field: "stocks.water",
            val: water,
            cap: 360.0,
            fg: "#63bdb3",
            suffix: None,
            alt_diff_field: None,
        },
        ResRow {
            label: "Salv ",
            field: "stocks.salvage",
            val: salvage,
            cap: 200.0,
            fg: "#d6b85a",
            suffix: None,
            alt_diff_field: None,
        },
        ResRow {
            label: "Spore",
            field: "stocks.spores",
            val: spores,
            cap: 200.0,
            fg: "#a3c965",
            suffix: None,
            alt_diff_field: None,
        },
    ];

    for rr in &res_rows {
        if gy >= g_max_y {
            break;
        }
        let diff_entry = belief_diffs.get(rr.field);
        let alt_diff = rr.alt_diff_field.and_then(|k| belief_diffs.get(k));
        let has_diff = diff_entry.is_some() || alt_diff.is_some();

        let bar_len = if g_inner_w >= 32 { 8 } else { 6 };
        canvas.write_str(1, gy, rr.label, 5, FG_MUTED, BG_PANEL, rid_u64, granary_eid);
        canvas.draw_bar(
            7,
            gy,
            bar_len,
            rr.val as f64 / rr.cap,
            rr.fg,
            "#3a3329",
            BG_PANEL,
            rid_u64,
            granary_eid,
        );
        let after_bar = 7 + bar_len + 3;
        let val_str = match (&rr.suffix, has_diff) {
            (Some(suf), true) => format!("{:>3} ({suf}) TRUTH", rr.val),
            (Some(suf), false) => format!("{:>3} ({suf})", rr.val),
            (None, true) => format!("{:>3} TRUTH", rr.val),
            (None, false) => format!("{:>3}", rr.val),
        };
        canvas.write_str(
            after_bar,
            gy,
            &val_str,
            g_inner_w.saturating_sub(after_bar - 1),
            if has_diff { FG_OK } else { FG_INK },
            BG_PANEL,
            rid_u64,
            granary_eid,
        );
        gy += 1;

        if has_diff && gy < g_max_y {
            let (bel_val, is_dec) = if let Some((fv, dec)) = diff_entry {
                (fv.as_i64().unwrap_or(rr.val), *dec)
            } else {
                (rr.val, alt_diff.map(|(_, d)| *d).unwrap_or(false))
            };
            let alt_suf = alt_diff
                .and_then(|(fv, _)| fv.as_i64())
                .map(|d| format!(" ({d}d)"))
                .unwrap_or_default();
            let row_bg = if is_dec { BG_ALERT } else { BG_STALE };
            let row_fg = if is_dec { FG_CRIT } else { FG_WARN };
            let tag = if is_dec { "LIE!" } else { "OLD" };

            canvas.fill_rect(1, gy, g_inner_w, 1, row_bg, rid_u64);
            canvas.write_str(1, gy, "RPTD!", 5, row_fg, row_bg, rid_u64, granary_eid);
            canvas.draw_bar(
                7,
                gy,
                bar_len,
                bel_val as f64 / rr.cap,
                row_fg,
                "#522222",
                row_bg,
                rid_u64,
                granary_eid,
            );
            let rpt_str = format!("{:>3}{alt_suf} {tag}", bel_val);
            canvas.write_str(
                after_bar,
                gy,
                &rpt_str,
                g_inner_w.saturating_sub(after_bar - 1),
                row_fg,
                row_bg,
                rid_u64,
                granary_eid,
            );
            gy += 1;
        }
    }

    // Granary footer: Ration / Tax / Yield / Symptoms
    if gy < g_max_y {
        let ration = world.region_rations.get(&region_id).copied().unwrap_or(1.0);
        let tax = world.region_taxes.get(&region_id).copied().unwrap_or(0.15);
        let yld = get_m_f64("eco.yield_ratio", 1.0);
        let line = format!("Rat:{ration:.1}x Tax:{:.0}% Yld:{:.0}%", tax * 100.0, yld * 100.0);
        canvas.write_str(1, gy, &line, g_inner_w, FG_MUTED, BG_PANEL, rid_u64, None);
        gy += 1;
    }
    if gy < g_max_y {
        let unrest = get_m_f64("unrest", 0.0);
        let heresy = get_m_f64("heresy_pressure", 0.0);
        let u_fg = if unrest >= 0.65 {
            FG_CRIT
        } else if unrest >= 0.35 {
            FG_WARN
        } else {
            FG_OK
        };
        canvas.write_str(
            1,
            gy,
            &format!("Unrest:{unrest:.2}  Heresy:{heresy:.2}"),
            g_inner_w,
            u_fg,
            BG_PANEL,
            rid_u64,
            None,
        );
        gy += 1;
    }
    if gy < g_max_y {
        if let Some(td) = tdata {
            if !td.symptoms.is_empty() {
                let syms: Vec<&str> = td
                    .symptoms
                    .iter()
                    .map(|s| s.strip_prefix("sym:").unwrap_or(s.as_str()))
                    .collect();
                let line = format!("Sym: {}", syms.join(" "));
                canvas.write_str(1, gy, &line, g_inner_w, FG_WARN, BG_PANEL, rid_u64, None);
            } else {
                canvas.write_str(1, gy, "Sym: clear", g_inner_w, FG_OK, BG_PANEL, rid_u64, None);
            }
        }
    }

    // =========================================================================
    // 3. HYDROLOGY, FIELDS & SLUICE QUARTER (top-right)
    // =========================================================================
    let rx0 = mid_x;
    let r_inner_w = right_w.saturating_sub(2);
    canvas.draw_box(
        rx0,
        top_y,
        right_w,
        top_h,
        "HYDROLOGY, FIELDS & SLUICE",
        FG_BORDER,
        "#63bdb3",
        BG_PANEL,
        rid_u64,
    );

    let sal = get_h_f64("eco.salinity", 0.25);
    let wt = get_h_f64("eco.water_table", 0.50);
    let sp = get_h_f64("eco.spore_density", 0.20);
    let stress = get_h_f64("eco.sluice_stress", 0.0);
    let storm = tdata.map(|t| t.symptoms.contains("sym:glass_storm")).unwrap_or(false);

    let sluice_site = reg
        .site_ids
        .iter()
        .filter_map(|sid| world.graph.sites.get(sid))
        .find(|s| s.site_kind == SiteKind::Sluice);

    // Irrigated field patch: rows top_y+1 .. top_y+1+field_h
    let field_h = top_h.saturating_sub(5).max(2); // 5 rows at top_h=10
    let canal_row = top_y + 1 + field_h / 2;
    let sluice_x = rx0 + 1 + r_inner_w / 2;

    for fy in (top_y + 1)..(top_y + 1 + field_h).min(top_y + top_h - 4) {
        for fx in (rx0 + 1)..(rx0 + right_w - 1) {
            let hval = site_hash(fx, fy, region_id.0 ^ world.seed);
            let roll = (hval % 100) as f64 / 100.0;

            let (ch, fg, bg, eid) = if fy == canal_row {
                if let Some(sl) = sluice_site {
                    if fx == sluice_x {
                        let sfg = if sl.integrity < 0.45 { FG_CRIT } else { "#63d1c8" };
                        ('≡', sfg, "#132929", Some(sl.id.0))
                    } else if wt > 0.42 {
                        ('≈', "#58b8b0", "#102122", None)
                    } else if wt > 0.22 {
                        ('~', "#4f948e", "#131c1b", None)
                    } else {
                        ('_', "#7a6953", "#1a1510", None)
                    }
                } else if wt > 0.48 {
                    ('~', "#58b8b0", "#102122", None)
                } else {
                    ('.', "#574e42", "#16130f", None)
                }
            } else if storm && hval % 13 == 0 {
                ('⚡', "#ffd56b", "#2a2212", None)
            } else if sal > 0.35 && roll < (sal - 0.22).clamp(0.06, 0.65) {
                let g = if sal > 0.62 {
                    '▓'
                } else if sal > 0.48 {
                    '▒'
                } else {
                    '░'
                };
                (g, "#dfd0a6", "#231e15", None)
            } else if sp > 0.35 && hval % 9 == 0 {
                ('*', "#a3c965", "#192114", None)
            } else if wt > 0.55 && hval % 11 == 0 {
                ('~', "#55a8a0", "#121f1f", None)
            } else {
                let base_ch = match reg.biome_tag.as_str() {
                    "glass_badlands" if hval % 7 == 0 => '^',
                    "spore_fen" if hval % 6 == 0 => '"',
                    "dried_sea" if hval % 7 == 0 => '_',
                    _ if hval % 5 == 0 => ',',
                    _ => '.',
                };
                (base_ch, "#5c5344", "#15120e", None)
            };
            canvas.put(fx, fy, ch, fg, bg, rid_u64, eid);
        }
    }

    // Ecology & Sluice gauge lines below field
    let mut hy = top_y + 1 + field_h;
    let h_max_y = top_y + top_h - 1;
    if hy < h_max_y {
        let sal_fg = if sal > 0.55 { FG_CRIT } else if sal > 0.38 { FG_WARN } else { FG_OK };
        let wt_fg = if wt < 0.30 { FG_CRIT } else if wt < 0.45 { FG_WARN } else { "#63bdb3" };
        canvas.write_str(rx0 + 1, hy, "Salt", 4, FG_MUTED, BG_PANEL, rid_u64, None);
        canvas.draw_bar(rx0 + 6, hy, 5, sal, sal_fg, "#3a3329", BG_PANEL, rid_u64, None);
        canvas.write_str(rx0 + 13, hy, &format!("{sal:.2}"), 4, sal_fg, BG_PANEL, rid_u64, None);

        if r_inner_w >= 32 {
            canvas.write_str(rx0 + 19, hy, "H2O", 3, FG_MUTED, BG_PANEL, rid_u64, None);
            canvas.draw_bar(rx0 + 23, hy, 5, wt, wt_fg, "#3a3329", BG_PANEL, rid_u64, None);
            canvas.write_str(rx0 + 30, hy, &format!("{wt:.2}"), 4, wt_fg, BG_PANEL, rid_u64, None);
        }
        hy += 1;
    }
    if hy < h_max_y {
        let sp_fg = if sp > 0.55 { FG_WARN } else { "#96bd70" };
        canvas.write_str(rx0 + 1, hy, "Spor", 4, FG_MUTED, BG_PANEL, rid_u64, None);
        canvas.draw_bar(rx0 + 6, hy, 5, sp, sp_fg, "#3a3329", BG_PANEL, rid_u64, None);
        canvas.write_str(rx0 + 13, hy, &format!("{sp:.2}"), 4, sp_fg, BG_PANEL, rid_u64, None);

        if r_inner_w >= 32 {
            let storm_txt = if storm { "⚡STORM!" } else { "Sky:clr" };
            let storm_fg = if storm { "#ffd56b" } else { FG_MUTED };
            canvas.write_str(rx0 + 19, hy, storm_txt, 14, storm_fg, BG_PANEL, rid_u64, None);
        }
        hy += 1;
    }
    if hy < h_max_y {
        if let Some(sl) = sluice_site {
            let int_fg = if sl.integrity < 0.45 {
                FG_CRIT
            } else if sl.integrity < 0.70 {
                FG_WARN
            } else {
                "#63d1c8"
            };
            let se = Some(sl.id.0);
            canvas.put(rx0 + 1, hy, '≡', int_fg, BG_PANEL, rid_u64, se);
            canvas.write_str(rx0 + 3, hy, "Int", 3, FG_MUTED, BG_PANEL, rid_u64, se);
            canvas.draw_bar(rx0 + 7, hy, 5, sl.integrity, int_fg, "#3a3329", BG_PANEL, rid_u64, se);
            canvas.write_str(rx0 + 14, hy, &format!("{:.2}", sl.integrity), 4, int_fg, BG_PANEL, rid_u64, se);

            if r_inner_w >= 32 {
                let st_fg = if stress >= world.physics.sluice_stress_threshold {
                    FG_CRIT
                } else if stress >= 0.45 {
                    FG_WARN
                } else {
                    FG_OK
                };
                canvas.write_str(rx0 + 19, hy, "Str", 3, FG_MUTED, BG_PANEL, rid_u64, se);
                canvas.draw_bar(rx0 + 23, hy, 5, stress, st_fg, "#3a3329", BG_PANEL, rid_u64, se);
                canvas.write_str(rx0 + 30, hy, &format!("{stress:.2}"), 4, st_fg, BG_PANEL, rid_u64, se);
            }
        } else {
            canvas.write_str(
                rx0 + 1,
                hy,
                "No Pre-Collapse Sluice in basin",
                r_inner_w,
                FG_MUTED,
                BG_PANEL,
                rid_u64,
                None,
            );
        }
    }

    // =========================================================================
    // 3B. POPs, LOCAL MARKET, CURRENCY & REFUGEES STRIP (middle, full width)
    // =========================================================================
    let mut pop_total: i64 = 0;
    let mut creed_counts: BTreeMap<&str, i64> = BTreeMap::new();
    let mut surv_wsum = 0.0_f64;
    let mut mil_wsum = 0.0_f64;
    for &sid in &reg.site_ids {
        if let Some(cohorts) = world.pops.get(&sid) {
            for c in cohorts {
                if c.size > 0 {
                    pop_total += c.size;
                    *creed_counts.entry(c.creed.as_str()).or_insert(0) += c.size;
                    surv_wsum += c.need_survival * c.size as f64;
                    mil_wsum += c.militancy * c.size as f64;
                }
            }
        }
    }
    let (dom_creed, minority_share, avg_surv, avg_mil) = if pop_total > 0 {
        let (dom, dom_sz) = creed_counts
            .into_iter()
            .max_by_key(|&(_, sz)| sz)
            .unwrap_or(("cistern_orthodox", pop_total));
        let min_sh = ((pop_total - dom_sz) as f64 / pop_total as f64).clamp(0.0, 1.0);
        (
            dom.to_string(),
            min_sh,
            (surv_wsum / pop_total as f64).clamp(0.0, 1.0),
            (mil_wsum / pop_total as f64).clamp(0.0, 1.0),
        )
    } else {
        pop_total = get_m_i64("pop.total", 0);
        let dom = tdata
            .and_then(|t| t.measured.get("pop.dominant_creed"))
            .and_then(|v| v.as_str())
            .unwrap_or("—")
            .to_string();
        let min_sh = get_m_f64("pop.minority_share", 0.0);
        let surv = get_m_f64("pop.need_survival", 1.0);
        let mil = get_m_f64("pop.militancy", 0.0);
        (dom, min_sh, surv, mil)
    };

    let primary_mkt = world
        .graph
        .region_primary_site(region_id)
        .and_then(|sid| world.markets.get(&sid));
    let street_food = primary_mkt
        .and_then(|m| m.prices.get(&ResourceKind::Food).copied())
        .unwrap_or_else(|| get_m_f64("market.food_price", 1.0));
    let official_food = primary_mkt
        .and_then(|m| m.official_prices.get(&ResourceKind::Food).copied())
        .unwrap_or(street_food);
    let street_water = primary_mkt
        .and_then(|m| m.prices.get(&ResourceKind::Water).copied())
        .unwrap_or_else(|| get_m_f64("market.water_price", 1.0));
    let mkt_inf = primary_mkt
        .map(|m| m.inflation_ema)
        .unwrap_or_else(|| get_m_f64("market.inflation", 0.0));
    let price_fog = (street_food - official_food).abs() > 0.35;

    let mkt_title = if price_fog {
        "POPs & LOCAL MARKET [PRICE FOG!]"
    } else {
        "POPs & LOCAL MARKET"
    };
    canvas.draw_box(
        0,
        mid_y,
        w,
        mid_h,
        mkt_title,
        if price_fog { FG_CRIT } else { FG_BORDER },
        if price_fog { FG_CRIT } else { "#d6b85a" },
        BG_PANEL,
        rid_u64,
    );

    // Row 1: Total POPs, dominant creed + minority %, survival & militancy bars
    let my1 = mid_y + 1;
    let m_inner_w = w.saturating_sub(2);
    let creed_short = short_creed_label(&dom_creed);
    let min_pct = (minority_share * 100.0).round() as i64;
    let surv_fg = if avg_surv < 0.45 {
        FG_CRIT
    } else if avg_surv < 0.70 {
        FG_WARN
    } else {
        FG_OK
    };
    let mil_fg = if avg_mil >= 0.60 {
        FG_CRIT
    } else if avg_mil >= 0.35 {
        FG_WARN
    } else {
        FG_OK
    };
    canvas.write_str(1, my1, &format!("POP:{pop_total:<5}"), 10, FG_INK, BG_PANEL, rid_u64, None);
    canvas.write_str(
        11,
        my1,
        &format!("│{creed_short:<7} {min_pct:>2}%m"),
        14,
        if minority_share > 0.25 { FG_WARN } else { "#62c7e6" },
        BG_PANEL,
        rid_u64,
        None,
    );
    canvas.write_str(25, my1, "│Srv", 4, FG_MUTED, BG_PANEL, rid_u64, None);
    canvas.draw_bar(30, my1, 4, avg_surv, surv_fg, "#3a3329", BG_PANEL, rid_u64, None);
    canvas.write_str(37, my1, &format!("{avg_surv:.2}"), 4, surv_fg, BG_PANEL, rid_u64, None);
    canvas.write_str(42, my1, "Mil", 3, FG_MUTED, BG_PANEL, rid_u64, None);
    canvas.draw_bar(46, my1, 4, avg_mil, mil_fg, "#3a3329", BG_PANEL, rid_u64, None);
    canvas.write_str(53, my1, &format!("{avg_mil:.2}"), 4, mil_fg, BG_PANEL, rid_u64, None);

    // Row 2: Street $food vs official $food (with FOG! highlight), $water, inflation %
    let my2 = mid_y + 2;
    let fp_fg = if street_food > 2.2 {
        FG_CRIT
    } else if street_food >= 1.3 {
        FG_WARN
    } else {
        FG_OK
    };
    canvas.write_str(1, my2, "Mkt:", 4, FG_MUTED, BG_PANEL, rid_u64, None);
    canvas.write_str(6, my2, &format!("$Fd {street_food:.2}"), 9, fp_fg, BG_PANEL, rid_u64, None);
    canvas.write_str(
        15,
        my2,
        &format!("(Off {official_food:.2})"),
        11,
        FG_MUTED,
        BG_PANEL,
        rid_u64,
        None,
    );
    if price_fog {
        canvas.write_str(26, my2, " FOG! ", 6, FG_CRIT, BG_ALERT, rid_u64, None);
    } else {
        canvas.write_str(26, my2, " sync ", 6, FG_OK, BG_PANEL, rid_u64, None);
    }
    let inf_fg = if mkt_inf > 0.12 {
        FG_CRIT
    } else if mkt_inf > 0.05 {
        FG_WARN
    } else {
        FG_INK
    };
    canvas.write_str(
        33,
        my2,
        &format!("│ $H2O {street_water:.2} │ Inf {:+.1}%", mkt_inf * 100.0),
        m_inner_w.saturating_sub(32),
        inf_fg,
        BG_PANEL,
        rid_u64,
        None,
    );

    // Row 3: Controller Currency (CODE FX PUR Debt) + Active RefugeeWaves touching this region
    let my3 = mid_y + 3;
    if let Some(cur) = ctrl.and_then(|aid| world.currencies.get(&aid)) {
        let debt_total: f64 = world
            .debts
            .iter()
            .filter(|d| d.debtor_actor_id == cur.actor_id && !d.defaulted)
            .map(|d| d.principal)
            .sum();
        let frozen = cur.credit_frozen_until > world.tick;
        let cur_fg = if frozen || cur.fx_vs_salvage < 0.65 {
            FG_CRIT
        } else if cur.purity < 0.85 || debt_total > 0.0 {
            FG_WARN
        } else {
            "#63bdb3"
        };
        let cur_txt = format!(
            "Cur:{} FX={:.2} PUR={:.0}%{}",
            cur.code,
            cur.fx_vs_salvage,
            cur.purity * 100.0,
            if frozen {
                " FRZ!".to_string()
            } else if debt_total > 0.0 {
                format!(" D:{debt_total:.0}")
            } else {
                String::new()
            }
        );
        canvas.write_str(1, my3, &cur_txt, 35, cur_fg, BG_PANEL, rid_u64, None);
    } else {
        canvas.write_str(1, my3, "Cur: none", 35, FG_MUTED, BG_PANEL, rid_u64, None);
    }

    let local_refs: Vec<_> = world
        .graph
        .refugees
        .values()
        .filter(|rw| {
            rw.active
                && (rw.origin_region == region_id
                    || rw.dest_region == region_id
                    || location_touches_region(&rw.location, region_id))
        })
        .collect();
    if let Some(first_rw) = local_refs.first() {
        let dir = if first_rw.origin_region == region_id {
            format!("→e{}", first_rw.dest_region.0)
        } else if first_rw.dest_region == region_id {
            format!("←e{}", first_rw.origin_region.0)
        } else {
            format!("e{}→e{}", first_rw.origin_region.0, first_rw.dest_region.0)
        };
        let more = if local_refs.len() > 1 {
            format!(" +{}", local_refs.len() - 1)
        } else {
            String::new()
        };
        canvas.write_str(36, my3, "│", 1, FG_BORDER, BG_PANEL, rid_u64, None);
        canvas.put(38, my3, '☻', "#ff9e3d", BG_PANEL, rid_u64, Some(first_rw.id.0));
        canvas.write_str(
            40,
            my3,
            &format!(
                "Ref {} {} {dir}{more}",
                first_rw.size,
                short_trunc(first_rw.profession.as_str(), 6)
            ),
            w.saturating_sub(41),
            "#ff9e3d",
            BG_PANEL,
            rid_u64,
            Some(first_rw.id.0),
        );
    } else {
        canvas.write_str(
            36,
            my3,
            "│ ☻ Refugees: none",
            w.saturating_sub(37),
            FG_MUTED,
            BG_PANEL,
            rid_u64,
            None,
        );
    }

    // =========================================================================
    // 4. COURT, GOVERNOR & ESTATES QUARTER (bottom-left)
    // =========================================================================
    let gov = world
        .graph
        .office_assignment
        .get(&(region_id, OfficeKind::Governor))
        .and_then(|cid| world.graph.characters.get(cid));
    let gov_plotting = gov.map(|c| c.plotting_coup).unwrap_or(false);

    canvas.draw_box(
        0,
        bot_y,
        mid_x,
        bot_h,
        "COURT, GOVERNOR & ESTATES",
        if gov_plotting { FG_CRIT } else { FG_BORDER },
        if gov_plotting { FG_CRIT } else { FG_TITLE },
        BG_PANEL,
        rid_u64,
    );

    let mut cy = bot_y + 1;
    let c_max_y = bot_y + bot_h - 1;
    if let Some(g) = gov {
        let geid = Some(g.id.0);
        if cy < c_max_y {
            canvas.write_str(
                1,
                cy,
                &format!("Gov: {} (e{})", g.name, g.id.0),
                g_inner_w,
                FG_INK,
                BG_PANEL,
                rid_u64,
                geid,
            );
            cy += 1;
        }
        if cy < c_max_y {
            if g.plotting_coup {
                canvas.fill_rect(1, cy, g_inner_w, 1, BG_ALERT, rid_u64);
                canvas.write_str(
                    1,
                    cy,
                    "✦ PLOTTING COUP! (disloyal)",
                    g_inner_w,
                    FG_CRIT,
                    BG_ALERT,
                    rid_u64,
                    geid,
                );
            } else {
                let lit = world.region_literacy.get(&region_id).copied().unwrap_or(0.30);
                canvas.write_str(
                    1,
                    cy,
                    &format!("Status: Serving   Lit:{:.0}%", lit * 100.0),
                    g_inner_w,
                    FG_OK,
                    BG_PANEL,
                    rid_u64,
                    geid,
                );
            }
            cy += 1;
        }
        if cy < c_max_y {
            let loy_fg = if g.loyalty < 0.35 { FG_CRIT } else if g.loyalty < 0.60 { FG_WARN } else { FG_OK };
            let grd_fg = if g.greed > 0.65 { FG_CRIT } else if g.greed > 0.45 { FG_WARN } else { FG_INK };
            canvas.write_str(1, cy, "Loy", 3, FG_MUTED, BG_PANEL, rid_u64, geid);
            canvas.draw_bar(5, cy, 4, g.loyalty, loy_fg, "#3a3329", BG_PANEL, rid_u64, geid);
            canvas.write_str(11, cy, &format!("{:.2}", g.loyalty), 4, loy_fg, BG_PANEL, rid_u64, geid);

            canvas.write_str(17, cy, "Grd", 3, FG_MUTED, BG_PANEL, rid_u64, geid);
            canvas.draw_bar(21, cy, 4, g.greed, grd_fg, "#3a3329", BG_PANEL, rid_u64, geid);
            canvas.write_str(27, cy, &format!("{:.2}", g.greed), 4, grd_fg, BG_PANEL, rid_u64, geid);
            cy += 1;
        }
        if cy < c_max_y {
            let aud_fg = if g.audit_fear > 0.60 { FG_WARN } else { FG_INK };
            let amb_fg = if g.ambition > 0.65 { FG_WARN } else { FG_INK };
            canvas.write_str(1, cy, "Aud", 3, FG_MUTED, BG_PANEL, rid_u64, geid);
            canvas.draw_bar(5, cy, 4, g.audit_fear, aud_fg, "#3a3329", BG_PANEL, rid_u64, geid);
            canvas.write_str(11, cy, &format!("{:.2}", g.audit_fear), 4, aud_fg, BG_PANEL, rid_u64, geid);

            canvas.write_str(17, cy, "Amb", 3, FG_MUTED, BG_PANEL, rid_u64, geid);
            canvas.draw_bar(21, cy, 4, g.ambition, amb_fg, "#3a3329", BG_PANEL, rid_u64, geid);
            canvas.write_str(27, cy, &format!("{:.2}", g.ambition), 4, amb_fg, BG_PANEL, rid_u64, geid);
            cy += 1;
        }
    } else if cy < c_max_y {
        canvas.write_str(1, cy, "No Governor Appointed", g_inner_w, FG_MUTED, BG_PANEL, rid_u64, None);
        cy += 1;
    }

    // Estates sub-header
    if cy < c_max_y {
        let sep = "── Regional Estates ──────────────";
        canvas.write_str(1, cy, sep, g_inner_w, FG_BORDER, BG_PANEL, rid_u64, None);
        cy += 1;
    }

    for est in world.graph.estates.values().filter(|e| e.region_id == region_id) {
        if cy >= c_max_y {
            break;
        }
        let eeid = Some(est.id.0);
        let u_fg = if est.unrest >= 0.65 {
            FG_CRIT
        } else if est.unrest >= 0.35 {
            FG_WARN
        } else {
            FG_OK
        };
        let l_fg = if est.loyalty < 0.35 {
            FG_CRIT
        } else if est.loyalty < 0.55 {
            FG_WARN
        } else {
            FG_OK
        };
        canvas.write_str(
            1,
            cy,
            estate_short(est.estate_kind),
            8,
            FG_INK,
            BG_PANEL,
            rid_u64,
            eeid,
        );
        canvas.write_str(10, cy, "U", 1, FG_MUTED, BG_PANEL, rid_u64, eeid);
        canvas.draw_bar(11, cy, 4, est.unrest, u_fg, "#3a3329", BG_PANEL, rid_u64, eeid);
        canvas.write_str(18, cy, "L", 1, FG_MUTED, BG_PANEL, rid_u64, eeid);
        canvas.draw_bar(19, cy, 4, est.loyalty, l_fg, "#3a3329", BG_PANEL, rid_u64, eeid);
        canvas.write_str(
            26,
            cy,
            &format!("w{}", est.wealth),
            g_inner_w.saturating_sub(25),
            FG_MUTED,
            BG_PANEL,
            rid_u64,
            eeid,
        );
        cy += 1;
    }

    // =========================================================================
    // 5. ARCHIVE, SHRINE & PERIMETER GATES (bottom-right)
    // =========================================================================
    canvas.draw_box(
        rx0,
        bot_y,
        right_w,
        bot_h,
        "ARCHIVE, SHRINE & GATES",
        FG_BORDER,
        "#f2d68a",
        BG_PANEL,
        rid_u64,
    );

    let mut ay = bot_y + 1;
    let a_max_y = bot_y + bot_h - 1;

    // Physical Archive shelves
    let region_archives: Vec<_> = world
        .graph
        .archives
        .values()
        .filter(|a| a.region_id == region_id)
        .collect();
    if let Some(arch) = region_archives.first() {
        if ay < a_max_y {
            let aeid = Some(arch.id.0);
            let used = arch.entries.len();
            let cap = arch.capacity_slots as usize;
            let avg_cl = if used == 0 {
                1.0
            } else {
                arch.entries.values().map(|e| e.clarity).sum::<f64>() / used as f64
            };
            let cl_fg = if avg_cl < 0.50 {
                FG_CRIT
            } else if avg_cl < 0.75 {
                FG_WARN
            } else {
                "#f2d68a"
            };
            canvas.put(rx0 + 1, ay, '▤', "#f2d68a", BG_PANEL, rid_u64, aeid);
            canvas.write_str(
                rx0 + 3,
                ay,
                &format!("Arch {used}/{cap} cl"),
                14,
                FG_INK,
                BG_PANEL,
                rid_u64,
                aeid,
            );
            canvas.draw_bar(rx0 + 17, ay, 5, avg_cl, cl_fg, "#3a3329", BG_PANEL, rid_u64, aeid);
            canvas.write_str(
                rx0 + 25,
                ay,
                &format!("{avg_cl:.2}"),
                6,
                cl_fg,
                BG_PANEL,
                rid_u64,
                aeid,
            );
            ay += 1;
        }
    } else if ay < a_max_y {
        canvas.write_str(rx0 + 1, ay, "▤ No Archive in region", r_inner_w, FG_MUTED, BG_PANEL, rid_u64, None);
        ay += 1;
    }

    // Shrines & Ruins/Vaults
    for &sid in &reg.site_ids {
        if ay >= bot_y + 5 || ay >= a_max_y {
            break;
        }
        let Some(site) = world.graph.sites.get(&sid) else {
            continue;
        };
        match site.site_kind {
            SiteKind::Shrine => {
                canvas.put(rx0 + 1, ay, '†', "#9fd175", BG_PANEL, rid_u64, Some(site.id.0));
                canvas.write_str(
                    rx0 + 3,
                    ay,
                    &format!("{} t{} int:{:.2}", short_trunc(&site.name, 16), site.tier, site.integrity),
                    r_inner_w.saturating_sub(2),
                    "#c9e8ad",
                    BG_PANEL,
                    rid_u64,
                    Some(site.id.0),
                );
                ay += 1;
            }
            SiteKind::Ruin | SiteKind::Vault => {
                canvas.put(rx0 + 1, ay, 'Ω', "#b08ad9", BG_PANEL, rid_u64, Some(site.id.0));
                canvas.write_str(
                    rx0 + 3,
                    ay,
                    &format!("{} t{} int:{:.2}", short_trunc(&site.name, 16), site.tier, site.integrity),
                    r_inner_w.saturating_sub(2),
                    "#cfb8eb",
                    BG_PANEL,
                    rid_u64,
                    Some(site.id.0),
                );
                ay += 1;
            }
            _ => {}
        }
    }

    // Garrison shields
    if ay < a_max_y {
        let gar = get_m_i64("garrison_strength", 0);
        canvas.put(rx0 + 1, ay, '⚔', "#8cb8ff", BG_PANEL, rid_u64, Some(region_id.0));
        canvas.write_str(
            rx0 + 3,
            ay,
            &format!("Garrison: {gar} shields"),
            r_inner_w.saturating_sub(2),
            "#b9d3ff",
            BG_PANEL,
            rid_u64,
            Some(region_id.0),
        );
        ay += 1;
    }

    // Perimeter Gates & Active Traffic divider
    if ay < a_max_y {
        canvas.write_str(
            rx0 + 1,
            ay,
            "── Perimeter & Active Traffic ────",
            r_inner_w,
            FG_BORDER,
            BG_PANEL,
            rid_u64,
            None,
        );
        ay += 1;
    }

    // Active Caravans, Armies, Couriers, Operatives in or passing through this region
    let mut traffic: Vec<(char, &'static str, String, Option<u64>)> = Vec::new();
    for car in world.graph.caravans.values().filter(|c| c.active) {
        if location_touches_region(&car.location, region_id) {
            let cargo_sum: i64 = car.cargo.values().sum();
            let state_tag = transit_tag(&car.location, region_id);
            traffic.push((
                '♦',
                "#f2c64d",
                format!("Car e{} ({cargo_sum}u) {state_tag}", car.id.0),
                Some(car.id.0),
            ));
        }
    }
    for army in world.graph.armies.values().filter(|a| a.active) {
        if location_touches_region(&army.location, region_id) {
            let state_tag = transit_tag(&army.location, region_id);
            traffic.push((
                '⚔',
                "#8cb8ff",
                format!(
                    "Army {} str:{} {state_tag}",
                    short_trunc(&army.name, 10),
                    army.strength
                ),
                Some(army.id.0),
            ));
        }
    }
    for co in world.graph.couriers.values().filter(|c| c.active) {
        if location_touches_region(&co.location, region_id) {
            let fg = if co.payload.tampered {
                FG_CRIT
            } else if co.is_bureaucratic {
                "#e59f4b"
            } else {
                "#ff5959"
            };
            let kind_tag = if co.payload.tampered {
                "FORGED"
            } else if co.is_bureaucratic {
                "bur"
            } else {
                "dip"
            };
            let state_tag = transit_tag(&co.location, region_id);
            traffic.push((
                '✉',
                fg,
                format!("Cour e{} [{kind_tag}] {state_tag}", co.id.0),
                Some(co.id.0),
            ));
        }
    }
    for op in world.graph.operatives.values().filter(|o| o.active) {
        if location_touches_region(&op.location, region_id) || op.target_region_id == region_id {
            let k = match op.kind {
                OperativeKind::Auditor => "Aud",
                OperativeKind::Spy => "Spy",
            };
            let mode = op.spy_mode.as_deref().unwrap_or("active");
            traffic.push((
                '?',
                "#d98cff",
                format!("{k} e{} [{mode}]", op.id.0),
                Some(op.id.0),
            ));
        }
    }
    for rw in world.graph.refugees.values().filter(|r| r.active) {
        if rw.origin_region == region_id
            || rw.dest_region == region_id
            || location_touches_region(&rw.location, region_id)
        {
            let dir = if rw.origin_region == region_id {
                format!("→e{}", rw.dest_region.0)
            } else if rw.dest_region == region_id {
                format!("←e{}", rw.origin_region.0)
            } else {
                transit_tag(&rw.location, region_id)
            };
            traffic.push((
                '☻',
                "#ff9e3d",
                format!(
                    "Ref e{} ({} {}) {dir}",
                    rw.id.0,
                    rw.size,
                    short_trunc(rw.profession.as_str(), 5)
                ),
                Some(rw.id.0),
            ));
        }
    }

    let remaining_slots = a_max_y.saturating_sub(ay);
    for (idx, (gch, gfg, desc, eid)) in traffic.iter().enumerate() {
        if ay >= a_max_y {
            break;
        }
        if idx + 1 == remaining_slots && traffic.len() > remaining_slots {
            let extra = traffic.len() - idx;
            canvas.write_str(
                rx0 + 1,
                ay,
                &format!("+{extra} more units in perimeter…"),
                r_inner_w,
                FG_MUTED,
                BG_PANEL,
                rid_u64,
                None,
            );
            ay += 1;
            break;
        }
        canvas.put(rx0 + 1, ay, *gch, gfg, BG_PANEL, rid_u64, *eid);
        canvas.write_str(
            rx0 + 3,
            ay,
            desc,
            r_inner_w.saturating_sub(2),
            gfg,
            BG_PANEL,
            rid_u64,
            *eid,
        );
        ay += 1;
    }

    // Fill any remaining Perimeter Gate rows with outgoing route gates
    for rt in world.graph.routes_from(region_id) {
        if ay >= a_max_y {
            break;
        }
        let Some(other) = rt.other_end(region_id) else {
            continue;
        };
        let other_name = world
            .graph
            .regions
            .get(&other)
            .map(|r| short_trunc(&r.name, 14))
            .unwrap_or_else(|| format!("e{}", other.0));
        let (rch, rfg) = match rt.route_kind {
            RouteKind::Canal => ('≈', "#4aa39c"),
            RouteKind::Pass => ('^', "#9c8d7a"),
            RouteKind::SaltFlat => ('·', "#b5a688"),
            RouteKind::SporeTrail => (',', "#7aa158"),
            RouteKind::Road => ('─', "#9e7b4b"),
        };
        let haz = world
            .truth
            .get_measured(rt.id, "route_hazard")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.10);
        let hfg = if haz > 0.45 { FG_CRIT } else { rfg };
        canvas.put(rx0 + 1, ay, rch, hfg, BG_PANEL, rid_u64, Some(rt.id.0));
        canvas.write_str(
            rx0 + 3,
            ay,
            &format!("Gate→e{} {other_name} hz:{haz:.2}", other.0),
            r_inner_w.saturating_sub(2),
            if haz > 0.45 { FG_WARN } else { FG_MUTED },
            BG_PANEL,
            rid_u64,
            Some(rt.id.0),
        );
        ay += 1;
    }

    AsciiMapGrid {
        width: w,
        height: h,
        tick: world.tick,
        lens: format!("site:e{}", region_id.0),
        rows: canvas.rows,
    }
}

fn location_touches_region(loc: &EntityLocation, rid: RegionId) -> bool {
    match *loc {
        EntityLocation::AtSite { region_id, .. } | EntityLocation::InRegion { region_id } => {
            region_id == rid
        }
        EntityLocation::OnRoute { from, to, .. } => from == rid || to == rid,
    }
}

fn transit_tag(loc: &EntityLocation, rid: RegionId) -> String {
    match *loc {
        EntityLocation::AtSite { .. } | EntityLocation::InRegion { .. } => "here".into(),
        EntityLocation::OnRoute { from, to, progress, total, .. } => {
            if from == rid {
                format!("→e{} {}/{}", to.0, progress, total)
            } else {
                format!("←e{} {}/{}", from.0, progress, total)
            }
        }
    }
}

fn season_label(s: Season) -> &'static str {
    match s {
        Season::Dry => "DRY",
        Season::AlkaliWind => "ALKALI WIND",
        Season::SporeRains => "SPORE RAINS",
        Season::StaticCold => "STATIC COLD",
    }
}

fn estate_short(k: EstateKind) -> &'static str {
    match k {
        EstateKind::WaterGuild => "WatGuild",
        EstateKind::SporeClergy => "SprClerg",
        EstateKind::FrontierClan => "FrntClan",
        EstateKind::IronLevy => "IronLevy",
        EstateKind::Scribes => "Scribes ",
        EstateKind::Peasantry => "Peasants",
    }
}

fn short_creed_label(creed: &str) -> &'static str {
    let lower = creed.to_ascii_lowercase();
    if lower.contains("cistern") || lower.contains("orthodox") {
        "Cistern"
    } else if lower.contains("spore") || lower.contains("mystic") {
        "Spore"
    } else if lower.contains("salt") || lower.contains("ascetic") {
        "SaltAsc"
    } else if creed == "—" || creed.is_empty() {
        "—"
    } else {
        "Other"
    }
}

fn short_trunc(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars && max_chars > 1 {
        out.pop();
        out.push('…');
    }
    out
}

fn site_hash(x: usize, y: usize, salt: u64) -> u64 {
    let mut v = ((x as u64) << 32) ^ (y as u64) ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    v ^= v >> 33;
    v = v.wrapping_mul(0xff51afd7ed558ccd);
    v ^= v >> 33;
    v
}
