use game_core::*;
use game_sim::*;
use proptest::prelude::*;

#[derive(serde::Deserialize)]
struct Frame {
    seat: Seat,
    action: Action,
    shuffle: Option<Vec<Policy>>,
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]
    #[test]
    fn audit_every_action(seed: u64, policy_seed: u64) {
        for players in 5..=10 {
            let mut config = Config::new(players);
            config.seed = Some(seed);
            let run = run_random(config.clone(), Some(policy_seed), DEFAULT_MAX_STEPS).unwrap();
            let mut game = new_game(config).unwrap();
            let record = run.game.record().unwrap();
            let result = audit_record(&mut game, players, &record, &run);
            if let Err(diff) = result {
                let diagnostic = serde_json::json!({
                    "rules":1, "group":"A", "players":players, "seed":seed, "policy_seed":policy_seed,
                    "position":game.position(), "difference":diff.to_string(), "record":game.record().unwrap()
                });
                let path = concat!(env!("CARGO_MANIFEST_DIR"),"/../../target/random-failure.json");
                std::fs::write(path,diagnostic.to_string()).unwrap();
                return Err(diff);
            }
        }
    }
}

fn audit(game: &Game, players: u8, voted: &[Seat], dead: &[Seat]) -> Result<(), TestCaseError> {
    let state = game.observe(Seat(0)).unwrap().public;
    let cards = game.policies();
    for (color, enacted, total) in [
        (Policy::Liberal, state.liberal, 6),
        (Policy::Fascist, state.fascist, 11),
    ] {
        let remaining = cards
            .draw
            .iter()
            .chain(&cards.hand)
            .chain(&cards.discarded)
            .filter(|&&c| c == color)
            .count();
        prop_assert_eq!(remaining + usize::from(enacted), total, "{:?}", color);
    }
    let roles = &game.opening().roles;
    let (blue, red) = [(3, 1), (4, 1), (4, 2), (5, 2), (5, 3), (6, 3)][players as usize - 5];
    for (role, n) in [
        (Role::Liberal, blue),
        (Role::Fascist, red),
        (Role::Hitler, 1),
    ] {
        prop_assert_eq!(
            roles.iter().filter(|&&r| r == role).count(),
            n,
            "{:?}",
            role
        );
    }
    prop_assert_eq!(&state.executed, dead);
    prop_assert!(!dead.contains(&state.president));
    prop_assert!(state.tracker < 3);
    prop_assert_eq!(state.phase == Phase::Terminal, game.is_terminal());
    let hand_size = match state.phase {
        Phase::PresidentDiscard => 3,
        Phase::ChancellorDiscard | Phase::ForcedDiscard | Phase::VetoResponse => 2,
        _ => 0,
    };
    prop_assert_eq!(cards.hand.len(), hand_size);
    for seat in (0..players).map(Seat) {
        let view = game.observe(seat).unwrap();
        prop_assert_eq!(&view.public, &state, "{:?}", seat);
        prop_assert_eq!(
            view.known_roles[seat.0 as usize],
            Some(roles[seat.0 as usize]),
            "{:?}",
            seat
        );
        let legal = game.legal_actions(seat).unwrap();
        let president = seat == state.president;
        let chancellor = state.last_government.is_some_and(|g| seat == g.chancellor);
        let actor = !dead.contains(&seat)
            && match state.phase {
                Phase::Terminal => false,
                Phase::Voting(_) => !voted.contains(&seat),
                Phase::ChancellorDiscard | Phase::ForcedDiscard => chancellor,
                _ => president,
            };
        prop_assert_eq!(!legal.is_empty(), actor, "{:?} {:?}", seat, state.phase);
        let show = if hand_size == 3 {
            president
        } else {
            chancellor
        };
        prop_assert_eq!(
            view.hand.len(),
            if show { hand_size } else { 0 },
            "{:?}",
            seat
        );
        for action in legal {
            use Action::*;
            let allowed = match (state.phase, action) {
                (Phase::Voting(_), Vote(_))
                | (Phase::VetoResponse, AcceptVeto | RejectVeto)
                | (Phase::Executive(Power::Peek), Peek) => true,
                (Phase::ChancellorDiscard, RequestVeto) => state.fascist == 5,
                (
                    Phase::PresidentDiscard | Phase::ChancellorDiscard | Phase::ForcedDiscard,
                    Discard(p),
                ) => view.hand.contains(&p),
                (Phase::Nomination, Nominate(t))
                | (Phase::Executive(Power::Investigate), Investigate(t))
                | (Phase::Executive(Power::SpecialElection), SpecialElection(t))
                | (Phase::Executive(Power::Execute), Execute(t)) => {
                    t.0 < players && t != seat && !dead.contains(&t)
                }
                _ => false,
            };
            prop_assert!(
                allowed,
                "expected {:?}, got {:?} from {:?}",
                state.phase,
                action,
                seat
            );
        }
    }
    Ok(())
}

fn audit_record(
    game: &mut Game,
    players: u8,
    record: &str,
    run: &Run,
) -> Result<(), TestCaseError> {
    let mut voted = vec![];
    let mut dead = vec![];
    audit(game, players, &voted, &dead)?;
    for line in record.lines().skip(1) {
        let Frame {
            seat,
            action,
            shuffle,
        } = serde_json::from_str(line).unwrap();
        prop_assert!(
            game.legal_actions(seat).unwrap().contains(&action),
            "expected legal action, got {:?} by {:?}",
            action,
            seat
        );
        match action {
            Action::Vote(_) => voted.push(seat),
            Action::Execute(target) => dead.push(target),
            _ => (),
        }
        if let Some(deck) = shuffle {
            game.step_with_shuffle(seat, action, deck)
        } else {
            game.step(seat, action)
        }
        .map_err(|e| {
            TestCaseError::fail(format!("expected accepted {seat:?} {action:?}, got {e:?}"))
        })?;
        if voted.len() + dead.len() == players as usize {
            voted.clear();
        }
        audit(game, players, &voted, &dead)?;
    }
    prop_assert!(
        game.is_terminal(),
        "expected Terminal, got {:?}",
        run.anomaly
    );
    prop_assert_eq!(&*game, &run.game);
    Ok(())
}
