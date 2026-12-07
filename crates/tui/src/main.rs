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
use std::io::stdout;
use std::time::{Duration, Instant};

#[derive(Parser, Debug)]
#[command(name = "silt-tui", about = "Silt & Seal lightweight Ratatui spectator companion")]
struct Args {
    #[arg(long, env = "SILT_SERVER", default_value = "http://127.0.0.1:7840")]
    server: String,

    #[arg(long, env = "SILT_GM_TOKEN", default_value = "")]
    token: String,

    #[arg(long, default_value_t = 1500)]
    refresh_ms: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Chronicle,
    Thoughts,
    Diff,
}

impl RightTab {
    fn next(self) -> Self {
        match self {
            RightTab::Chronicle => RightTab::Thoughts,
            RightTab::Thoughts => RightTab::Diff,
            RightTab::Diff => RightTab::Chronicle,
        }
    }
    fn title(self) -> &'static str {
        match self {
            RightTab::Chronicle => "Chronicle [Tab]",
            RightTab::Thoughts => "Private Thoughts [Tab]",
            RightTab::Diff => "Truth vs Belief Diff [Tab]",
        }
    }
}

struct TuiApp {
    base: String,
    token: String,
    agent: ureq::Agent,
    world: Option<serde_json::Value>,
    chronicle: Vec<WorldEvent>,
    thoughts: Vec<ThoughtRecord>,
    diff: Option<EpistemicDiffReport>,
    selected_actor_idx: usize,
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
            chronicle: Vec::new(),
            thoughts: Vec::new(),
            diff: None,
            selected_actor_idx: 0,
            right_tab: RightTab::Chronicle,
            last_error: None,
        }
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
                    _ => {}
                }
            }
        }
    }
}

fn draw_ui(f: &mut ratatui::Frame, app: &TuiApp) {
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(10)])
        .split(f.area());

    let (title_line, paused_tag) = if let Some(w) = &app.world {
        let wid = w["world_id"].as_str().unwrap_or("?");
        let tick = w["tick"].as_u64().unwrap_or(0);
        let season = w["season"].as_str().unwrap_or("?");
        let paused = w["paused"].as_bool().unwrap_or(false);
        (
            format!(" SILT & SEAL | world={wid} | tick={tick} | season={season} | [p]ause [s]+1 [S]+10 [j/k]actor [Tab]view [q]uit "),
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

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(root[1]);

    let left = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(body[0]);

    // Factions table
    let mut actor_rows = Vec::new();
    if let Some(actors) = app.world.as_ref().and_then(|w| w["actors"].as_array()) {
        let sel = app.selected_actor_idx.min(actors.len().saturating_sub(1));
        for (i, a) in actors.iter().enumerate() {
            let style = if i == sel {
                Style::default().fg(Color::Black).bg(Color::Yellow)
            } else {
                Style::default()
            };
            actor_rows.push(
                Row::new(vec![
                    Cell::from(format!("e{}", a["id"].as_u64().unwrap_or(0))),
                    Cell::from(a["name"].as_str().unwrap_or("?").to_string()),
                    Cell::from(a["actor_kind"].as_str().unwrap_or("?").to_string()),
                    Cell::from(a["region_count"].as_u64().unwrap_or(0).to_string()),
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
            Constraint::Length(10),
            Constraint::Length(5),
        ],
    )
    .header(Row::new(["ID", "Actor", "Kind", "Regs"]).style(Style::default().fg(Color::Cyan)))
    .block(Block::default().borders(Borders::ALL).title("Factions (j/k)"));
    f.render_widget(actors_tbl, left[0]);

    // Regions table
    let mut reg_rows = Vec::new();
    if let Some(regions) = app.world.as_ref().and_then(|w| w["regions"].as_array()) {
        for r in regions {
            let food_days = r["measured"]["reported_food_days"]["val"]
                .as_i64()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into());
            let unrest = r["measured"]["unrest"]["val"]
                .as_f64()
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "-".into());
            let syms = r["symptoms"]
                .as_array()
                .map(|a| a.len().to_string())
                .unwrap_or_else(|| "0".into());
            reg_rows.push(Row::new(vec![
                Cell::from(format!("e{}", r["id"].as_u64().unwrap_or(0))),
                Cell::from(r["name"].as_str().unwrap_or("?").to_string()),
                Cell::from(food_days),
                Cell::from(unrest),
                Cell::from(syms),
            ]));
        }
    }
    let reg_tbl = Table::new(
        reg_rows,
        [
            Constraint::Length(5),
            Constraint::Min(14),
            Constraint::Length(5),
            Constraint::Length(6),
            Constraint::Length(4),
        ],
    )
    .header(Row::new(["ID", "Region", "Food", "Unr", "Sym"]).style(Style::default().fg(Color::Cyan)))
    .block(Block::default().borders(Borders::ALL).title("Regions (Truth)"));
    f.render_widget(reg_tbl, left[1]);

    // Right panel
    let items: Vec<ListItem> = match app.right_tab {
        RightTab::Chronicle => app
            .chronicle
            .iter()
            .rev()
            .take(30)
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

    let right_list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(app.right_tab.title()));
    f.render_widget(right_list, body[1]);
}
