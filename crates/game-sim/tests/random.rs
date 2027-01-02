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
