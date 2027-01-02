use game_core::*;

#[test]
fn group_b_protocol_validation_and_presets() {
    assert_eq!(
        Protocol::standard(),
        Protocol {
            version: 1,
            nomination_rounds: 2,
            voting_rounds: 4,
            executive_rounds: 4,
            legislation_spectator_rounds: 1,
            enabled_categories: EnabledCategories::default(),
            max_messages_per_phase: None,
        }
    );
    assert_eq!(
        Protocol::compact(),
        Protocol {
            version: 1,
            nomination_rounds: 1,
            voting_rounds: 2,
            executive_rounds: 2,
            legislation_spectator_rounds: 1,
            enabled_categories: EnabledCategories::default(),
            max_messages_per_phase: None,
        }
    );
    assert_eq!(
        Protocol::relaxed(),
        Protocol {
            version: 1,
            nomination_rounds: 3,
            voting_rounds: 6,
            executive_rounds: 6,
            legislation_spectator_rounds: 1,
            enabled_categories: EnabledCategories::default(),
            max_messages_per_phase: None,
        }
    );

    let cats = EnabledCategories::default();
    assert!(cats.policy_claim);
    assert!(cats.power_claim);
    assert!(cats.identity_claim);
    assert!(cats.trust);
    assert!(cats.challenge);
    assert!(cats.deck_estimate);
    assert!(cats.stance);
    assert!(cats.proposal);
    assert!(cats.inquiry);
    assert!(cats.retract);

    // Group A rejects explicit protocol
    let mut cfg = Config::new(5);
    cfg.seed = Some(1);
    cfg.protocol = Some(Protocol::standard());
    assert_eq!(new_game(cfg), Err(Error::Protocol));

    // Group B rejects invalid budgets and unknown versions
    let bad_protocols = [
        Protocol {
            version: 0,
            ..Protocol::standard()
        },
        Protocol {
            version: 2,
            ..Protocol::standard()
        },
        Protocol {
            nomination_rounds: 0,
            ..Protocol::standard()
        },
        Protocol {
            voting_rounds: 0,
            ..Protocol::standard()
        },
        Protocol {
            executive_rounds: 0,
            ..Protocol::standard()
        },
        Protocol {
            max_messages_per_phase: Some(0),
            ..Protocol::standard()
        },
    ];
    for proto in bad_protocols {
        let mut cfg = Config::new(5);
        cfg.group = Group::B;
        cfg.seed = Some(1);
        cfg.protocol = Some(proto);
        assert_eq!(new_game(cfg), Err(Error::Protocol));
    }

    // Group B accepts 5-10 players with default protocol (None -> standard)
    for players in 5..=10 {
        let mut cfg = Config::new(players);
        cfg.group = Group::B;
        cfg.seed = Some(42 + u64::from(players));
        let game = new_game(cfg).unwrap();
        assert_eq!(game.public().phase, Phase::Nomination);
        assert_eq!(
            game.public().discussion,
            Some(DiscussionState {
                public_id: 0,
                election: 1,
                legislation_id: 0,
                subphase: DiscussionSubphase::ChooseDirection,
                round: 1,
                max_rounds: 2,
                direction: None,
                speaker: None,
                claim_role: None,
            })
        );
    }

    // Group B accepts custom ablation switches and non-zero message cap
    let mut custom = Protocol::standard();
    custom.enabled_categories.trust = false;
    custom.enabled_categories.retract = false;
    custom.legislation_spectator_rounds = 2;
    custom.max_messages_per_phase = Some(12);
    let mut cfg = Config::new(7);
    cfg.group = Group::B;
    cfg.seed = Some(99);
    cfg.protocol = Some(custom);
    let game = new_game(cfg).unwrap();
    assert_eq!(game.public().discussion.as_ref().unwrap().max_rounds, 2);

    // Group A keeps discussion and speech_options None and omitted in JSON
    let mut a_cfg = Config::new(5);
    a_cfg.seed = Some(7);
    let a_game = new_game(a_cfg).unwrap();
    let a_obs = a_game.observe(Seat(0)).unwrap();
    assert_eq!(a_obs.public.discussion, None);
    assert_eq!(a_obs.speech_options, None);
    let json = serde_json::to_value(&a_obs).unwrap();
    assert!(json.get("speech_options").is_none());
    assert!(json["public"].get("discussion").is_none());
    assert!(
        serde_json::to_value(Config::new(5))
            .unwrap()
            .get("protocol")
            .is_none()
    );
}

fn b_game(players: u8, president: Seat, protocol: Option<Protocol>) -> Game {
    use Role::*;
    let mut roles = vec![Liberal; players as usize];
    roles[0] = Hitler;
    let fascists = (players as usize - 3) / 2;
    roles[1..=fascists].fill(Fascist);
    let mut deck = vec![Policy::Liberal; 6];
    deck.extend([Policy::Fascist; 11]);
    new_game(Config {
        players,
        group: Group::B,
        rules: 1,
        seed: Some(7),
        opening: Some(Opening {
            roles,
            deck,
            president,
        }),
        protocol,
    })
    .unwrap()
}

fn silence() -> Speech {
    Speech {
        body: SpeechBody::Silence,
        reply_to: None,
        supersedes: None,
    }
}

fn refuse() -> Speech {
    Speech {
        body: SpeechBody::Refuse,
        reply_to: None,
        supersedes: None,
    }
}

fn speak_round(game: &mut Game, expected_order: &[Seat], speech: Speech) {
    for &seat in expected_order {
        let d = game.public().discussion.as_ref().unwrap();
        assert_eq!(d.subphase, DiscussionSubphase::Speak);
        assert_eq!(d.speaker, Some(seat));
        let prev_id = d.public_id;
        let players = game.public().players;
        for other in (0..players).map(Seat) {
            assert!(game.legal_actions(other).unwrap().is_empty());
            let obs = game.observe(other).unwrap();
            assert!(obs.legal_actions.is_empty());
            if other == seat {
                let opts = obs.speech_options.expect("speaker has speech_options");
                assert!(opts.silence);
                assert!(opts.refuse);
                assert!(!opts.in_claim_window);
                assert_eq!(opts.deck_estimate_range, (0, 6));
                assert_eq!(opts.trust_range, (-100, 100));
                assert_eq!(opts.referenceable_public_id_max, prev_id);
                let expected_reply_ids: Vec<u64> = obs
                    .history
                    .iter()
                    .filter_map(|e| match e {
                        Event::Spoken { public_id, .. } => Some(*public_id),
                        _ => None,
                    })
                    .collect();
                let expected_own_ids: Vec<u64> = obs
                    .history
                    .iter()
                    .filter_map(|e| match e {
                        Event::Spoken {
                            public_id,
                            seat: sender,
                            ..
                        } if *sender == seat => Some(*public_id),
                        _ => None,
                    })
                    .collect();
                assert_eq!(opts.reply_to_ids, expected_reply_ids);
                assert_eq!(opts.supersedes_ids, expected_own_ids);
            } else {
                assert_eq!(obs.speech_options, None);
                assert_eq!(
                    game.step(other, Action::Speak(speech)),
                    Err(Error::IllegalAction)
                );
            }
        }
        // Reject future unpublished references
        assert_eq!(
            game.step(
                seat,
                Action::Speak(Speech {
                    reply_to: Some(prev_id + 1),
                    ..speech
                }),
            ),
            Err(Error::IllegalAction)
        );
        assert_eq!(
            game.step(
                seat,
                Action::Speak(Speech {
                    supersedes: Some(prev_id + 1),
                    ..speech
                }),
            ),
            Err(Error::IllegalAction)
        );
        let obs = game.step(seat, Action::Speak(speech)).unwrap();
        let expected_id = prev_id + 1;
        assert_eq!(
            obs.public.discussion.as_ref().unwrap().public_id,
            expected_id
        );
        assert_eq!(
            obs.history.last(),
            Some(&Event::Spoken {
                public_id: expected_id,
                seat,
                election: obs.public.discussion.as_ref().unwrap().election,
                speech,
            })
        );
    }
    let d = game.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::ActOrWait);
    assert_eq!(d.speaker, None);
}

#[test]
fn nomination_window_direction_order_rounds_and_all_silence() {
    // Clockwise with standard (2 rounds)
    let mut g = b_game(5, Seat(1), Some(Protocol::standard()));
    assert_eq!(
        g.legal_actions(Seat(1)).unwrap(),
        vec![
            Action::ChooseDirection(Direction::Clockwise),
            Action::ChooseDirection(Direction::CounterClockwise),
        ]
    );
    for other in [Seat(0), Seat(2), Seat(3), Seat(4)] {
        assert!(g.legal_actions(other).unwrap().is_empty());
        assert_eq!(
            g.step(other, Action::ChooseDirection(Direction::Clockwise)),
            Err(Error::IllegalAction)
        );
    }
    let obs = g
        .step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    assert_eq!(obs.public.discussion.as_ref().unwrap().public_id, 1);
    assert_eq!(
        obs.history.last(),
        Some(&Event::DirectionChosen {
            direction: Direction::Clockwise,
            president: Seat(1),
            election: 1,
        })
    );
    // President (Seat(1)) is last
    speak_round(
        &mut g,
        &[Seat(2), Seat(3), Seat(4), Seat(0), Seat(1)],
        silence(),
    );
    assert!(g.legal_actions(Seat(1)).unwrap().contains(&Action::Wait));
    g.step(Seat(1), Action::Wait).unwrap();
    assert_eq!(g.public().discussion.as_ref().unwrap().round, 2);
    assert_eq!(
        g.public().discussion.as_ref().unwrap().direction,
        Some(Direction::Clockwise)
    );
    // Same direction on round 2; all-silence does not skip or replace nomination
    speak_round(
        &mut g,
        &[Seat(2), Seat(3), Seat(4), Seat(0), Seat(1)],
        refuse(),
    );
    let final_actions = g.legal_actions(Seat(1)).unwrap();
    assert!(!final_actions.contains(&Action::Wait));
    assert_eq!(g.step(Seat(1), Action::Wait), Err(Error::IllegalAction));
    assert_eq!(final_actions.len(), 4);

    // CounterClockwise with compact (1 round) goes straight to forced nomination
    let mut c = b_game(5, Seat(1), Some(Protocol::compact()));
    c.step(
        Seat(1),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    speak_round(
        &mut c,
        &[Seat(0), Seat(4), Seat(3), Seat(2), Seat(1)],
        silence(),
    );
    assert!(!c.legal_actions(Seat(1)).unwrap().contains(&Action::Wait));

    // Relaxed (3 rounds) permits two Waits and forces nomination on round 3
    let mut r = b_game(5, Seat(0), Some(Protocol::relaxed()));
    r.step(
        Seat(0),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    for round in 1..=3 {
        assert_eq!(r.public().discussion.as_ref().unwrap().round, round);
        speak_round(
            &mut r,
            &[Seat(4), Seat(3), Seat(2), Seat(1), Seat(0)],
            silence(),
        );
        let actions = r.legal_actions(Seat(0)).unwrap();
        if round < 3 {
            assert!(actions.contains(&Action::Wait));
            r.step(Seat(0), Action::Wait).unwrap();
        } else {
            assert!(!actions.contains(&Action::Wait));
        }
    }
}

#[test]
fn public_id_never_advances_on_private_events_and_counters_advance_on_public_transitions() {
    let mut g = b_game(5, Seat(0), Some(Protocol::compact()));
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_round(
        &mut g,
        &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)],
        silence(),
    );
    let id_before_nom = g.public().discussion.as_ref().unwrap().public_id;
    assert_eq!(id_before_nom, 6); // 1 DirectionChosen + 5 Spoken

    // Nomination increments public_id by 1 and enters voting ChooseDirection
    g.step(Seat(0), Action::Nominate(Seat(1))).unwrap();
    assert_eq!(g.public().phase, Phase::Voting(Seat(1)));
    let id_after_nom = g.public().discussion.as_ref().unwrap().public_id;
    assert_eq!(id_after_nom, 7);

    // Voting window: choose direction + one speak round before ActOrWait
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_round(
        &mut g,
        &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)],
        silence(),
    );
    let id_before_vote = g.public().discussion.as_ref().unwrap().public_id;
    assert_eq!(id_before_vote, 13); // 7 + 1 DirectionChosen + 5 Spoken

    // Individual secret votes push Event::Voted privately; public_id MUST NOT change
    for seat in [Seat(0), Seat(1), Seat(2), Seat(3)] {
        g.step(seat, Action::Vote(Ballot::Yes)).unwrap();
        assert_eq!(
            g.public().discussion.as_ref().unwrap().public_id,
            id_before_vote
        );
    }
    // Final vote reveals all votes publicly -> increments public_id by 1; legislation_id advances on enactment
    g.step(Seat(4), Action::Vote(Ballot::Yes)).unwrap();
    assert_eq!(g.public().phase, Phase::PresidentDiscard);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.public_id, id_before_vote + 1);
    assert_eq!(d.legislation_id, 0);
    assert_eq!(d.election, 1);

    // Spectator discussion round reuses voting direction (Clockwise: 2, 3, 4)
    speak_round(&mut g, &[Seat(2), Seat(3), Seat(4)], silence());

    // President discard pushes private Discarded & Hand; public_id MUST NOT change
    let id_before_discard = g.public().discussion.as_ref().unwrap().public_id;
    g.step(Seat(0), Action::Discard(Policy::Liberal)).unwrap();
    assert_eq!(g.public().phase, Phase::ChancellorDiscard);
    assert_eq!(
        g.public().discussion.as_ref().unwrap().public_id,
        id_before_discard
    );

    // Chancellor discard enacts publicly (Enacted), advances legislation_id, and opens Claim
    g.step(Seat(1), Action::Discard(Policy::Liberal)).unwrap();
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.public_id, id_before_discard + 1);
    assert_eq!(d.election, 1);
    assert_eq!(d.legislation_id, 1);
    assert_eq!(d.subphase, DiscussionSubphase::Claim);
    assert_eq!(d.claim_role, Some(ClaimRole::Chancellor));
    assert_eq!(d.speaker, Some(Seat(1)));

    // Ordered claiming: Chancellor then President -> rotates to election 2
    g.step(Seat(1), Action::Speak(silence())).unwrap();
    g.step(Seat(0), Action::Speak(silence())).unwrap();
    assert_eq!(g.public().phase, Phase::Nomination);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.public_id, id_before_discard + 3);
    assert_eq!(d.election, 2);
    assert_eq!(d.legislation_id, 1);
    assert_eq!(d.subphase, DiscussionSubphase::ChooseDirection);
    assert_eq!(d.round, 1);
    assert_eq!(d.direction, None);
    assert_eq!(d.speaker, None);

    // Group B emits a version: 2 record that replays back to the exact state
    let record = g.record().unwrap();
    let replayed = Replay::load(&record).unwrap().at(g.position()).unwrap();
    assert_eq!(replayed.observe(Seat(0)), g.observe(Seat(0)));

    // Exhaustive check that Phase stays at exactly 8 variants
    let _phase_check = |p: Phase| match p {
        Phase::Nomination
        | Phase::Voting(_)
        | Phase::PresidentDiscard
        | Phase::ChancellorDiscard
        | Phase::VetoResponse
        | Phase::ForcedDiscard
        | Phase::Executive(_)
        | Phase::Terminal => {}
    };
}

#[test]
fn executed_players_are_skipped_in_speaker_queue() {
    use Role::*;
    let roles = vec![Hitler, Fascist, Liberal, Liberal, Liberal];
    let mut deck = vec![Policy::Fascist; 11];
    deck.extend([Policy::Liberal; 6]);
    let mut g = new_game(Config {
        players: 5,
        group: Group::B,
        rules: 1,
        seed: Some(11),
        opening: Some(Opening {
            roles,
            deck,
            president: Seat(0),
        }),
        protocol: Some(Protocol::compact()),
    })
    .unwrap();

    // Enact 4 fascist policies to execute Seat(3)
    for round in 0..4 {
        let p = g.public().president;
        let c = Seat((p.0 + 1) % 5);
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        let order: Vec<Seat> = (1..=5).map(|off| Seat((p.0 + off) % 5)).collect();
        speak_round(&mut g, &order, silence());
        g.step(p, Action::Nominate(c)).unwrap();
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        speak_round(&mut g, &order, silence());
        for s in (0..5).map(Seat) {
            g.step(s, Action::Vote(Ballot::Yes)).unwrap();
        }
        let specs: Vec<Seat> = order
            .iter()
            .copied()
            .filter(|&s| s != p && s != c)
            .collect();
        speak_round(&mut g, &specs, silence());
        g.step(
            p,
            Action::Discard(if round == 3 {
                Policy::Liberal
            } else {
                Policy::Fascist
            }),
        )
        .unwrap();
        g.step(c, Action::Discard(Policy::Fascist)).unwrap();
        // Ordered claiming: Chancellor then President
        g.step(c, Action::Speak(silence())).unwrap();
        g.step(p, Action::Speak(silence())).unwrap();
        if round == 2 {
            assert_eq!(g.public().phase, Phase::Executive(Power::Peek));
            let id_before_peek = g.public().discussion.as_ref().unwrap().public_id;
            g.step(p, Action::Peek).unwrap();
            // Peeked is private; public_id MUST NOT change
            assert_eq!(
                g.public().discussion.as_ref().unwrap().public_id,
                id_before_peek
            );
        }
        if round == 3 {
            assert_eq!(g.public().phase, Phase::Executive(Power::Execute));
            g.step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            speak_round(&mut g, &order, silence());
            g.step(p, Action::Execute(Seat(2))).unwrap();
        }
    }

    assert_eq!(g.public().president, Seat(4));
    assert_eq!(g.public().executed, vec![Seat(2)]);
    g.step(
        Seat(4),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    // CounterClockwise from Seat(4), skipping dead Seat(2): 3, 1, 0, 4
    speak_round(&mut g, &[Seat(3), Seat(1), Seat(0), Seat(4)], silence());
}

#[test]
fn party_revealed_does_not_advance_public_id() {
    use Role::*;
    let roles = vec![Hitler, Fascist, Fascist, Liberal, Liberal, Liberal, Liberal];
    let mut deck = vec![Policy::Fascist; 11];
    deck.extend([Policy::Liberal; 6]);
    let mut g = new_game(Config {
        players: 7,
        group: Group::B,
        rules: 1,
        seed: Some(13),
        opening: Some(Opening {
            roles,
            deck,
            president: Seat(0),
        }),
        protocol: Some(Protocol::compact()),
    })
    .unwrap();
    for round in 0..2 {
        let p = g.public().president;
        let c = Seat((p.0 + 1) % 7);
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        let order: Vec<Seat> = (1..=7).map(|off| Seat((p.0 + off) % 7)).collect();
        speak_round(&mut g, &order, silence());
        g.step(p, Action::Nominate(c)).unwrap();
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        speak_round(&mut g, &order, silence());
        for s in (0..7).map(Seat) {
            g.step(s, Action::Vote(Ballot::Yes)).unwrap();
        }
        let specs: Vec<Seat> = order
            .iter()
            .copied()
            .filter(|&s| s != p && s != c)
            .collect();
        speak_round(&mut g, &specs, silence());
        g.step(p, Action::Discard(Policy::Fascist)).unwrap();
        g.step(c, Action::Discard(Policy::Fascist)).unwrap();
        g.step(c, Action::Speak(silence())).unwrap();
        g.step(p, Action::Speak(silence())).unwrap();
        if round == 1 {
            assert_eq!(g.public().phase, Phase::Executive(Power::Investigate));
            g.step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            speak_round(&mut g, &order, silence());
            let id_before = g.public().discussion.as_ref().unwrap().public_id;
            let obs = g.step(p, Action::Investigate(Seat(3))).unwrap();
            assert!(matches!(obs.history.last(), Some(Event::PartyRevealed(_))));
            // Only Event::Investigated is public (+1); Event::PartyRevealed is private (+0)
            assert_eq!(
                g.public().discussion.as_ref().unwrap().public_id,
                id_before + 1
            );
        }
    }
}
