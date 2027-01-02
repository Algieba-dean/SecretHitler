use game_core::{Config, Party, Reason, Replay};
use game_sim::{RecordMode, Task, run_batch, run_random};

#[test]
fn keyed_games_match_independent_runs_in_both_modes() {
    let tasks: Vec<_> = (5..=10)
        .map(|players| Task {
            id: format!("table-{players}"),
            config: Config {
                seed: Some(31),
                ..Config::new(players)
            },
            policy_seed: Some(17),
            max_steps: 512,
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
        let single = run_random(task.config, Some(17), 512).unwrap().game;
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
    let tasks =
        [("ok", 7, 512), ("limit", 5, 2), ("invalid", 4, 512)].map(|(id, players, max_steps)| {
            Task {
                id: id.into(),
                config: Config {
                    seed: Some(11),
                    ..Config::new(players)
                },
                policy_seed: Some(13),
                max_steps,
            }
        });
    let batch = run_batch(tasks.into(), 2, RecordMode::Summary).unwrap();
    assert_eq!(batch.results.len(), 1);
    assert!(batch.results["ok"].summary.outcome.is_some());
    let json = serde_json::to_value(batch).unwrap();
    assert_eq!(json["anomalies"]["invalid"]["actual"], "Players");
    let limit = &json["anomalies"]["limit"];
    assert_eq!(limit["seed"], 11);
    assert_eq!(limit["policy_seed"], 13);
    assert!(limit["actual"].as_str().unwrap().starts_with("StepLimit"));
    let prefix = Replay::load(limit["record"].as_str().unwrap()).unwrap();
    assert_eq!(prefix.position(), 2);
    assert_eq!(prefix.at(2).unwrap().outcome(), None);
}
#[test]
fn duplicate_identifiers_cannot_overwrite_results() {
    let task = Task {
        id: "x".into(),
        config: Config::new(5),
        policy_seed: None,
        max_steps: 1,
    };
    assert!(run_batch(vec![task.clone(), task], 2, RecordMode::Full).is_err());
}
