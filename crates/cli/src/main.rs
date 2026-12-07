use clap::{Parser, Subcommand, ValueEnum};
use protocol::*;
use serde::Serialize;
use std::collections::BTreeMap;
use std::process::ExitCode;

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Yaml,
    Json,
    Tsv,
}

#[derive(Parser, Debug)]
#[command(
    name = "silt",
    about = "Silt & Seal BYOA CLI for AI agents and operators",
    disable_help_subcommand = true
)]
struct Cli {
    #[arg(long, global = true, env = "SILT_SERVER", default_value = "http://127.0.0.1:7840")]
    server: String,

    #[arg(long, global = true, env = "SILT_TOKEN", default_value = "")]
    token: String,

    #[arg(long, global = true, env = "SILT_FORMAT", value_enum, default_value_t = OutputFormat::Yaml)]
    format: OutputFormat,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Executive snapshot: tick, season, alerts, unread couriers, decree budget
    Status,
    /// Execute a SiltLang program (queries, reductions, actions, policies, agenda)
    X {
        /// Semicolon-separated SiltLang program string
        program: String,
    },
    /// Compaction-safe Royal Agenda (working brief persisted across wake-ups)
    Agenda {
        #[command(subcommand)]
        sub: AgendaSub,
    },
    /// Known world geography
    Map {
        #[command(subcommand)]
        sub: MapSub,
    },
    /// Epistemic dossier for any entity (e.g. e1)
    Inspect {
        id: String,
    },
    /// Reported resource stocks, caravans, and armies
    Ledger {
        #[command(subcommand)]
        sub: LedgerSub,
    },
    /// Regional estates and named court officials
    Court {
        #[command(subcommand)]
        sub: CourtSub,
    },
    /// Physicalized civilizational memory (Archives & Treatises)
    Archive {
        #[command(subcommand)]
        sub: ArchiveSub,
    },
    /// Declarative Policy DSL rules
    Policy {
        #[command(subcommand)]
        sub: PolicySub,
    },
    /// Submit an explicit physical order: silt order <verb> key=val ...
    Order {
        verb: String,
        #[arg(trailing_var_arg = true)]
        kv: Vec<String>,
    },
    /// Physical pure-prose diplomatic couriers
    Courier {
        #[command(subcommand)]
        sub: CourierSub,
    },
    /// Log a private reflection streamed to the human Spectator UI
    Thought {
        body: String,
    },
    /// On-demand terse schema/symptom/verb help
    Help {
        topic: Option<String>,
    },
    /// Long-poll until server issues a WakeTicket for this actor
    Wait {
        #[arg(long, default_value_t = 30)]
        timeout: u64,
    },
    /// Game Master / Spectator commands (requires GM token)
    Gm {
        #[command(subcommand)]
        sub: GmSub,
    },
}

#[derive(Subcommand, Debug)]
enum AgendaSub {
    Show,
    Set {
        #[arg(long)]
        doing: String,
        #[arg(long, default_value = "")]
        why: String,
        #[arg(long, default_value = "")]
        next: String,
    },
    Clear,
}

#[derive(Subcommand, Debug)]
enum MapSub {
    Regions,
    Routes,
}

#[derive(Subcommand, Debug)]
enum LedgerSub {
    Stocks,
    Caravans,
    Armies,
}

#[derive(Subcommand, Debug)]
enum CourtSub {
    Estates,
    Chars,
}

#[derive(Subcommand, Debug)]
enum ArchiveSub {
    List {
        #[arg(long)]
        tag: Option<String>,
    },
    Read {
        entry_id: String,
    },
    Search {
        query: String,
        #[arg(long, default_value_t = 8)]
        limit: usize,
    },
    Write {
        entry_id: String,
        #[arg(long)]
        site: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        tags: String,
        #[arg(long)]
        body: String,
    },
}

#[derive(Subcommand, Debug)]
enum PolicySub {
    List,
    Schema,
    Validate {
        #[arg(long)]
        inline: String,
    },
    Set {
        #[arg(long)]
        inline: String,
    },
    Rm {
        name: String,
    },
}

#[derive(Subcommand, Debug)]
enum CourierSub {
    Inbox {
        #[arg(long, default_value_t = false)]
        unread: bool,
    },
    Read {
        id: String,
    },
    Send {
        #[arg(long)]
        to: String,
        #[arg(long)]
        subject: String,
        #[arg(long)]
        body: String,
        #[arg(long)]
        attach: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum GmSub {
    State,
    Pause,
    Resume,
    Step {
        #[arg(default_value_t = 1)]
        steps: u64,
    },
    Speed {
        tick_ms: u64,
    },
    Diff {
        actor: String,
    },
    Thoughts {
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    Chronicle {
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    Inject {
        kind: String,
        #[arg(long)]
        region: Option<String>,
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        text: Option<String>,
    },
}

struct Client {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl Client {
    fn new(server: &str, token: &str) -> Self {
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build();
        Self {
            base: server.trim_end_matches('/').to_string(),
            token: token.to_string(),
            agent: cfg.into(),
        }
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, u8> {
        let url = format!("{}{}", self.base, path);
        let resp = self
            .agent
            .get(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .call();
        handle_response(resp)
    }

    fn post_json<B: Serialize, T: serde::de::DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, u8> {
        let url = format!("{}{}", self.base, path);
        let resp = self
            .agent
            .post(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(body);
        handle_response(resp)
    }

    fn delete_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, u8> {
        let url = format!("{}{}", self.base, path);
        let resp = self
            .agent
            .delete(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .call();
        handle_response(resp)
    }
}

fn handle_response<T: serde::de::DeserializeOwned>(
    res: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, u8> {
    let mut resp = match res {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: server unreachable: {e}");
            return Err(5);
        }
    };
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if (200..300).contains(&status) {
        serde_json::from_str::<T>(&text).map_err(|e| {
            eprintln!("error: invalid server JSON: {e}\nraw: {text}");
            5u8
        })
    } else {
        if let Ok(api_err) = serde_json::from_str::<ApiErrorBody>(&text) {
            eprintln!("error ({}): {}", api_err.code, api_err.message);
        } else {
            eprintln!("error (HTTP {status}): {text}");
        }
        Err(match status {
            400 => 2,
            429 => 3,
            401 | 403 | 404 => 4,
            _ => 5,
        })
    }
}

fn emit<T: Serialize>(fmt: OutputFormat, value: &T) {
    match fmt {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(value).unwrap());
        }
        OutputFormat::Yaml | OutputFormat::Tsv => {
            print!("{}", serde_yaml::to_string(value).unwrap());
        }
    }
}

fn parse_entity(s: &str) -> Result<EntityId, u8> {
    let trimmed = s.trim();
    let num = trimmed.strip_prefix('e').unwrap_or(trimmed);
    num.parse::<u64>().map(EntityId).map_err(|_| {
        eprintln!("error: invalid entity id '{s}' (expected e.g. e1)");
        2u8
    })
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn parse_kv_params(pairs: &[String]) -> Result<BTreeMap<String, FieldValue>, u8> {
    let mut map = BTreeMap::new();
    for item in pairs {
        let Some((k, v)) = item.split_once('=') else {
            eprintln!("error: expected key=value argument, got '{item}'");
            return Err(2);
        };
        let fv = if let Some(rest) = v.strip_prefix('e') {
            if let Ok(id) = rest.parse::<u64>() {
                FieldValue::Entity(EntityId(id))
            } else {
                FieldValue::Text(v.to_string())
            }
        } else if let Ok(i) = v.parse::<i64>() {
            FieldValue::Int(i)
        } else if let Ok(f) = v.parse::<f64>() {
            FieldValue::Float(f)
        } else if v.eq_ignore_ascii_case("true") {
            FieldValue::Bool(true)
        } else if v.eq_ignore_ascii_case("false") {
            FieldValue::Bool(false)
        } else {
            FieldValue::Text(v.to_string())
        };
        map.insert(k.to_string(), fv);
    }
    Ok(map)
}

fn run(cli: Cli) -> Result<(), u8> {
    let client = Client::new(&cli.server, &cli.token);
    match cli.cmd {
        Cmd::Status => {
            let st: ActorStatusResponse = client.get_json("/v1/actor/status")?;
            emit(cli.format, &st);
        }
        Cmd::X { program } => {
            let resp: SiltLangExecResponse =
                client.post_json("/v1/actor/exec", &SiltLangExecRequest { program })?;
            let any_err = resp.results.iter().any(|r| !r.ok);
            if cli.format == OutputFormat::Json {
                emit(cli.format, &resp);
            } else if resp.results.len() == 1 {
                let r = &resp.results[0];
                if r.ok {
                    println!("{}", r.output);
                } else {
                    eprintln!("ERR [{}]: {}", r.stmt, r.output);
                }
            } else {
                for r in &resp.results {
                    let tag = if r.ok { "OK" } else { "ERR" };
                    println!(">> [{tag}] {}", r.stmt);
                    println!("{}", r.output);
                }
            }
            if any_err {
                return Err(2);
            }
        }
        Cmd::Agenda { sub } => match sub {
            AgendaSub::Show => {
                let resp: RoyalAgendaResponse = client.get_json("/v1/actor/agenda")?;
                emit(cli.format, &resp);
            }
            AgendaSub::Set { doing, why, next } => {
                let resp: RoyalAgendaResponse = client.post_json(
                    "/v1/actor/agenda",
                    &RoyalAgendaUpdateRequest {
                        clear: false,
                        doing,
                        why,
                        next,
                    },
                )?;
                emit(cli.format, &resp);
            }
            AgendaSub::Clear => {
                let resp: RoyalAgendaResponse = client.post_json(
                    "/v1/actor/agenda",
                    &RoyalAgendaUpdateRequest {
                        clear: true,
                        ..Default::default()
                    },
                )?;
                emit(cli.format, &resp);
            }
        },
        Cmd::Map { sub } => {
            let m: MapResponse = client.get_json("/v1/actor/map")?;
            match (cli.format, sub) {
                (OutputFormat::Tsv, MapSub::Regions) => {
                    println!("id\tname\tbasin\tctrl\tfood_days\tep\tsymptoms");
                    for r in &m.regions {
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            r.id,
                            r.name,
                            r.basin_id,
                            r.controller.map(|c| c.to_string()).unwrap_or_else(|| "-".into()),
                            r.food_days.map(|d| d.to_string()).unwrap_or_else(|| "?".into()),
                            r.ep_stamp.as_deref().unwrap_or("ep:blind"),
                            r.symptoms.join(",")
                        );
                    }
                }
                (OutputFormat::Tsv, MapSub::Routes) => {
                    println!("id\tfrom\tto\tkind\tticks\thazard");
                    for r in &m.routes {
                        println!(
                            "{}\t{}\t{}\t{:?}\t{}\t{}",
                            r.id,
                            r.from_region,
                            r.to_region,
                            r.route_kind,
                            r.base_travel_ticks,
                            r.hazard.map(|h| format!("{h:.2}")).unwrap_or_else(|| "?".into())
                        );
                    }
                }
                (_, MapSub::Regions) => emit(cli.format, &m.regions),
                (_, MapSub::Routes) => emit(cli.format, &m.routes),
            }
        }
        Cmd::Inspect { id } => {
            let resp: InspectResponse = client.get_json(&format!("/v1/actor/inspect/{id}"))?;
            emit(cli.format, &resp);
        }
        Cmd::Ledger { sub } => {
            let l: LedgerResponse = client.get_json("/v1/actor/ledger")?;
            match (cli.format, sub) {
                (OutputFormat::Tsv, LedgerSub::Stocks) => {
                    println!("region\tname\tfood\twater\tsalvage\tspores\tdays\tep");
                    for s in &l.stocks {
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            s.region_id,
                            s.region_name,
                            s.food.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                            s.water.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                            s.salvage.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                            s.spores.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                            s.food_days.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                            s.ep_stamp
                        );
                    }
                }
                (_, LedgerSub::Stocks) => emit(cli.format, &l.stocks),
                (_, LedgerSub::Caravans) => emit(cli.format, &l.caravans),
                (_, LedgerSub::Armies) => emit(cli.format, &l.armies),
            }
        }
        Cmd::Court { sub } => {
            let c: CourtResponse = client.get_json("/v1/actor/court")?;
            match sub {
                CourtSub::Estates => emit(cli.format, &c.estates),
                CourtSub::Chars => emit(cli.format, &c.characters),
            }
        }
        Cmd::Archive { sub } => match sub {
            ArchiveSub::List { tag } => {
                let path = match tag {
                    Some(t) => format!("/v1/actor/archives?tag={t}"),
                    None => "/v1/actor/archives".to_string(),
                };
                let resp: ArchiveListResponse = client.get_json(&path)?;
                if cli.format == OutputFormat::Tsv {
                    println!("entry_id\tsite\tkind\tclarity\ttags\ttitle");
                    for e in &resp.entries {
                        println!(
                            "{}\t{}\t{:?}\t{:.2}\t{}\t{}",
                            e.entry_id,
                            e.site_id,
                            e.kind,
                            e.clarity,
                            e.tags.join(","),
                            e.title
                        );
                    }
                } else {
                    emit(cli.format, &resp);
                }
            }
            ArchiveSub::Read { entry_id } => {
                let resp: ArchiveReadResponse =
                    client.get_json(&format!("/v1/actor/archives/{entry_id}"))?;
                emit(cli.format, &resp);
            }
            ArchiveSub::Search { query, limit } => {
                let path = format!(
                    "/v1/actor/archives/search?q={}&limit={limit}",
                    url_encode(&query)
                );
                let resp: ArchiveSearchResponse = client.get_json(&path)?;
                if cli.format == OutputFormat::Tsv {
                    println!("entry_id\tsite\tclarity\tscore\ttitle\tsnippet");
                    for h in &resp.hits {
                        println!(
                            "{}\t{}\t{:.2}\t{:.3}\t{}\t{}",
                            h.entry_id, h.site_id, h.clarity, h.score, h.title, h.snippet
                        );
                    }
                } else {
                    emit(cli.format, &resp);
                }
            }
            ArchiveSub::Write {
                entry_id,
                site,
                title,
                tags,
                body,
            } => {
                let req = ArchiveWriteRequest {
                    site_id: parse_entity(&site)?,
                    entry_id,
                    tags: tags
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                    title,
                    body,
                };
                let resp: OrderSubmitResponse = client.post_json("/v1/actor/archives", &req)?;
                emit(cli.format, &resp);
            }
        },
        Cmd::Policy { sub } => match sub {
            PolicySub::List => {
                let resp: PolicyListResponse = client.get_json("/v1/actor/policies")?;
                emit(cli.format, &resp);
            }
            PolicySub::Schema => {
                let s: SchemaHelpResponse = client.get_json("/v1/actor/schema")?;
                emit(
                    cli.format,
                    &serde_json::json!({
                        "syntax": "POLICY <name> PRIORITY <int> COOLDOWN <int> SCOPE own.regions|border.routes WHERE <cond> DO <action>, alert(HIGH, \"tag\")",
                        "example": "POLICY drought_watch PRIORITY 20 COOLDOWN 10 SCOPE own.regions WHERE reported_food_days < 20 OR has_symptom(\"soil_crust_white\") DO set_ration(0.7), alert(HIGH, \"drought\")",
                        "predicates": s.policy_predicates,
                        "actions": s.policy_actions,
                        "metrics": s.metrics,
                    }),
                );
            }
            PolicySub::Validate { inline } => {
                let resp: PolicyValidateResponse =
                    client.post_json("/v1/actor/policies/validate", &PolicySourceRequest { source: inline })?;
                emit(cli.format, &resp);
                if !resp.valid {
                    return Err(2);
                }
            }
            PolicySub::Set { inline } => {
                let resp: PolicyValidateResponse =
                    client.post_json("/v1/actor/policies", &PolicySourceRequest { source: inline })?;
                emit(cli.format, &resp);
            }
            PolicySub::Rm { name } => {
                let resp: serde_json::Value = client.delete_json(&format!("/v1/actor/policies/{name}"))?;
                emit(cli.format, &resp);
            }
        },
        Cmd::Order { verb, kv } => {
            let params = parse_kv_params(&kv)?;
            let resp: OrderSubmitResponse =
                client.post_json("/v1/actor/orders", &OrderSubmitRequest { verb, params })?;
            emit(cli.format, &resp);
        }
        Cmd::Courier { sub } => match sub {
            CourierSub::Inbox { unread } => {
                let path = if unread {
                    "/v1/actor/couriers?unread=true"
                } else {
                    "/v1/actor/couriers"
                };
                let resp: CourierInboxResponse = client.get_json(path)?;
                emit(cli.format, &resp);
            }
            CourierSub::Read { id } => {
                let resp: DeliveredCourier = client.get_json(&format!("/v1/actor/couriers/{id}"))?;
                emit(cli.format, &resp);
            }
            CourierSub::Send {
                to,
                subject,
                body,
                attach,
            } => {
                let req = CourierSendRequest {
                    to_actor: parse_entity(&to)?,
                    subject,
                    body,
                    attach_entry: attach,
                };
                let resp: OrderSubmitResponse = client.post_json("/v1/actor/couriers/send", &req)?;
                emit(cli.format, &resp);
            }
        },
        Cmd::Thought { body } => {
            let resp: ThoughtRecord =
                client.post_json("/v1/actor/thoughts", &ThoughtSubmitRequest { body })?;
            emit(cli.format, &resp);
        }
        Cmd::Help { topic } => {
            let s: SchemaHelpResponse = client.get_json("/v1/actor/schema")?;
            match topic.as_deref() {
                Some("sym") | Some("symptoms") | Some("symptom") => emit(cli.format, &s.symptoms),
                Some("orders") | Some("order") | Some("verbs") => emit(cli.format, &s.order_verbs),
                Some("policy") | Some("policies") | Some("dsl") => emit(
                    cli.format,
                    &serde_json::json!({
                        "syntax": "POLICY <name> PRIORITY <int> COOLDOWN <int> SCOPE own.regions|border.routes WHERE <cond> DO <action>, alert(HIGH, \"tag\")",
                        "example": "POLICY audit_gap PRIORITY 25 COOLDOWN 30 SCOPE own.regions WHERE report_age > 24 OR manifest_gap > 0.15 DO dispatch_auditor(), alert(HIGH, \"audit\")",
                        "predicates": s.policy_predicates,
                        "actions": s.policy_actions,
                        "metrics": s.metrics,
                    }),
                ),
                _ => emit(cli.format, &s),
            }
        }
        Cmd::Wait { timeout } => {
            let ticket: Option<WakeTicket> =
                client.get_json(&format!("/v1/actor/wait?timeout={timeout}"))?;
            emit(cli.format, &ticket);
        }
        Cmd::Gm { sub } => match sub {
            GmSub::State => {
                let st: SpectatorStateResponse = client.get_json("/v1/spectator/state")?;
                emit(cli.format, &st);
            }
            GmSub::Pause => {
                let r: serde_json::Value = client.post_json(
                    "/v1/gm/clock",
                    &GmClockRequest { action: "pause".into(), steps: None, tick_ms: None },
                )?;
                emit(cli.format, &r);
            }
            GmSub::Resume => {
                let r: serde_json::Value = client.post_json(
                    "/v1/gm/clock",
                    &GmClockRequest { action: "resume".into(), steps: None, tick_ms: None },
                )?;
                emit(cli.format, &r);
            }
            GmSub::Step { steps } => {
                let r: serde_json::Value = client.post_json(
                    "/v1/gm/clock",
                    &GmClockRequest { action: "step".into(), steps: Some(steps), tick_ms: None },
                )?;
                emit(cli.format, &r);
            }
            GmSub::Speed { tick_ms } => {
                let r: serde_json::Value = client.post_json(
                    "/v1/gm/clock",
                    &GmClockRequest { action: "set_tick_ms".into(), steps: None, tick_ms: Some(tick_ms) },
                )?;
                emit(cli.format, &r);
            }
            GmSub::Diff { actor } => {
                let d: EpistemicDiffReport =
                    client.get_json(&format!("/v1/spectator/epistemic-diff?actor={actor}"))?;
                emit(cli.format, &d);
            }
            GmSub::Thoughts { limit } => {
                let list: Vec<ThoughtRecord> =
                    client.get_json(&format!("/v1/spectator/thoughts?limit={limit}"))?;
                emit(cli.format, &list);
            }
            GmSub::Chronicle { limit } => {
                let list: Vec<WorldEvent> =
                    client.get_json(&format!("/v1/spectator/chronicle?limit={limit}"))?;
                emit(cli.format, &list);
            }
            GmSub::Inject {
                kind,
                region,
                from,
                to,
                text,
            } => {
                let req = GmInjectRequest {
                    kind,
                    region_id: region.as_deref().map(parse_entity).transpose()?,
                    from_actor: from.as_deref().map(parse_entity).transpose()?,
                    to_actor: to.as_deref().map(parse_entity).transpose()?,
                    text,
                };
                let r: serde_json::Value = client.post_json("/v1/gm/inject", &req)?;
                emit(cli.format, &r);
            }
        },
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => ExitCode::from(code),
    }
}
