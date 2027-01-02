use game_core::{Config, EnabledCategories, Group, Party, Protocol, Reason, Replay};
use game_sim::{
    DEFAULT_MAX_STEPS, DEFAULT_MAX_STEPS_GROUP_B, RecordMode, Task, run_batch, run_random,
};

#[test]
fn keyed_games_match_independent_runs_in_both_modes() {
    let tasks: Vec<_> = (5..=10)
        .map(|players| {
            Task::new(
                format!("table-{players}"),
                Config {
                    seed: Some(31),
                    ..Config::new(players)
                },
                Some(17),
                DEFAULT_MAX_STEPS,
            )
        })
        .collect();
    let mut reversed = tasks.clone();
    reversed.reverse();
    let serial = run_batch(tasks.clone(), 1, RecordMode::Summary).unwrap();
    let parallel = run_batch(reversed, 3, RecordMode::Full).unwrap();
    assert!(serial.records.is_empty());
    assert_eq!(serial.results.len(), 6);
    assert_eq!(parallel.results.len(), 6);
    for task in tasks {
        let single = run_random(task.spec.config, Some(17), DEFAULT_MAX_STEPS)
            .unwrap()
            .game;
        let row = &parallel.results[&task.id];
        let outcome = row.summary.outcome.unwrap();
        assert!(matches!(
            (outcome.winner, outcome.reason),
            (Party::Liberal, Reason::FiveLiberal | Reason::HitlerExecuted)
                | (Party::Fascist, Reason::SixFascist | Reason::HitlerElected)
        ));
        assert_eq!((row.seed, row.policy_seed), (31, 17));
        let compact = &serial.results[&task.id];
        assert!(compact.record_ref.is_none());
        for result in [row, compact] {
            assert_eq!(result.summary.length, single.position());
            assert_eq!(result.summary.outcome, single.outcome());
        }
        let text = &parallel.records[row.record_ref.as_ref().unwrap()];
        assert_eq!(text, &single.record().unwrap());
        let replay = Replay::load(text).unwrap();
        let pos = replay.position().min(32);
        assert_eq!(replay.at(pos).unwrap(), replay.from_start(pos).unwrap());
    }
}

#[test]
fn failed_tasks_keep_their_own_diagnostics_in_summary_mode() {
    let tasks = [
        ("ok", 7, DEFAULT_MAX_STEPS),
        ("limit", 5, 2),
        ("invalid", 4, DEFAULT_MAX_STEPS),
    ]
    .map(|(id, players, max_steps)| {
        Task::new(
            id,
            Config {
                seed: Some(11),
                ..Config::new(players)
            },
            Some(13),
            max_steps,
        )
    });
    let batch = run_batch(tasks.into(), 2, RecordMode::Summary).unwrap();
    assert_eq!(batch.results.len(), 1);
    assert!(batch.results["ok"].summary.outcome.is_some());
    let json = serde_json::to_value(batch).unwrap();
    assert_eq!(json["anomalies"]["invalid"]["actual"], "Players");
    let limit = &json["anomalies"]["limit"];
    assert_eq!(limit["seed"], 11);
    assert_eq!(limit["policy_seed"], 13);
    assert_eq!(limit["cause"], "StepLimit");
    assert!(limit["actual"].as_str().unwrap().starts_with("StepLimit"));
    let prefix = Replay::load(limit["record"].as_str().unwrap()).unwrap();
    assert_eq!(prefix.position(), 2);
    assert_eq!(prefix.at(2).unwrap().outcome(), None);
}

#[test]
fn duplicate_identifiers_cannot_overwrite_results() {
    let task = Task::new("x", Config::new(5), None, 1);
    assert!(run_batch(vec![task.clone(), task], 2, RecordMode::Full).is_err());
}

#[test]
fn group_b_batch_matches_single_runs_across_workers_orders_and_modes() {
    let ablated = Protocol {
        enabled_categories: EnabledCategories {
            policy_claim: true,
            power_claim: false,
            identity_claim: false,
            trust: true,
            challenge: false,
            deck_estimate: false,
            stance: false,
            proposal: false,
            inquiry: false,
            retract: true,
        },
        max_messages_per_phase: Some(2),
        ..Protocol::compact()
    };
    let cases = [
        ("b-5-compact", 5, Protocol::compact()),
        ("b-6-standard", 6, Protocol::standard()),
        ("b-7-relaxed", 7, Protocol::relaxed()),
        (
            "b-8-nospec",
            8,
            Protocol {
                legislation_spectator_rounds: 0,
                ..Protocol::compact()
            },
        ),
        ("b-9-ablated", 9, ablated),
        ("b-10-compact", 10, Protocol::compact()),
    ];
    let tasks: Vec<_> = cases
        .iter()
        .map(|(id, players, protocol)| {
            Task::new(
                *id,
                Config {
                    group: Group::B,
                    seed: Some(71),
                    protocol: Some(*protocol),
                    ..Config::new(*players)
                },
                Some(29),
                DEFAULT_MAX_STEPS_GROUP_B,
            )
        })
        .collect();
    let mut reversed = tasks.clone();
    reversed.reverse();
    let w1 = run_batch(tasks.clone(), 1, RecordMode::Summary).unwrap();
    let w2 = run_batch(tasks.clone(), 2, RecordMode::Full).unwrap();
    let w4 = run_batch(reversed, 4, RecordMode::Full).unwrap();
    assert!(w1.anomalies.is_empty() && w2.anomalies.is_empty() && w4.anomalies.is_empty());
    assert!(w1.records.is_empty());
    assert_eq!(w2.records, w4.records);
    for task in tasks {
        let single = run_random(task.spec.config, Some(29), DEFAULT_MAX_STEPS_GROUP_B)
            .unwrap()
            .game;
        assert!(single.is_terminal());
        let expected_record = single.record().unwrap();
        let r1 = &w1.results[&task.id];
        let r2 = &w2.results[&task.id];
        let r4 = &w4.results[&task.id];
        assert!(r1.record_ref.is_none());
        for row in [r1, r2, r4] {
            assert_eq!(row.summary.length, single.position());
            assert_eq!(row.summary.outcome, single.outcome());
            assert_eq!((row.seed, row.policy_seed), (71, 29));
        }
        assert_eq!(w2.records[&task.id], expected_record);
        assert_eq!(w4.records[&task.id], expected_record);
    }
}

#[test]
fn group_b_step_limit_anomaly_keeps_replayable_v2_record() {
    let task = Task::new(
        "b-limit",
        Config {
            group: Group::B,
            seed: Some(19),
            protocol: Some(Protocol::standard()),
            ..Config::new(7)
        },
        Some(23),
        15,
    );
    let batch = run_batch(vec![task], 1, RecordMode::Summary).unwrap();
    assert!(batch.results.is_empty());
    let json = serde_json::to_value(batch).unwrap();
    let limit = &json["anomalies"]["b-limit"];
    assert_eq!(limit["group"], "B");
    assert_eq!(limit["cause"], "StepLimit");
    assert_eq!(limit["position"], 15);
    assert_eq!(limit["seed"], 19);
    assert_eq!(limit["policy_seed"], 23);
    let record = limit["record"].as_str().unwrap();
    let header: serde_json::Value = serde_json::from_str(record.lines().next().unwrap()).unwrap();
    assert_eq!(header["version"], 2);
    let replay = Replay::load(record).unwrap();
    assert_eq!(replay.position(), 15);
    assert_eq!(replay.at(15).unwrap().outcome(), None);
}
