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

proptest! {
    #![proptest_config(ProptestConfig { cases: 4, ..ProptestConfig::default() })]
    #[test]
    fn audit_every_action_group_b(seed: u64, policy_seed: u64) {
        let protocols = [
            Protocol::compact(),
            Protocol::standard(),
            Protocol {
                legislation_spectator_rounds: 0,
                ..Protocol::compact()
            },
            Protocol {
                max_messages_per_phase: Some(2),
                ..Protocol::compact()
            },
        ];
        for players in 5..=10 {
            let protocol = protocols[(players as usize) % protocols.len()];
            let config = Config {
                group: Group::B,
                seed: Some(seed),
                protocol: Some(protocol),
                ..Config::new(players)
            };
            let run = run_random(
                config.clone(),
                Some(policy_seed),
                DEFAULT_MAX_STEPS_GROUP_B,
            )
            .unwrap();
            let mut game = new_game(config).unwrap();
            let record = run.game.record().unwrap();
            let result = audit_record_group_b(&mut game, players, &record, &run);
            if let Err(diff) = result {
                let diagnostic = serde_json::json!({
                    "rules": 1,
                    "group": "B",
                    "players": players,
                    "seed": seed,
                    "policy_seed": policy_seed,
                    "position": game.position(),
                    "difference": diff.to_string(),
                    "record": game.record().unwrap(),
                });
                let path =
                    concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/random-b-failure.json");
                std::fs::write(path, diagnostic.to_string()).unwrap();
                return Err(diff);
            }
        }
    }
}

fn audit_common(game: &Game, players: u8, dead: &[Seat]) -> Result<PublicState, TestCaseError> {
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
    let in_claim = state
        .discussion
        .as_ref()
        .is_some_and(|d| d.subphase == DiscussionSubphase::Claim);
    let hand_size = if in_claim {
        0
    } else {
        match state.phase {
            Phase::PresidentDiscard => 3,
            Phase::ChancellorDiscard | Phase::ForcedDiscard | Phase::VetoResponse => 2,
            Phase::Nomination | Phase::Voting(_) | Phase::Executive(_) | Phase::Terminal => 0,
        }
    };
    prop_assert_eq!(cards.hand.len(), hand_size);
    Ok(state)
}

fn audit_group_b(game: &Game, players: u8, dead: &[Seat]) -> Result<u64, TestCaseError> {
    let state = audit_common(game, players, dead)?;
    let d = state
        .discussion
        .as_ref()
        .expect("Group B must have discussion state");
    prop_assert!(
        d.round <= d.max_rounds,
        "round {} > max_rounds {}",
        d.round,
        d.max_rounds
    );
    let is_skipped_window = d.subphase == DiscussionSubphase::ActOrWait
        && d.max_rounds == 0
        && matches!(
            state.phase,
            Phase::Executive(Power::Peek)
                | Phase::PresidentDiscard
                | Phase::ChancellorDiscard
                | Phase::VetoResponse
                | Phase::ForcedDiscard
        );
    if is_skipped_window {
        prop_assert_eq!(d.round, 0, "skipped window must have round 0");
    } else if state.phase != Phase::Terminal {
        prop_assert!(
            d.round >= 1,
            "active window {:?}/{:?} must have round >= 1, got {}",
            state.phase,
            d.subphase,
            d.round
        );
    }
    if let Some(speaker) = d.speaker {
        prop_assert!(
            !dead.contains(&speaker),
            "executed seat {:?} cannot be speaker",
            speaker
        );
        prop_assert!(
            state.phase != Phase::Terminal,
            "terminal state must have no speaker"
        );
    }
    for seat in (0..players).map(Seat) {
        let view = game.observe(seat).unwrap();
        prop_assert_eq!(&view.public, &state, "{:?}", seat);
        if dead.contains(&seat) || state.phase == Phase::Terminal {
            prop_assert!(
                view.legal_actions.is_empty(),
                "dead/terminal seat {:?} must have no legal_actions",
                seat
            );
            prop_assert!(
                view.speech_options.is_none(),
                "dead/terminal seat {:?} must have no speech_options",
                seat
            );
        }
    }
    Ok(d.public_id)
}

fn audit_record_group_b(
    game: &mut Game,
    players: u8,
    record: &str,
    run: &Run,
) -> Result<(), TestCaseError> {
    let mut dead = vec![];
    let mut prev_public_id = audit_group_b(game, players, &dead)?;
    for line in record.lines().skip(1) {
        let Frame {
            seat,
            action,
            shuffle,
        } = serde_json::from_str(line).unwrap();
        prop_assert!(
            !dead.contains(&seat),
            "executed seat {:?} acted with {:?}",
            seat,
            action
        );
        let prev_phase = game.public().phase;
        let prev_tracker = game.public().tracker;
        let prev_obs = game.observe(seat).unwrap();
        if matches!(action, Action::Speak(_)) {
            prop_assert!(prev_obs.speech_options.is_some());
        } else {
            prop_assert!(prev_obs.legal_actions.contains(&action));
        }
        if let Action::Execute(target) = action {
            dead.push(target);
        }
        let did_shuffle = shuffle.is_some();
        if let Some(deck) = shuffle {
            game.step_with_shuffle(seat, action, deck)
        } else {
            game.step(seat, action)
        }
        .map_err(|e| {
            TestCaseError::fail(format!("expected accepted {seat:?} {action:?}, got {e:?}"))
        })?;
        let public_id = audit_group_b(game, players, &dead)?;
        prop_assert!(
            public_id >= prev_public_id,
            "public_id went backwards: {} < {}",
            public_id,
            prev_public_id
        );
        let next_phase = game.public().phase;
        match action {
            Action::Speak(_) | Action::ChooseDirection(_) | Action::Nominate(_) => {
                prop_assert_eq!(public_id, prev_public_id + 1, "{:?}", action);
            }
            Action::Peek => {
                // Private Peeked push must not advance public_id.
                prop_assert_eq!(public_id, prev_public_id, "peek leaked public_id");
            }
            Action::Investigate(_) => {
                // Exactly one public Investigated event; PartyRevealed is private.
                prop_assert_eq!(
                    public_id,
                    prev_public_id + 1,
                    "investigate public_id mismatch"
                );
            }
            Action::Execute(_) => {
                // Executed (+1), plus Ended (+1) if executing Hitler ends the game.
                let expected = if next_phase == Phase::Terminal { 2 } else { 1 };
                prop_assert_eq!(
                    public_id,
                    prev_public_id + expected,
                    "execute public_id mismatch"
                );
            }
            Action::SpecialElection(_) => {
                prop_assert_eq!(
                    public_id,
                    prev_public_id + 1,
                    "special election public_id mismatch"
                );
            }
            Action::RequestVeto | Action::RejectVeto => {
                prop_assert_eq!(public_id, prev_public_id + 1, "{:?}", action);
            }
            Action::AcceptVeto => {
                // VetoAccepted (+1), plus Enacted (+1) on chaos, Shuffled (+1) if shuffled,
                // and Ended (+1) if chaos reached 5L or 6F.
                let expected = 1
                    + u64::from(prev_tracker == 2)
                    + u64::from(did_shuffle)
                    + u64::from(next_phase == Phase::Terminal);
                prop_assert_eq!(
                    public_id,
                    prev_public_id + expected,
                    "accept veto public_id mismatch"
                );
            }
            Action::Vote(_) if matches!(next_phase, Phase::Voting(_)) => {
                // Unrevealed vote buffering must not advance public_id.
                prop_assert_eq!(
                    public_id,
                    prev_public_id,
                    "unrevealed vote leaked public_id"
                );
            }
            Action::Wait if next_phase == prev_phase => {
                prop_assert_eq!(public_id, prev_public_id, "wait leaked public_id");
            }
            Action::Discard(_)
                if prev_phase == Phase::PresidentDiscard
                    && next_phase == Phase::ChancellorDiscard =>
            {
                // Private discard + hand push must not advance public_id.
                prop_assert_eq!(
                    public_id,
                    prev_public_id,
                    "private discard leaked public_id"
                );
            }
            _ => {}
        }
        prev_public_id = public_id;
    }
    prop_assert!(
        game.is_terminal(),
        "expected Terminal, got {:?}",
        run.anomaly
    );
    prop_assert_eq!(&*game, &run.game);
    Ok(())
}

fn audit(game: &Game, players: u8, voted: &[Seat], dead: &[Seat]) -> Result<(), TestCaseError> {
    let state = audit_common(game, players, dead)?;
    let roles = &game.opening().roles;
    let hand_size = game.policies().hand.len();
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
