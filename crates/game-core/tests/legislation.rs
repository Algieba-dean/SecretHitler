mod common;
use Action::Discard;
use Ballot::Yes;
use Policy::{Fascist as F, Liberal as L};
use common::*;
use game_core::*;

#[test]
fn president_draws_privately_and_passes_an_unordered_pair() {
    let mut cfg = setup(7);
    cfg.opening.as_mut().unwrap().deck.swap(0, 6);
    let mut g = new_game(cfg).unwrap();
    election(&mut g, 6, 1, Yes);
    assert_eq!(g.observe(Seat(6)).unwrap().hand, [F, L, L]);
    assert_eq!(g.legal_actions(Seat(6)).unwrap(), [Discard(L), Discard(F)]);
    for i in 0..6 {
        assert!(g.observe(Seat(i)).unwrap().hand.is_empty());
        assert_eq!(g.step(Seat(i), Discard(L)), Err(Error::IllegalAction));
    }
    let view = g.step(Seat(6), Discard(L)).unwrap();
    assert!(view.hand.is_empty());
    assert!(
        view.history
            .ends_with(&[Event::Hand(vec![F, L, L]), Event::Discarded(L)])
    );
    assert_eq!(view.public.phase, Phase::ChancellorDiscard);
    assert_eq!(g.observe(Seat(1)).unwrap().hand, [L, F]);
    for i in [0, 2, 3, 4, 5] {
        assert!(g.observe(Seat(i)).unwrap().hand.is_empty());
        assert!(matches!(
            g.observe(Seat(i)).unwrap().history.last(),
            Some(Event::Revealed { .. })
        ));
    }
}

#[test]
fn enactment_resets_tracker_and_two_losses_preserve_term_limits() {
    for n in 5..=10 {
        let mut g = new_game(setup(n)).unwrap();
        election(&mut g, n - 1, 2, Ballot::No);
        election(&mut g, 0, 1, Yes);
        assert_eq!(g.legal_actions(Seat(0)).unwrap(), [Discard(L)]);
        assert_eq!(g.step(Seat(0), Discard(F)), Err(Error::IllegalAction));
        g.step(Seat(0), Discard(L)).unwrap();
        assert_eq!(g.legal_actions(Seat(1)).unwrap(), [Discard(L)]);
        let view = g.step(Seat(1), Discard(L)).unwrap();
        assert!(view.history.ends_with(&[
            Event::Hand(vec![L, L]),
            Event::Discarded(L),
            Event::Enacted(L)
        ]));
        assert_eq!(view.public.liberal, 1);
        assert_eq!(view.public.tracker, 0);
        assert_eq!(g.policies().discarded, [L, L]);
        assert!(g.policies().hand.is_empty());
        for p in [1, 2] {
            election(&mut g, p, 4, Ballot::No);
        }
        let state = g.observe(Seat(3)).unwrap().public;
        assert_eq!(state.tracker, 2);
        assert_eq!(
            state.last_government,
            Some(Government {
                president: Seat(0),
                chancellor: Seat(1)
            })
        );
        let actions = g.legal_actions(Seat(3)).unwrap();
        assert_eq!(actions.contains(&Action::Nominate(Seat(0))), n == 5);
        assert!(!actions.contains(&Action::Nominate(Seat(1))));
        assert!(actions.contains(&Action::Nominate(Seat(2))));
        assert!(actions.contains(&Action::Nominate(Seat(4))));
    }
}

fn fifth_hand(n: u8, blue: bool) -> Game {
    let mut cfg = setup(n);
    cfg.opening.as_mut().unwrap().deck = if blue {
        vec![L, F, F, L, F, F, L, F, F, L, F, F, L, F, F, L, F]
    } else {
        vec![L, F, F, L, F, F, L, F, F, L, F, F, F, F, F, L, L]
    };
    let mut g = new_game(cfg).unwrap();
    for (p, c) in [(n - 1, 1), (0, 2), (1, 3), (2, 4)] {
        election(&mut g, p, c, Yes);
        g.step(Seat(p), Discard(F)).unwrap();
        assert_conserved(&g);
        g.step(Seat(c), Discard(F)).unwrap();
        assert_conserved(&g);
        assert!(!g.is_terminal());
    }
    election(&mut g, 3, 0, Yes);
    g.step(Seat(3), Discard(F)).unwrap();
    g
}

#[test]
fn fifth_blue_ends_immediately_without_shuffle_or_duplicate_results() {
    for n in 5..=10 {
        let mut g = fifth_hand(n, true);
        let outcome = Outcome {
            winner: Party::Liberal,
            reason: Reason::FiveLiberal,
        };
        let view = g.step(Seat(0), Discard(F)).unwrap();
        assert!(g.is_terminal());
        assert_eq!(g.outcome(), Some(outcome));
        assert_eq!(view.public.phase, Phase::Terminal);
        assert_eq!(g.policies().draw, [L, F]);
        for i in 0..n {
            let before = g.observe(Seat(i)).unwrap();
            assert!(
                before
                    .history
                    .ends_with(&[Event::Enacted(L), Event::Ended(outcome)])
            );
            assert!(g.legal_actions(Seat(i)).unwrap().is_empty());
            assert_eq!(g.step(Seat(i), Discard(F)), Err(Error::IllegalAction));
            assert_eq!(g.observe(Seat(i)).unwrap(), before);
        }
    }
}

#[test]
fn short_draw_pile_recycles_exactly_the_remaining_cards_and_records_the_order() {
    let mut g = fifth_hand(5, false);
    let before = g.observe(Seat(0)).unwrap();
    assert_eq!(g.policies().draw, [L, L]);
    assert!(g.shuffles().is_empty());
    let order = vec![F, L, F, L, F, F, F, F, F, F, F, F];
    assert_eq!(
        g.step_with_shuffle(Seat(0), Discard(F), vec![F; 12]),
        Err(Error::Shuffle)
    );
    assert_eq!(
        g.step_with_shuffle(Seat(1), Discard(F), order.clone()),
        Err(Error::IllegalAction)
    );
    assert_eq!(g.observe(Seat(0)).unwrap(), before);
    assert!(g.shuffles().is_empty());
    let view = g
        .step_with_shuffle(Seat(0), Discard(F), order.clone())
        .unwrap();
    assert_conserved(&g);
    assert_eq!(g.policies().draw, order);
    assert!(g.policies().discarded.is_empty());
    assert_eq!(g.shuffles(), [order]);
    assert!(
        view.history
            .ends_with(&[Event::Enacted(F), Event::Shuffled])
    );
    election(&mut g, 4, 1, Yes);
    assert_eq!(g.observe(Seat(4)).unwrap().hand, [F, L, F]);
}

#[test]
fn first_executive_power_depends_on_opening_size() {
    for (n, rounds, power) in [
        (5, 3, Power::Peek),
        (6, 3, Power::Peek),
        (7, 2, Power::Investigate),
        (8, 2, Power::Investigate),
        (9, 1, Power::Investigate),
        (10, 1, Power::Investigate),
    ] {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck.reverse();
        cfg.opening.as_mut().unwrap().roles.swap(0, 3);
        let mut g = new_game(cfg).unwrap();
        for (p, c) in [(n - 1, 1), (0, 2), (1, 3)].into_iter().take(rounds) {
            election(&mut g, p, c, Yes);
            g.step(Seat(p), Discard(F)).unwrap();
            assert_conserved(&g);
            let view = g.step(Seat(c), Discard(F)).unwrap();
            assert_conserved(&g);
            assert!(!g.is_terminal());
            assert!(
                !view
                    .history
                    .iter()
                    .any(|e| matches!(e, Event::NotHitler(_)))
            );
        }
        assert_eq!(
            g.observe(Seat(0)).unwrap().public.phase,
            Phase::Executive(power)
        );
    }
}

#[test]
fn different_private_discards_with_same_public_result_are_indistinguishable() {
    let mut cfg = setup(7);
    cfg.opening.as_mut().unwrap().deck.swap(0, 6);
    let mut a = new_game(cfg.clone()).unwrap();
    let mut b = new_game(cfg).unwrap();
    for (g, first, second) in [(&mut a, F, L), (&mut b, L, F)] {
        election(g, 6, 1, Yes);
        g.step(Seat(6), Discard(first)).unwrap();
        assert_conserved(g);
        assert_eq!(g.step(Seat(2), Discard(F)), Err(Error::IllegalAction));
        g.step(Seat(1), Discard(second)).unwrap();
        assert_conserved(g);
    }
    for i in [0, 2, 3, 4, 5] {
        assert_eq!(a.observe(Seat(i)), b.observe(Seat(i)));
        assert_eq!(a.legal_actions(Seat(i)), b.legal_actions(Seat(i)));
    }
    for i in [1, 6] {
        assert_ne!(a.observe(Seat(i)), b.observe(Seat(i)));
    }
}

#[test]
fn illegal_attempts_do_not_advance_the_seeded_shuffle() {
    let mut clean = fifth_hand(5, false);
    let mut trial = fifth_hand(5, false);
    assert_eq!(trial.step(Seat(0), Discard(L)), Err(Error::IllegalAction));
    assert_eq!(
        trial.step_with_shuffle(Seat(0), Discard(F), vec![]),
        Err(Error::Shuffle)
    );
    assert_eq!(
        trial.step(Seat(0), Discard(F)),
        clean.step(Seat(0), Discard(F))
    );
    assert_conserved(&trial);
    assert_eq!(trial.shuffles().len(), 1);
    assert_eq!(trial.shuffles(), clean.shuffles());
    assert_eq!(trial.policies(), clean.policies());
}

#[test]
fn snapshot_before_last_ballot_keeps_secret_votes_and_position() {
    let mut game = new_game(setup(5)).unwrap();
    game.step(Seat(4), Action::Nominate(Seat(1))).unwrap();
    for (i, b) in [Yes, Yes, Ballot::No, Ballot::No].into_iter().enumerate() {
        game.step(Seat(i as u8), Action::Vote(b)).unwrap();
    }
    assert_eq!(
        game.step(Seat(0), Action::Vote(Yes)),
        Err(Error::IllegalAction)
    );
    let checkpoint = game.snapshot();
    assert_eq!(checkpoint.position(), 5);
    game.step(Seat(4), Action::Vote(Ballot::No)).unwrap();
    assert_eq!(game.observe(Seat(4)).unwrap().public.tracker, 1);
    let mut resumed = Game::restore(&checkpoint);
    assert_eq!(resumed.position(), 5);
    assert!(resumed.legal_actions(Seat(0)).unwrap().is_empty());
    assert_eq!(
        resumed.observe(Seat(4)).unwrap().history,
        [Event::Nominated(Government {
            president: Seat(4),
            chancellor: Seat(1)
        })]
    );
    let view = resumed.step(Seat(4), Action::Vote(Yes)).unwrap();
    assert_eq!(view.hand, [L, L, L]);
    assert_eq!(resumed.position(), 6);
    assert_eq!(game.observe(Seat(4)).unwrap().public.tracker, 1);
}

#[test]
fn snapshot_forks_keep_private_hands_and_shuffle_streams_independent() {
    let mut original = fifth_hand(5, false);
    let mut sibling = original.fork();
    let mut changed = sibling.fork();
    let order = vec![L, L, F, F, F, F, F, F, F, F, F, F];
    changed
        .step_with_shuffle(Seat(0), Discard(F), order.clone())
        .unwrap();
    assert_eq!(changed.shuffles(), [order]);
    for g in [&mut original, &mut sibling] {
        assert_eq!(g.position(), 39);
        assert!(g.shuffles().is_empty());
        assert_eq!(g.observe(Seat(0)).unwrap().hand, [F, F]);
        assert!(g.observe(Seat(3)).unwrap().hand.is_empty());
        g.step(Seat(0), Discard(F)).unwrap();
        assert_eq!(g.position(), 40);
        assert_eq!(g.shuffles().len(), 1);
    }
    assert_eq!(original.shuffles(), sibling.shuffles());
    for seat in (0..5).map(Seat) {
        assert_eq!(original.observe(seat), sibling.observe(seat));
    }
}

#[test]
fn snapshot_roundtrip_validates_both_sides_of_shuffle() {
    let mut game = fifth_hand(5, false);
    let order = vec![L, F, L, F, F, F, F, F, F, F, F, F];
    for position in [39, 40] {
        let wire = serde_json::to_value(game.snapshot()).unwrap();
        assert_eq!(wire["version"], 1);
        assert_eq!(wire["position"], position);
        let decoded: Snapshot = serde_json::from_value(wire.clone()).unwrap();
        let mut restored = Game::restore(&decoded);
        for seat in (0..5).map(Seat) {
            assert_eq!(restored.observe(seat), game.observe(seat));
            assert_eq!(restored.legal_actions(seat), game.legal_actions(seat));
        }
        for key in ["version", "rules", "position"] {
            let mut bad = wire.clone();
            bad[key] = 999.into();
            assert!(serde_json::from_value::<Snapshot>(bad).is_err());
        }
        let mut bad = wire;
        bad["game"]["history"][0] = serde_json::json!([]);
        assert!(serde_json::from_value::<Snapshot>(bad).is_err());
        if position == 39 {
            assert_eq!(restored.observe(Seat(0)).unwrap().hand, [F, F]);
            for g in [&mut restored, &mut game] {
                g.step_with_shuffle(Seat(0), Discard(F), order.clone())
                    .unwrap();
            }
            assert_eq!(restored.shuffles(), game.shuffles());
        } else {
            assert_eq!(restored.shuffles(), std::slice::from_ref(&order));
            election(&mut restored, 4, 1, Yes);
            assert_eq!(restored.observe(Seat(4)).unwrap().hand, [L, F, L]);
        }
    }
}

#[test]
fn snapshot_rejects_an_unrecorded_recycle_even_with_matching_card_counts() {
    let mut game = fifth_hand(5, false);
    let mut unshuffled = vec![L, L];
    unshuffled.extend([F; 10]);
    game.step_with_shuffle(Seat(0), Discard(F), unshuffled)
        .unwrap();
    let mut bad = serde_json::to_value(game.snapshot()).unwrap();
    bad["game"]["shuffles"] = serde_json::json!([]);
    for history in bad["game"]["history"].as_array_mut().unwrap() {
        assert_eq!(
            history.as_array_mut().unwrap().pop(),
            Some("Shuffled".into())
        );
    }
    assert!(serde_json::from_value::<Snapshot>(bad).is_err());

    let mut extra = serde_json::to_value(game.snapshot()).unwrap();
    extra["game"]["shuffles"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(vec![F; 12]));
    let err = serde_json::from_value::<Snapshot>(extra).unwrap_err();
    assert!(err.to_string().contains("unexpected extra shuffle"));
}

#[test]
fn record_contains_only_accepted_actions_with_seat_specific_events() {
    let mut game = new_game(setup(5)).unwrap();
    game.step(Seat(4), Action::Nominate(Seat(1))).unwrap();
    game.step(Seat(2), Action::Vote(Yes)).unwrap();
    assert_eq!(
        game.step(Seat(2), Action::Vote(Yes)),
        Err(Error::IllegalAction)
    );
    let wire = game.record().unwrap();
    let rows: Vec<serde_json::Value> = wire
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["kind"], "full");
    assert_eq!(rows[0]["version"], 1);
    assert_eq!(rows[0]["rules"], 1);
    assert_eq!(rows[0]["group"], "A");
    assert_eq!(rows[0]["seed"], 7);
    assert_eq!(rows[0]["opening"]["president"], 4);
    assert_eq!(rows[2]["position"], 2);
    assert_eq!(rows[2]["seat"], 2);
    assert_eq!(rows[2]["action"], serde_json::json!({"Vote":"Yes"}));
    assert_eq!(
        rows[2]["events"],
        serde_json::json!([[],[],[{"Voted":"Yes"}],[],[]])
    );
}

#[test]
fn record_seeks_to_private_hands_and_actual_shuffle() {
    let mut game = fifth_hand(5, false);
    let order = vec![L, F, L, F, F, F, F, F, F, F, F, F];
    game.step_with_shuffle(Seat(0), Discard(F), order.clone())
        .unwrap();
    election(&mut game, 4, 1, Yes);
    game.step(Seat(4), Discard(F)).unwrap();
    game.step(Seat(1), Discard(L)).unwrap();
    let text = game.record().unwrap();
    let checkpoint: serde_json::Value =
        serde_json::from_str(text.lines().nth(32).unwrap()).unwrap();
    assert_eq!(checkpoint["snapshot"]["position"], 32);
    let replay = Replay::load(&text).unwrap();
    assert_eq!(replay.position(), 48);
    for position in 0..=48 {
        let a = replay.at(position).unwrap();
        let b = replay.from_start(position).unwrap();
        assert_eq!(a.position(), position);
        for seat in (0..5).map(Seat) {
            assert_eq!(a.observe(seat), b.observe(seat));
            assert_eq!(a.legal_actions(seat), b.legal_actions(seat));
        }
        assert_eq!(a.outcome().is_some(), position == 48);
        match position {
            39 => assert_eq!(a.observe(Seat(0)).unwrap().hand, [F, F]),
            40 => assert_eq!(a.policies().draw, order),
            46 => assert_eq!(a.observe(Seat(4)).unwrap().hand, [L, F, L]),
            48 => assert_eq!(a.outcome().unwrap().reason, Reason::FiveLiberal),
            _ => (),
        }
    }
    assert_eq!(replay.at(49).unwrap_err().position, 49);
}

#[test]
fn record_reports_first_corrupt_position_even_when_the_shuffle_remains_legal() {
    let mut game = fifth_hand(5, false);
    let order = vec![L, F, L, F, F, F, F, F, F, F, F, F];
    game.step_with_shuffle(Seat(0), Discard(F), order).unwrap();
    let text = game.record().unwrap();
    for (position, field, value) in [
        (2, "events", serde_json::json!([])),
        (0, "version", 2.into()),
        (0, "seed", 8.into()),
        (
            8,
            "outcome",
            serde_json::json!({"winner":"Fascist","reason":"SixFascist"}),
        ),
        (10, "seat", 4.into()),
        (32, "snapshot", serde_json::Value::Null),
        (40, "shuffle", serde_json::Value::Null),
        (
            40,
            "shuffle",
            serde_json::json!([F, L, L, F, F, F, F, F, F, F, F, F]),
        ),
    ] {
        let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
        let mut row: serde_json::Value = serde_json::from_str(&lines[position]).unwrap();
        row[field] = value;
        lines[position] = row.to_string();
        let bad = lines.join("\n");
        assert_eq!(
            Replay::load(&bad).err().unwrap().position,
            position,
            "{field}"
        );
    }
    for end in [0, 1, 39, 40] {
        let cut = text.lines().take(end).collect::<Vec<_>>().join("\n");
        assert_eq!(Replay::load(&cut).err().unwrap().position, end);
    }
}
