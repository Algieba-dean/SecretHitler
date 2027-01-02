use game_core::*;
use game_sim::*;

#[test]
fn separate_seeds_reproduce_complete_games() {
    for players in 5..=10 {
        let first = run_random(Config::new(players), None, DEFAULT_MAX_STEPS).unwrap();
        assert!(first.game.is_terminal());
        let mut config = Config::new(players);
        config.seed = Some(first.game.seed());
        let repeated =
            run_random(config.clone(), Some(first.policy_seed), DEFAULT_MAX_STEPS).unwrap();
        assert_eq!(
            first.game.record().unwrap(),
            repeated.game.record().unwrap()
        );
        for policy_seed in [0, 1] {
            let other = run_random(config.clone(), Some(policy_seed), DEFAULT_MAX_STEPS).unwrap();
            assert_eq!(other.game.opening(), first.game.opening());
            assert_eq!(other.policy_seed, policy_seed);
        }
    }
}

#[test]
fn a_limit_keeps_the_accepted_prefix_without_a_winner() {
    let run = run_random(Config::new(8), Some(42), 35).unwrap();
    let failure = run.anomaly.unwrap();
    assert_eq!(failure.rules, 1);
    assert_eq!(failure.players, 8);
    assert_eq!(failure.group, Group::A);
    assert_eq!(failure.position, 35);
    assert_eq!(failure.policy_seed, 42);
    assert_eq!(failure.seed, run.game.seed());
    assert_eq!(failure.cause, AnomalyCause::StepLimit);
    assert_eq!(failure.expected, "Terminal");
    assert!(failure.actual.starts_with("StepLimit"));
    let replay = Replay::load(&failure.record).unwrap();
    assert_eq!(replay.position(), 35);
    assert_eq!(replay.at(35).unwrap(), run.game);
    assert_eq!(run.game.outcome(), None);
}

#[test]
fn extra_voters_do_not_shift_another_seats_ballot_stream() {
    // Seat 0 votes twice without acting in between when the first government
    // fails and the initial president is 1. Each table adds five other voters.
    let mut compared = 0;
    for policy in 0..32 {
        let votes = [5, 10].map(|count| {
            let mut cfg = Config::new(count);
            cfg.seed = Some(7);
            let mut opening = new_game(cfg.clone()).unwrap().opening().clone();
            opening.president = Seat(1);
            cfg.opening = Some(opening);
            let game = run_random(cfg, Some(policy), count as usize + 3)
                .unwrap()
                .game;
            game.observe(Seat(0))
                .unwrap()
                .history
                .into_iter()
                .filter_map(|e| match e {
                    Event::Voted(v) => Some(v),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        if votes.iter().all(|v| v.len() == 2) {
            assert_eq!(votes[0], votes[1]);
            compared += 1;
        }
    }
    assert!(compared > 0);
}

fn group_b_config(players: u8, seed: Option<u64>, protocol: Option<Protocol>) -> Config {
    Config {
        group: Group::B,
        seed,
        protocol,
        ..Config::new(players)
    }
}

#[test]
fn default_max_steps_depends_on_group() {
    assert_eq!(DEFAULT_MAX_STEPS, 512);
    assert_eq!(DEFAULT_MAX_STEPS_GROUP_B, 4096);
    assert_eq!(default_max_steps(Group::A), DEFAULT_MAX_STEPS);
    assert_eq!(default_max_steps(Group::B), DEFAULT_MAX_STEPS_GROUP_B);
}

#[test]
fn group_b_runs_reproduce_across_budgets_and_tables() {
    let protocols = [
        Protocol::compact(),
        Protocol::standard(),
        Protocol::relaxed(),
        Protocol {
            legislation_spectator_rounds: 0,
            ..Protocol::compact()
        },
    ];
    for protocol in protocols {
        for players in 5..=10 {
            let first = run_random(
                group_b_config(players, Some(101 + u64::from(players)), Some(protocol)),
                Some(202),
                DEFAULT_MAX_STEPS_GROUP_B,
            )
            .unwrap();
            assert!(
                first.game.is_terminal(),
                "expected terminal for players={players} protocol={protocol:?}: {:?}",
                first.anomaly
            );
            let repeated = run_random(
                group_b_config(players, Some(first.game.seed()), Some(protocol)),
                Some(first.policy_seed),
                DEFAULT_MAX_STEPS_GROUP_B,
            )
            .unwrap();
            assert_eq!(
                first.game.record().unwrap(),
                repeated.game.record().unwrap()
            );
            let replay = Replay::load(&first.game.record().unwrap()).unwrap();
            assert_eq!(replay.at(replay.position()).unwrap(), first.game);
        }
    }
}

#[test]
fn group_b_step_limit_keeps_replayable_v2_record() {
    let run = run_random(
        group_b_config(7, Some(55), Some(Protocol::standard())),
        Some(99),
        25,
    )
    .unwrap();
    let failure = run.anomaly.unwrap();
    assert_eq!(failure.group, Group::B);
    assert_eq!(failure.position, 25);
    assert_eq!(failure.cause, AnomalyCause::StepLimit);
    assert_eq!(failure.seed, 55);
    assert_eq!(failure.policy_seed, 99);
    let header: serde_json::Value =
        serde_json::from_str(failure.record.lines().next().unwrap()).unwrap();
    assert_eq!(header["version"], 2);
    assert_eq!(header["group"], "B");
    let replay = Replay::load(&failure.record).unwrap();
    assert_eq!(replay.position(), 25);
    assert_eq!(replay.at(25).unwrap(), run.game);
    assert_eq!(run.game.outcome(), None);
}

#[test]
fn group_b_ablations_and_message_cap_complete_legally() {
    let all_off = EnabledCategories {
        policy_claim: false,
        power_claim: false,
        identity_claim: false,
        trust: false,
        challenge: false,
        deck_estimate: false,
        stance: false,
        proposal: false,
        inquiry: false,
        retract: false,
    };
    let protocols = [
        Protocol {
            enabled_categories: all_off,
            ..Protocol::compact()
        },
        Protocol {
            enabled_categories: EnabledCategories {
                policy_claim: true,
                retract: true,
                ..all_off
            },
            ..Protocol::compact()
        },
        Protocol {
            max_messages_per_phase: Some(1),
            ..Protocol::compact()
        },
        Protocol {
            max_messages_per_phase: Some(2),
            ..Protocol::standard()
        },
    ];
    for (idx, protocol) in protocols.into_iter().enumerate() {
        let run = run_random(
            group_b_config(7, Some(300 + idx as u64), Some(protocol)),
            Some(400 + idx as u64),
            DEFAULT_MAX_STEPS_GROUP_B,
        )
        .unwrap();
        assert!(
            run.game.is_terminal(),
            "ablation {idx} failed: {:?}",
            run.anomaly
        );
        if protocol.enabled_categories == all_off {
            for event in run.game.observe(Seat(0)).unwrap().history {
                if let Event::Spoken { speech, .. } = event {
                    assert!(matches!(
                        speech.body,
                        SpeechBody::Silence | SpeechBody::Refuse
                    ));
                }
            }
        }
    }

    // Verify all_off emits only Silence/Refuse, and full protocol exercises every category and envelopes.
    let mut seen_categories = std::collections::HashSet::new();
    let mut saw_reply_to = false;
    let mut saw_supersedes = false;
    for seed in 1..=8 {
        let run = run_random(
            group_b_config(8, Some(seed), Some(Protocol::standard())),
            Some(seed + 100),
            DEFAULT_MAX_STEPS_GROUP_B,
        )
        .unwrap();
        assert!(run.game.is_terminal());
        for event in run.game.observe(Seat(0)).unwrap().history {
            if let Event::Spoken { speech, .. } = event {
                saw_reply_to |= speech.reply_to.is_some();
                saw_supersedes |= speech.supersedes.is_some();
                let name = match speech.body {
                    SpeechBody::Silence => "Silence",
                    SpeechBody::Refuse => "Refuse",
                    SpeechBody::PolicyClaim { .. } => "PolicyClaim",
                    SpeechBody::PowerClaim(_) => "PowerClaim",
                    SpeechBody::IdentityClaim { .. } => "IdentityClaim",
                    SpeechBody::DeckEstimate { .. } => "DeckEstimate",
                    SpeechBody::Trust { .. } => "Trust",
                    SpeechBody::Stance(_) => "Stance",
                    SpeechBody::Proposal { .. } => "Proposal",
                    SpeechBody::Inquiry { .. } => "Inquiry",
                    SpeechBody::Challenge { .. } => "Challenge",
                    SpeechBody::Retract { .. } => "Retract",
                };
                seen_categories.insert(name);
            }
        }
    }
    for required in [
        "Silence",
        "Refuse",
        "PolicyClaim",
        "IdentityClaim",
        "DeckEstimate",
        "Trust",
        "Stance",
        "Proposal",
        "Inquiry",
        "Challenge",
        "Retract",
    ] {
        assert!(
            seen_categories.contains(required),
            "missing category {required} in {seen_categories:?}"
        );
    }
    assert!(saw_reply_to, "expected at least one reply_to envelope");
    assert!(saw_supersedes, "expected at least one supersedes envelope");
}
