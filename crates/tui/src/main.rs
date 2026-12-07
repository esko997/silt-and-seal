use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use protocol::*;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, List, ListItem, Paragraph, Row, Table};
use ratatui::Terminal;
use serde::Deserialize;
use std::io::stdout;
use std::time::{Duration, Instant};

#[derive(Parser, Debug)]
#[command(name = "silt-tui", about = "Silt & Seal Dwarf-Fortress / Qud Ratatui spectator cockpit")]
struct Args {
    #[arg(long, env = "SILT_SERVER", default_value = "http://127.0.0.1:7840")]
    server: String,

    #[arg(long, env = "SILT_GM_TOKEN", default_value = "")]
    token: String,

    #[arg(long, default_value_t = 1500)]
    refresh_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct AsciiCellDto {
    ch: char,
    fg: String,
    bg: String,
}

#[derive(Debug, Clone, Deserialize)]
struct AsciiMapDto {
    width: usize,
    height: usize,
    lens: String,
    rows: Vec<Vec<AsciiCellDto>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Map,
    Chronicle,
    Thoughts,
    Diff,
}

impl RightTab {
    fn next(self) -> Self {
        match self {
            RightTab::Map => RightTab::Chronicle,
            RightTab::Chronicle => RightTab::Thoughts,
            RightTab::Thoughts => RightTab::Diff,
            RightTab::Diff => RightTab::Map,
        }
    }
    fn title(self, lens: &str) -> String {
        match self {
            RightTab::Map => format!("DF/Qud World Map [lens={lens}, 'l'] [z/Enter zoom] [Tab]"),
            RightTab::Chronicle => "Chronicle [Tab]".into(),
            RightTab::Thoughts => "Private Thoughts [Tab]".into(),
            RightTab::Diff => "Truth vs Belief Diff [Tab]".into(),
        }
    }
}

const LENSES: &[&str] = &["terrain", "salinity", "water", "unrest", "market", "creed", "belief"];

struct TuiApp {
    base: String,
    token: String,
    agent: ureq::Agent,
    world: Option<serde_json::Value>,
    ascii_map: Option<AsciiMapDto>,
    ascii_site: Option<AsciiMapDto>,
    chronicle: Vec<WorldEvent>,
    thoughts: Vec<ThoughtRecord>,
    diff: Option<EpistemicDiffReport>,
    selected_actor_idx: usize,
    selected_region_idx: usize,
    zoomed_region_id: Option<u64>,
    lens_idx: usize,
    right_tab: RightTab,
    last_error: Option<String>,
}

impl TuiApp {
    fn new(server: String, token: String) -> Self {
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build();
        Self {
            base: server.trim_end_matches('/').to_string(),
            token,
            agent: cfg.into(),
            world: None,
            ascii_map: None,
            ascii_site: None,
            chronicle: Vec::new(),
            thoughts: Vec::new(),
            diff: None,
            selected_actor_idx: 0,
            selected_region_idx: 0,
            zoomed_region_id: None,
            lens_idx: 0,
            right_tab: RightTab::Map,
            last_error: None,
        }
    }

    fn current_lens(&self) -> &'static str {
        LENSES[self.lens_idx % LENSES.len()]
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let url = format!("{}{}", self.base, path);
        let mut resp = self
            .agent
            .get(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(format!("HTTP {status}: {text}"));
        }
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    fn post_clock(&mut self, action: &str, steps: Option<u64>) {
        let url = format!("{}/v1/gm/clock", self.base);
        let body = GmClockRequest {
            action: action.into(),
            steps,
            tick_ms: None,
        };
        let res = self
            .agent
            .post(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(body);
        if let Err(e) = res {
            self.last_error = Some(e.to_string());
        } else {
            self.refresh();
        }
    }

    fn selected_actor_id(&self) -> Option<u64> {
        let actors = self.world.as_ref()?.get("actors")?.as_array()?;
        if actors.is_empty() {
            return None;
        }
        let idx = self.selected_actor_idx.min(actors.len() - 1);
        actors[idx].get("id")?.as_u64()
    }

    fn regions_len(&self) -> usize {
        self.world
            .as_ref()
            .and_then(|w| w["regions"].as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    }

    fn selected_region_info(&self) -> Option<(u64, String)> {
        let regions = self.world.as_ref()?.get("regions")?.as_array()?;
        if regions.is_empty() {
            return None;
        }
        let idx = self.selected_region_idx.min(regions.len() - 1);
        let r = &regions[idx];
        Some((
            r.get("id")?.as_u64()?,
            r.get("name").and_then(|v| v.as_str()).unwrap_or("?").to_string(),
        ))
    }

    fn region_name_by_id(&self, rid: u64) -> String {
        self.world
            .as_ref()
            .and_then(|w| w["regions"].as_array())
            .and_then(|arr| arr.iter().find(|r| r["id"].as_u64() == Some(rid)))
            .and_then(|r| r["name"].as_str())
            .unwrap_or("Region")
            .to_string()
    }

    fn refresh_site(&mut self) {
        let Some(rid) = self.zoomed_region_id else {
            self.ascii_site = None;
            return;
        };
        let actor_param = self
            .selected_actor_id()
            .map(|id| format!("&actor=e{id}"))
            .unwrap_or_default();
        if let Ok(m) = self.get_json::<AsciiMapDto>(&format!(
            "/v1/spectator/ascii-site?region=e{rid}&w=72&h=28{actor_param}"
        )) {
            self.ascii_site = Some(m);
        }
    }

    fn toggle_zoom(&mut self) {
        if self.zoomed_region_id.is_some() {
            self.zoomed_region_id = None;
            self.ascii_site = None;
        } else if let Some((rid, _)) = self.selected_region_info() {
            self.zoomed_region_id = Some(rid);
            self.right_tab = RightTab::Map;
            self.refresh_site();
        }
    }

    fn cycle_region(&mut self, forward: bool) {
        let len = self.regions_len();
        if len == 0 {
            return;
        }
        if forward {
            self.selected_region_idx = (self.selected_region_idx + 1) % len;
        } else {
            self.selected_region_idx = (self.selected_region_idx + len - 1) % len;
        }
        if self.zoomed_region_id.is_some() {
            if let Some((rid, _)) = self.selected_region_info() {
                self.zoomed_region_id = Some(rid);
                self.refresh_site();
            }
        }
    }

    fn refresh(&mut self) {
        match self.get_json::<serde_json::Value>("/v1/spectator/world") {
            Ok(w) => {
                self.world = Some(w);
                self.last_error = None;
            }
            Err(e) => {
                self.last_error = Some(e);
                return;
            }
        }
        let lens = self.current_lens();
        let actor_param = self
            .selected_actor_id()
            .map(|id| format!("&actor=e{id}"))
            .unwrap_or_default();
        if let Ok(m) = self.get_json::<AsciiMapDto>(&format!(
            "/v1/spectator/ascii-map?lens={lens}&w=84&h=34{actor_param}"
        )) {
            self.ascii_map = Some(m);
        }
        if self.zoomed_region_id.is_some() {
            self.refresh_site();
        }
        if let Ok(ch) = self.get_json::<Vec<WorldEvent>>("/v1/spectator/chronicle?limit=60") {
            self.chronicle = ch;
        }
        if let Ok(th) = self.get_json::<Vec<ThoughtRecord>>("/v1/spectator/thoughts?limit=40") {
            self.thoughts = th;
        }
        if let Some(aid) = self.selected_actor_id() {
            if let Ok(d) = self.get_json::<EpistemicDiffReport>(&format!("/v1/spectator/epistemic-diff?actor=e{aid}")) {
                self.diff = Some(d);
            }
        }
    }
}

fn parse_hex_color(s: &str) -> Color {
    let hex = s.trim_start_matches('#');
    if hex.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            return Color::Rgb(r, g, b);
        }
    }
    Color::Gray
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.token.is_empty() {
        eprintln!("error: provide --token <gm_token> or set SILT_GM_TOKEN");
        std::process::exit(2);
    }

    let mut app = TuiApp::new(args.server, args.token);
    app.refresh();

    enable_raw_mode()?;
    let mut out = stdout();
    out.execute(EnterAlternateScreen)?;
    let backend = ratatui::backend::CrosstermBackend::new(out);
    let mut terminal = Terminal::new(backend)?;

    let refresh_every = Duration::from_millis(args.refresh_ms.max(250));
    let mut last_refresh = Instant::now();

    let res = run_loop(&mut terminal, &mut app, refresh_every, &mut last_refresh);

    disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}

fn run_loop(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    app: &mut TuiApp,
    refresh_every: Duration,
    last_refresh: &mut Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        terminal.draw(|f| draw_ui(f, app))?;

        if last_refresh.elapsed() >= refresh_every {
            app.refresh();
            *last_refresh = Instant::now();
        }

        if event::poll(Duration::from_millis(120))? {
            if let Event::Key(k) = event::read()? {
                if k.kind != KeyEventKind::Press {
                    continue;
                }
                match k.code {
                    KeyCode::Char('q') => return Ok(()),
                    KeyCode::Char('r') => {
                        app.refresh();
                        *last_refresh = Instant::now();
                    }
                    KeyCode::Tab => app.right_tab = app.right_tab.next(),
                    KeyCode::Char('l') => {
                        app.lens_idx = (app.lens_idx + 1) % LENSES.len();
                        app.refresh();
                    }
                    KeyCode::Char('p') => {
                        let paused = app
                            .world
                            .as_ref()
                            .and_then(|w| w["paused"].as_bool())
                            .unwrap_or(true);
                        app.post_clock(if paused { "resume" } else { "pause" }, None);
                    }
                    KeyCode::Char('s') => app.post_clock("step", Some(1)),
                    KeyCode::Char('S') => app.post_clock("step", Some(10)),
                    KeyCode::Char('j') | KeyCode::Down => {
                        app.selected_actor_idx = app.selected_actor_idx.saturating_add(1);
                        app.refresh();
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        app.selected_actor_idx = app.selected_actor_idx.saturating_sub(1);
                        app.refresh();
                    }
                    KeyCode::Char('n') => app.cycle_region(true),
                    KeyCode::Char('N') => app.cycle_region(false),
                    KeyCode::Char('z') | KeyCode::Enter => app.toggle_zoom(),
                    KeyCode::Esc => {
                        if app.zoomed_region_id.is_some() {
                            app.zoomed_region_id = None;
                            app.ascii_site = None;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn draw_ui(f: &mut ratatui::Frame, app: &TuiApp) {
    let digest_h = if f.area().height >= 36 { 5 } else { 4 };
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(digest_h),
            Constraint::Min(10),
        ])
        .split(f.area());

    let (title_line, paused_tag) = if let Some(w) = &app.world {
        let wid = w["world_id"].as_str().unwrap_or("?");
        let tick = w["tick"].as_u64().unwrap_or(0);
        let season = w["season"].as_str().unwrap_or("?");
        let paused = w["paused"].as_bool().unwrap_or(false);
        (
            format!(" SILT & SEAL | {wid} | t{tick} | {season} | [p]ause [s/S]+1/+10 [l]ens [j/k]actor [n/N]reg [z/Enter]zoom [Esc]back [Tab]view [q]uit "),
            if paused { "PAUSED" } else { "LIVE" },
        )
    } else {
        (
            format!(
                " SILT & SEAL | connecting to {} | err={:?} | [r]etry [q]uit ",
                app.base, app.last_error
            ),
            "OFFLINE",
        )
    };

    let header = Paragraph::new(Line::from(vec![
        Span::styled(title_line, Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
        Span::styled(
            format!(" [{paused_tag}] "),
            Style::default().fg(if paused_tag == "LIVE" { Color::Green } else { Color::Red }),
        ),
    ]))
    .block(Block::default().borders(Borders::ALL));
    f.render_widget(header, root[0]);

    // Top Situation Digest + Crises strip
    let max_digest = (digest_h.saturating_sub(2)) as usize;
    let crisis_count = app
        .world
        .as_ref()
        .and_then(|w| w["crises"].as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let digest_title = if crisis_count > 0 {
        format!("Situation Digest · ⚠ {crisis_count} Active Crises")
    } else {
        "Situation Digest · Basin Stable".to_string()
    };
    let digest_lines: Vec<Line> = app
        .world
        .as_ref()
        .and_then(|w| w["situation_digest"].as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .take(max_digest)
                .map(|s| {
                    Line::from(vec![
                        Span::styled(" • ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
                        Span::raw(s.to_string()),
                    ])
                })
                .collect()
        })
        .unwrap_or_else(|| vec![Line::from(" Awaiting live situation digest...")]);
    let digest_widget = Paragraph::new(digest_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(digest_title)
            .border_style(Style::default().fg(if crisis_count > 0 { Color::LightRed } else { Color::DarkGray })),
    );
    f.render_widget(digest_widget, root[1]);

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(root[2]);

    let left = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(body[0]);

    // Factions + Live Activity table
    let mut actor_rows = Vec::new();
    if let Some(actors) = app.world.as_ref().and_then(|w| w["actors"].as_array()) {
        let sel = app.selected_actor_idx.min(actors.len().saturating_sub(1));
        for (i, a) in actors.iter().enumerate() {
            let style = if i == sel {
                Style::default().fg(Color::Black).bg(Color::Yellow)
            } else {
                Style::default()
            };
            let act_state = a["activity"]["state"].as_str().unwrap_or("idle");
            actor_rows.push(
                Row::new(vec![
                    Cell::from(format!("e{}", a["id"].as_u64().unwrap_or(0))),
                    Cell::from(a["name"].as_str().unwrap_or("?").to_string()),
                    Cell::from(a["region_count"].as_u64().unwrap_or(0).to_string()),
                    Cell::from(act_state.to_string()),
                ])
                .style(style),
            );
        }
    }
    let actors_tbl = Table::new(
        actor_rows,
        [
            Constraint::Length(6),
            Constraint::Min(14),
            Constraint::Length(4),
            Constraint::Length(9),
        ],
    )
    .header(Row::new(["ID", "Actor", "Reg", "Mind"]).style(Style::default().fg(Color::Cyan)))
    .block(Block::default().borders(Borders::ALL).title("Factions (j/k)"));
    f.render_widget(actors_tbl, left[0]);

    // Dense Regions table with POP, $FD, sparklines & selection highlight
    let mut reg_rows = Vec::new();
    if let Some(regions) = app.world.as_ref().and_then(|w| w["regions"].as_array()) {
        let sel_reg = app.selected_region_idx.min(regions.len().saturating_sub(1));
        for (i, r) in regions.iter().enumerate() {
            let pop_str = r["pop_total"]
                .as_i64()
                .or_else(|| r["measured"]["pop.total"]["val"].as_i64())
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into());
            let mkt_fd = r["market"]["food_price"]
                .as_f64()
                .or_else(|| r["measured"]["market.food_price"]["val"].as_f64())
                .map(|v| format!("${v:.1}"))
                .unwrap_or_else(|| "-".into());
            let food_days = r["measured"]["reported_food_days"]["val"]
                .as_i64()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into());
            let unrest = r["measured"]["unrest"]["val"]
                .as_f64()
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "-".into());
            let spark = r["spark_food"].as_str().unwrap_or("");
            let tail_spark: String = spark.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
            let style = if i == sel_reg {
                Style::default().fg(Color::Black).bg(Color::Cyan)
            } else {
                Style::default()
            };
            reg_rows.push(
                Row::new(vec![
                    Cell::from(format!("e{}", r["id"].as_u64().unwrap_or(0))),
                    Cell::from(r["name"].as_str().unwrap_or("?").to_string()),
                    Cell::from(pop_str),
                    Cell::from(mkt_fd),
                    Cell::from(food_days),
                    Cell::from(tail_spark),
                    Cell::from(unrest),
                ])
                .style(style),
            );
        }
    }
    let reg_tbl = Table::new(
        reg_rows,
        [
            Constraint::Length(4),
            Constraint::Min(9),
            Constraint::Length(5),
            Constraint::Length(5),
            Constraint::Length(3),
            Constraint::Length(6),
            Constraint::Length(4),
        ],
    )
    .header(Row::new(["ID", "Region", "POP", "$FD", "FD", "Trend", "Unr"]).style(Style::default().fg(Color::Cyan)))
    .block(Block::default().borders(Borders::ALL).title("Regions Matrix (n/N, z/Enter zoom)"));
    f.render_widget(reg_tbl, left[1]);

    // Right panel: Shared DF/Qud Glyph Map (Macro or 72x28 Local Site Zoom) OR Chronicle / Thoughts / Diff
    let title = if app.right_tab == RightTab::Map {
        if let Some(rid) = app.zoomed_region_id {
            let rname = app.region_name_by_id(rid);
            format!("Local Site Zoom: World > e{rid} {rname} [72x28] [n/N]region [Esc/z]back")
        } else {
            app.right_tab.title(app.current_lens())
        }
    } else {
        app.right_tab.title(app.current_lens())
    };
    if app.right_tab == RightTab::Map {
        let mut lines = Vec::new();
        let active_grid = if app.zoomed_region_id.is_some() {
            app.ascii_site.as_ref()
        } else {
            app.ascii_map.as_ref()
        };
        if let Some(m) = active_grid {
            let _ = (m.width, m.height, &m.lens);
            for row in &m.rows {
                let spans: Vec<Span> = row
                    .iter()
                    .map(|c| {
                        Span::styled(
                            c.ch.to_string(),
                            Style::default()
                                .fg(parse_hex_color(&c.fg))
                                .bg(parse_hex_color(&c.bg)),
                        )
                    })
                    .collect();
                lines.push(Line::from(spans));
            }
        } else if app.zoomed_region_id.is_some() {
            lines.push(Line::from("Awaiting /v1/spectator/ascii-site..."));
        } else {
            lines.push(Line::from("Awaiting /v1/spectator/ascii-map..."));
        }
        let map_widget = Paragraph::new(lines)
            .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(map_widget, body[1]);
        return;
    }

    let items: Vec<ListItem> = match app.right_tab {
        RightTab::Map => Vec::new(),
        RightTab::Chronicle => app
            .chronicle
            .iter()
            .rev()
            .take(32)
            .map(|ev| {
                let col = match ev.chronicle_tier {
                    ChronicleTier::Historic => Color::Yellow,
                    ChronicleTier::Notable => Color::Cyan,
                    _ => Color::Gray,
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!("t{:>4} ", ev.tick), Style::default().fg(Color::DarkGray)),
                    Span::styled(format!("{:?} ", ev.kind), Style::default().fg(col)),
                    Span::raw(format!("e{}", ev.primary_entity.0)),
                ]))
            })
            .collect(),
        RightTab::Thoughts => app
            .thoughts
            .iter()
            .rev()
            .take(25)
            .map(|t| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("t{} e{}: ", t.tick, t.actor_id.0), Style::default().fg(Color::Yellow)),
                    Span::raw(t.body.clone()),
                ]))
            })
            .collect(),
        RightTab::Diff => app
            .diff
            .as_ref()
            .map(|d| {
                d.discrepancies
                    .iter()
                    .filter(|x| x.category != EpistemicDiffCategory::Blind)
                    .take(35)
                    .map(|x| {
                        let col = if x.category == EpistemicDiffCategory::Deceived {
                            Color::Red
                        } else {
                            Color::Yellow
                        };
                        let motive = x
                            .deception
                            .as_ref()
                            .map(|tr| format!(" [{:?}] {}", tr.motive, tr.summary))
                            .unwrap_or_default();
                        ListItem::new(Line::from(vec![
                            Span::styled(format!("{:?} ", x.category), Style::default().fg(col)),
                            Span::raw(format!("e{} {}:{}", x.entity_id.0, x.field, motive)),
                        ]))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };

    let right_list = List::new(items).block(Block::default().borders(Borders::ALL).title(title));
    f.render_widget(right_list, body[1]);
}
