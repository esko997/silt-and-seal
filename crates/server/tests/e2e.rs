use protocol::*;
use server::build_router;
use server::state::AppState;
use std::collections::BTreeMap;

#[tokio::test]
async fn end_to_end_actor_gm_epistemic_redaction_and_wakeups() {
    let (state, bundle) = AppState::bootstrap("e2e_test", 1001, None, 1000, true).unwrap();
    let app = build_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");

    let server_task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let mut actor_iter = bundle.actors.values();
    let a1 = actor_iter.next().unwrap().clone();
    let a2 = actor_iter.next().unwrap().clone();
    let gm_token = bundle.gm_token.clone();

    let state_for_contact = state.clone();
    // Run blocking ureq HTTP calls on a dedicated thread so tokio runtime stays responsive
    let handle = tokio::task::spawn_blocking(move || {
        let cfg = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build();
        let client: ureq::Agent = cfg.into();

        // 1. Actor 1 checks status
        let mut r = client
            .get(&format!("{base}/v1/actor/status"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let st: ActorStatusResponse = r.body_mut().read_json().unwrap();
        assert_eq!(st.actor_id, a1.actor_id);
        assert!(!st.controlled_regions.is_empty());
        let first_reg = st.controlled_regions[0];

        // 2. Actor 1 validates & installs a valid Policy DSL rule
        let valid_policy = r#"POLICY drought_watch PRIORITY 15 COOLDOWN 5
            SCOPE own.regions WHERE reported_food_days < 25 OR has_symptom("soil_crust_white")
            DO set_ration(0.7), alert(HIGH, "drought_watch")"#;
        let mut r = client
            .post(&format!("{base}/v1/actor/policies"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .send_json(PolicySourceRequest {
                source: valid_policy.into(),
            })
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let pval: PolicyValidateResponse = r.body_mut().read_json().unwrap();
        assert!(pval.valid);

        // 3. Disallowed offensive Policy DSL action returns HTTP 400
        let r = client
            .post(&format!("{base}/v1/actor/policies"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .send_json(PolicySourceRequest {
                source: "POLICY bad SCOPE own.regions DO invade(\"north\")".into(),
            })
            .unwrap();
        assert_eq!(r.status().as_u16(), 400);

        // 4. Fog of First Contact: courier before contact returns HTTP 400; after contact returns 200
        let r = client
            .post(&format!("{base}/v1/actor/couriers/send"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .send_json(CourierSendRequest {
                to_actor: a2.actor_id,
                subject: "Pre-contact hail".into(),
                body: "Should be blocked before first contact.".into(),
                attach_entry: None,
            })
            .unwrap();
        assert_eq!(r.status().as_u16(), 400);

        {
            let mut rt = state_for_contact.inner.blocking_write();
            let a2_reg = rt.engine.world.graph.actor_regions(a2.actor_id)[0];
            rt.engine.world.record_first_contact(
                a1.actor_id,
                a2.actor_id,
                0,
                128,
                128,
                a2_reg,
                "E2E scout contact".into(),
            );
        }

        let r = client
            .post(&format!("{base}/v1/actor/couriers/send"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .send_json(CourierSendRequest {
                to_actor: a2.actor_id,
                subject: "Salt Truce".into(),
                body: "Let us open the central canal.".into(),
                attach_entry: None,
            })
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);

        let r = client
            .post(&format!("{base}/v1/actor/thoughts"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .send_json(ThoughtSubmitRequest {
                body: "Secretly planning to audit the border province next season.".into(),
            })
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);

        // 5. Actor 1 cannot access GM endpoints (403)
        let r = client
            .get(&format!("{base}/v1/spectator/state"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 403);

        // 6. GM steps 35 ticks forward (delivers courier, triggers periodic season wake-up, runs skimming!)
        let r = client
            .post(&format!("{base}/v1/gm/clock"))
            .header("Authorization", &format!("Bearer {gm_token}"))
            .send_json(GmClockRequest {
                action: "step".into(),
                steps: Some(35),
                tick_ms: None,
            })
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);

        // 7. Actor 2 receives the diplomatic courier in inbox
        let mut r = client
            .get(&format!("{base}/v1/actor/couriers?unread=true"))
            .header("Authorization", &format!("Bearer {}", a2.token))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let inbox: CourierInboxResponse = r.body_mut().read_json().unwrap();
        assert!(
            inbox.couriers.iter().any(|c| c.payload.subject == "Salt Truce"),
            "expected Salt Truce courier delivered to actor 2"
        );

        // 8. Actor 1 `wait` immediately returns the queued seasonal/interrupt WakeTicket
        let mut r = client
            .get(&format!("{base}/v1/actor/wait?timeout=2"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let ticket: Option<WakeTicket> = r.body_mut().read_json().unwrap();
        assert!(ticket.is_some(), "expected queued WakeTicket after 35 ticks");

        // 9. Actor 1 inspects own region: DeceptionTrace MUST always be redacted (None)
        let mut r = client
            .get(&format!("{base}/v1/actor/inspect/{first_reg}"))
            .header("Authorization", &format!("Bearer {}", a1.token))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let insp: InspectResponse = r.body_mut().read_json().unwrap();
        for rec in insp.fields.values() {
            assert!(
                rec.deception_trace.is_none(),
                "DeceptionTrace leaked into actor inspect response!"
            );
        }

        // 10. GM reads thoughts + epistemic diff
        let mut r = client
            .get(&format!("{base}/v1/spectator/thoughts"))
            .header("Authorization", &format!("Bearer {gm_token}"))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let thoughts: Vec<ThoughtRecord> = r.body_mut().read_json().unwrap();
        assert_eq!(thoughts.len(), 1);
        assert!(thoughts[0].body.contains("Secretly planning"));

        let mut r = client
            .get(&format!("{base}/v1/spectator/epistemic-diff?actor={}", a1.actor_id))
            .header("Authorization", &format!("Bearer {gm_token}"))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let diff: EpistemicDiffReport = r.body_mut().read_json().unwrap();
        assert_eq!(diff.actor_id, a1.actor_id);
        assert!(!diff.discrepancies.is_empty());

        // 11. Decree bandwidth rate-limit triggers HTTP 429 when an actor spams orders in one season
        let mut hit_429 = false;
        for _ in 0..10 {
            let mut params = BTreeMap::new();
            params.insert("region".into(), FieldValue::Entity(first_reg));
            params.insert("action".into(), FieldValue::Text("mix_ash".into()));
            let resp = client
                .post(&format!("{base}/v1/actor/orders"))
                .header("Authorization", &format!("Bearer {}", a1.token))
                .send_json(OrderSubmitRequest {
                    verb: "experiment".into(),
                    params,
                })
                .unwrap();
            if resp.status().as_u16() == 429 {
                hit_429 = true;
                break;
            }
        }
        assert!(hit_429, "expected HTTP 429 when exceeding seasonal decree bandwidth");
    });

    handle.await.unwrap();
    server_task.abort();
}

#[tokio::test]
async fn auto_pause_on_all_agents_offline_and_era_ended() {
    let (state, bundle) = AppState::bootstrap("autopause_test", 2026, None, 1000, false).unwrap();
    let app = build_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");

    let server_task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let actors: Vec<_> = bundle.actors.values().cloned().collect();
    let a1 = actors[0].clone();

    // 1. Report an error state for the only connected agent -> check_auto_pause pauses world
    let base_c = base.clone();
    let tok1 = a1.token.clone();
    tokio::task::spawn_blocking(move || {
        let client: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let r = client
            .post(&format!("{base_c}/v1/actor/activity"))
            .header("Authorization", &format!("Bearer {tok1}"))
            .send_json(serde_json::json!({ "state": "error", "detail": "ollama down" }))
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
    })
    .await
    .unwrap();

    {
        let mut rt = state.inner.write().await;
        assert!(rt.check_auto_pause_locked(), "expected auto-pause when all tracked agents errored");
        assert!(rt.paused);
        assert_eq!(rt.pause_reason.as_deref(), Some("all_agents_offline"));
    }

    // 2. Fresh healthy heartbeat automatically resumes the world!
    let base_c2 = base.clone();
    let tok1b = a1.token.clone();
    tokio::task::spawn_blocking(move || {
        let client: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let r = client
            .post(&format!("{base_c2}/v1/actor/activity"))
            .header("Authorization", &format!("Bearer {tok1b}"))
            .send_json(serde_json::json!({ "state": "sleeping", "detail": "back online" }))
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
    })
    .await
    .unwrap();

    {
        let rt = state.inner.read().await;
        assert!(!rt.paused, "expected auto-resume when agent heartbeat restored");
        assert!(rt.pause_reason.is_none());
    }

    // 3. All actors fallen -> era_ended auto-pause
    {
        let mut rt = state.inner.write().await;
        for a in rt.engine.world.graph.actors.values_mut() {
            a.active = false;
        }
        assert!(rt.check_auto_pause_locked(), "expected era_ended auto-pause");
        assert!(rt.paused);
        assert_eq!(rt.pause_reason.as_deref(), Some("era_ended"));
    }

    server_task.abort();
}
