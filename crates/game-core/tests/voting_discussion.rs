use game_core::*;

fn b_game(players: u8, president: Seat, protocol: Protocol) -> Game {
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
        protocol: Some(protocol),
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

fn speak_all(game: &mut Game, order: &[Seat]) -> Vec<(Seat, Option<SpeechOptions>)> {
    let mut seen_options = Vec::with_capacity(order.len());
    for &seat in order {
        let d = game.public().discussion.as_ref().unwrap();
        assert_eq!(d.subphase, DiscussionSubphase::Speak);
        assert_eq!(d.speaker, Some(seat));
        let players = game.public().players;
        for other in (0..players).map(Seat) {
            assert!(game.legal_actions(other).unwrap().is_empty());
            if other != seat {
                assert_eq!(game.observe(other).unwrap().speech_options, None);
            }
        }
        let opts = game.observe(seat).unwrap().speech_options;
        assert!(opts.is_some());
        seen_options.push((seat, opts));
        game.step(seat, Action::Speak(silence())).unwrap();
    }
    let d = game.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::ActOrWait);
    assert_eq!(d.speaker, None);
    seen_options
}

fn enter_voting(game: &mut Game, president: Seat, chancellor: Seat, order: &[Seat]) {
    game.step(president, Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_all(game, order);
    game.step(president, Action::Nominate(chancellor)).unwrap();
    assert_eq!(game.public().phase, Phase::Voting(chancellor));
}

#[test]
fn voting_window_direction_reuse_all_living_speak_and_simultaneous_reveal() {
    let mut g = b_game(5, Seat(1), Protocol::compact());
    enter_voting(
        &mut g,
        Seat(1),
        Seat(2),
        &[Seat(2), Seat(3), Seat(4), Seat(0), Seat(1)],
    );

    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::ChooseDirection);
    assert_eq!(d.round, 1);
    assert_eq!(d.max_rounds, 2); // compact voting_rounds
    assert_eq!(d.direction, None);
    assert_eq!(d.speaker, None);
    let id_after_nom = d.public_id;

    // Only president chooses voting direction
    assert_eq!(
        g.legal_actions(Seat(1)).unwrap(),
        vec![
            Action::ChooseDirection(Direction::Clockwise),
            Action::ChooseDirection(Direction::CounterClockwise),
        ]
    );
    for other in [Seat(0), Seat(2), Seat(3), Seat(4)] {
        assert!(g.legal_actions(other).unwrap().is_empty());
        let before = g.fork();
        assert_eq!(
            g.step(other, Action::ChooseDirection(Direction::CounterClockwise)),
            Err(Error::IllegalAction)
        );
        assert_eq!(g, before);
    }

    g.step(
        Seat(1),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    let order = [Seat(0), Seat(4), Seat(3), Seat(2), Seat(1)];
    let round1_opts = speak_all(&mut g, &order);
    let id_before_votes = g.public().discussion.as_ref().unwrap().public_id;
    assert_eq!(id_before_votes, id_after_nom + 6); // 1 DirectionChosen + 5 Spoken

    // Round 1 ActOrWait: all unvoted living players may Vote(Yes), Vote(No), or Wait
    for seat in order {
        assert_eq!(
            g.legal_actions(seat).unwrap(),
            vec![
                Action::Vote(Ballot::Yes),
                Action::Vote(Ballot::No),
                Action::Wait,
            ]
        );
        assert_eq!(g.observe(seat).unwrap().speech_options, None);
    }

    // Mix Vote and Wait in non-seat order
    g.step(Seat(4), Action::Vote(Ballot::Yes)).unwrap();
    // Duplicate submission in the same ActOrWait round is rejected with zero side effects
    let before_dup = g.fork();
    assert_eq!(
        g.step(Seat(4), Action::Vote(Ballot::No)),
        Err(Error::IllegalAction)
    );
    assert_eq!(g.step(Seat(4), Action::Wait), Err(Error::IllegalAction));
    assert_eq!(g, before_dup);

    g.step(Seat(0), Action::Vote(Ballot::No)).unwrap();
    g.step(Seat(2), Action::Wait).unwrap();
    g.step(Seat(1), Action::Vote(Ballot::Yes)).unwrap();
    // Still in ActOrWait until the last unvoted player (Seat(3)) submits
    assert_eq!(
        g.public().discussion.as_ref().unwrap().subphase,
        DiscussionSubphase::ActOrWait
    );
    assert_eq!(
        g.public().discussion.as_ref().unwrap().public_id,
        id_before_votes
    );
    assert_eq!(g.public().phase, Phase::Voting(Seat(2)));

    // Final decision of round 1 is Wait -> commits ballots for 0, 1, 4 and advances to round 2 Speak
    g.step(Seat(3), Action::Wait).unwrap();
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::Speak);
    assert_eq!(d.round, 2);
    assert_eq!(d.max_rounds, 2);
    assert_eq!(d.direction, Some(Direction::CounterClockwise));
    assert_eq!(d.public_id, id_before_votes);

    // Round 2 Speak: ALL living players (including already-voted 0, 1, 4) speak in SAME direction
    // with identical speech categories/targets/ranges (only public reference IDs grow as messages append)
    let round2_opts = speak_all(&mut g, &order);
    for ((s1, o1), (s2, o2)) in round1_opts.iter().zip(round2_opts.iter()) {
        assert_eq!(s1, s2);
        let (a, b) = (o1.as_ref().unwrap(), o2.as_ref().unwrap());
        assert_eq!(a.silence, b.silence);
        assert_eq!(a.refuse, b.refuse);
        assert_eq!(a.in_claim_window, b.in_claim_window);
        assert_eq!(a.enabled_categories, b.enabled_categories);
        assert_eq!(a.claimable_legislations, b.claimable_legislations);
        assert_eq!(a.claimable_powers, b.claimable_powers);
        assert_eq!(a.deck_estimate_range, b.deck_estimate_range);
        assert_eq!(a.trust_range, b.trust_range);
        assert_eq!(a.living_targets, b.living_targets);
        assert_eq!(a.all_targets, b.all_targets);
        assert!(b.referenceable_public_id_max > a.referenceable_public_id_max);
        assert!(b.reply_to_ids.len() > a.reply_to_ids.len());
    }

    // Round 2 is final round (2 == 2): Wait is removed for unvoted; already-voted get []
    for voted in [Seat(0), Seat(1), Seat(4)] {
        assert!(g.legal_actions(voted).unwrap().is_empty());
        let before = g.fork();
        assert_eq!(
            g.step(voted, Action::Vote(Ballot::Yes)),
            Err(Error::IllegalAction)
        );
        assert_eq!(
            g.step(voted, Action::Vote(Ballot::No)),
            Err(Error::IllegalAction)
        );
        assert_eq!(g.step(voted, Action::Wait), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }
    for unvoted in [Seat(2), Seat(3)] {
        assert_eq!(
            g.legal_actions(unvoted).unwrap(),
            vec![Action::Vote(Ballot::Yes), Action::Vote(Ballot::No)]
        );
        let before = g.fork();
        assert_eq!(g.step(unvoted, Action::Wait), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }

    // Submit in reverse order; reveal must sort votes by Seat index and preserve direction/election
    g.step(Seat(3), Action::Vote(Ballot::No)).unwrap();
    let id_before_reveal = g.public().discussion.as_ref().unwrap().public_id;
    let obs = g.step(Seat(2), Action::Vote(Ballot::Yes)).unwrap();
    assert_eq!(g.public().phase, Phase::PresidentDiscard);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.public_id, id_before_reveal + 1);
    assert_eq!(d.legislation_id, 0);
    assert_eq!(d.election, 1);
    assert_eq!(d.direction, Some(Direction::CounterClockwise));
    assert_eq!(d.subphase, DiscussionSubphase::Speak);
    assert_eq!(d.speaker, Some(Seat(0)));
    assert_eq!(d.claim_role, None);
    assert_eq!(
        obs.history
            .iter()
            .rev()
            .find(|e| matches!(e, Event::Revealed { .. })),
        Some(&Event::Revealed {
            votes: vec![
                (Seat(0), Ballot::No),
                (Seat(1), Ballot::Yes),
                (Seat(2), Ballot::Yes),
                (Seat(3), Ballot::No),
                (Seat(4), Ballot::Yes),
            ],
            elected: true,
        })
    );
}

#[test]
fn voting_early_reveal_failed_vote_and_single_round_budget() {
    // Early reveal on round 1 when voting_rounds == 4
    let mut g = b_game(5, Seat(0), Protocol::standard());
    enter_voting(
        &mut g,
        Seat(0),
        Seat(1),
        &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)],
    );
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_all(&mut g, &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)]);
    let id_before_votes = g.public().discussion.as_ref().unwrap().public_id;

    // 4 No, 1 Yes -> failed election reveals immediately and rotates to election 2
    g.step(Seat(4), Action::Vote(Ballot::No)).unwrap();
    g.step(Seat(2), Action::Vote(Ballot::Yes)).unwrap();
    g.step(Seat(1), Action::Vote(Ballot::No)).unwrap();
    g.step(Seat(3), Action::Vote(Ballot::No)).unwrap();
    assert_eq!(g.public().phase, Phase::Voting(Seat(1)));
    assert_eq!(
        g.public().discussion.as_ref().unwrap().public_id,
        id_before_votes
    );

    g.step(Seat(0), Action::Vote(Ballot::No)).unwrap();
    assert_eq!(g.public().phase, Phase::Nomination);
    assert_eq!(g.public().tracker, 1);
    assert_eq!(g.public().president, Seat(1));
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.public_id, id_before_votes + 1);
    assert_eq!(d.election, 2);
    assert_eq!(d.legislation_id, 0);
    assert_eq!(d.subphase, DiscussionSubphase::ChooseDirection);
    assert_eq!(d.round, 1);
    assert_eq!(d.max_rounds, 2); // nomination_rounds
    assert_eq!(d.direction, None);
    assert_eq!(d.speaker, None);

    // Single-round voting protocol forbids Wait immediately in round 1
    let mut single = Protocol::compact();
    single.voting_rounds = 1;
    let mut gs = b_game(5, Seat(0), single);
    enter_voting(
        &mut gs,
        Seat(0),
        Seat(1),
        &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)],
    );
    gs.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_all(&mut gs, &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)]);
    for s in (0..5).map(Seat) {
        assert_eq!(
            gs.legal_actions(s).unwrap(),
            vec![Action::Vote(Ballot::Yes), Action::Vote(Ballot::No)]
        );
        let before = gs.fork();
        assert_eq!(gs.step(s, Action::Wait), Err(Error::IllegalAction));
        assert_eq!(gs, before);
    }
}

#[test]
fn voting_executed_players_skipped_in_speak_and_act_or_wait() {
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

    // Execute Seat(2) after enacting 4 fascist policies
    for round in 0..4 {
        let p = g.public().president;
        let c = Seat((p.0 + 1) % 5);
        let order: Vec<Seat> = (1..=5).map(|off| Seat((p.0 + off) % 5)).collect();
        enter_voting(&mut g, p, c, &order);
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        speak_all(&mut g, &order);
        for s in (0..5).map(Seat) {
            g.step(s, Action::Vote(Ballot::Yes)).unwrap();
        }
        let specs: Vec<Seat> = order
            .iter()
            .copied()
            .filter(|&s| s != p && s != c)
            .collect();
        speak_all(&mut g, &specs);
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
        g.step(c, Action::Speak(silence())).unwrap();
        g.step(p, Action::Speak(silence())).unwrap();
        if round == 2 {
            g.step(p, Action::Peek).unwrap();
        }
        if round == 3 {
            g.step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            speak_all(&mut g, &order);
            g.step(p, Action::Execute(Seat(2))).unwrap();
        }
    }

    assert_eq!(g.public().president, Seat(4));
    assert_eq!(g.public().executed, vec![Seat(2)]);
    let living_order = [Seat(3), Seat(1), Seat(0), Seat(4)]; // CounterClockwise skipping Seat(2)
    g.step(
        Seat(4),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    speak_all(&mut g, &living_order);
    g.step(Seat(4), Action::Nominate(Seat(3))).unwrap();
    g.step(
        Seat(4),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    speak_all(&mut g, &living_order);
    assert!(g.legal_actions(Seat(2)).unwrap().is_empty());
    // Only 4 living players need to vote for reveal
    for s in living_order {
        g.step(s, Action::Vote(Ballot::Yes)).unwrap();
    }
    assert_eq!(g.public().phase, Phase::PresidentDiscard);
}

#[test]
fn voting_zero_leakage_paired_hidden_state() {
    let observer = Seat(3);
    let mut base = b_game(5, Seat(0), Protocol::standard());
    enter_voting(
        &mut base,
        Seat(0),
        Seat(1),
        &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)],
    );
    base.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_all(&mut base, &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)]);

    // 4 worlds differing in submission count, submission order, and ballot values
    let g_none = base.fork();

    let mut g_two = base.fork();
    g_two.step(Seat(2), Action::Vote(Ballot::No)).unwrap();
    g_two.step(Seat(0), Action::Wait).unwrap();

    let mut g_three = base.fork();
    g_three.step(Seat(0), Action::Vote(Ballot::Yes)).unwrap();
    g_three.step(Seat(1), Action::Vote(Ballot::No)).unwrap();
    g_three.step(Seat(2), Action::Wait).unwrap();

    let mut g_four_all_voted = base.fork();
    g_four_all_voted
        .step(Seat(0), Action::Vote(Ballot::No))
        .unwrap();
    g_four_all_voted
        .step(Seat(1), Action::Vote(Ballot::Yes))
        .unwrap();
    g_four_all_voted
        .step(Seat(2), Action::Vote(Ballot::Yes))
        .unwrap();
    g_four_all_voted
        .step(Seat(4), Action::Vote(Ballot::Yes))
        .unwrap();

    let ref_obs = g_none.observe(observer).unwrap();
    let ref_actions = g_none.legal_actions(observer).unwrap();
    let ref_err = {
        let mut probe = g_none.fork();
        probe.step(observer, Action::Speak(silence()))
    };
    assert_eq!(ref_err, Err(Error::IllegalAction));
    assert_eq!(ref_obs.public.discussion.as_ref().unwrap().speaker, None);

    for variant in [&g_two, &g_three, &g_four_all_voted] {
        let obs = variant.observe(observer).unwrap();
        assert_eq!(obs, ref_obs);
        assert_eq!(
            obs.public.discussion.as_ref().unwrap().public_id,
            ref_obs.public.discussion.as_ref().unwrap().public_id
        );
        assert_eq!(obs.public.discussion, ref_obs.public.discussion);
        assert_eq!(variant.legal_actions(observer).unwrap(), ref_actions);
        assert_eq!(obs.speech_options, None);
        let mut probe = variant.fork();
        assert_eq!(probe.step(observer, Action::Speak(silence())), ref_err);
    }

    // Round 2 Speak paired comparison: different sets of already-voted players and ballots
    let mut gx = base.fork();
    gx.step(Seat(0), Action::Vote(Ballot::Yes)).unwrap();
    for s in [Seat(1), Seat(2), Seat(3), Seat(4)] {
        gx.step(s, Action::Wait).unwrap();
    }

    let mut gy = base.fork();
    gy.step(Seat(0), Action::Vote(Ballot::No)).unwrap();
    gy.step(Seat(1), Action::Vote(Ballot::Yes)).unwrap();
    gy.step(Seat(2), Action::Vote(Ballot::Yes)).unwrap();
    gy.step(Seat(3), Action::Wait).unwrap();
    gy.step(Seat(4), Action::Wait).unwrap();

    let order = [Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)];
    let mut opts_x_voted = None;
    let mut opts_x_unvoted = None;
    for seat in order {
        assert_eq!(gx.observe(observer).unwrap(), gy.observe(observer).unwrap());
        assert_eq!(
            gx.legal_actions(observer).unwrap(),
            gy.legal_actions(observer).unwrap()
        );
        assert_eq!(
            gx.observe(seat).unwrap().speech_options,
            gy.observe(seat).unwrap().speech_options
        );
        if seat == Seat(0) {
            opts_x_voted = gx.observe(seat).unwrap().speech_options;
        }
        if seat == observer {
            opts_x_unvoted = gx.observe(seat).unwrap().speech_options;
        }
        gx.step(seat, Action::Speak(silence())).unwrap();
        gy.step(seat, Action::Speak(silence())).unwrap();
    }
    let (v, u) = (
        opts_x_voted.as_ref().unwrap(),
        opts_x_unvoted.as_ref().unwrap(),
    );
    assert_eq!(v.silence, u.silence);
    assert_eq!(v.refuse, u.refuse);
    assert_eq!(v.in_claim_window, u.in_claim_window);
    assert_eq!(v.enabled_categories, u.enabled_categories);
    assert_eq!(v.claimable_legislations, u.claimable_legislations);
    assert_eq!(v.claimable_powers, u.claimable_powers);
    assert_eq!(v.deck_estimate_range, u.deck_estimate_range);
    assert_eq!(v.trust_range, u.trust_range);
    assert_eq!(v.living_targets, u.living_targets);
    assert_eq!(v.all_targets, u.all_targets);

    // Round 2 ActOrWait: duplicate vote by Seat(0) rejected identically with zero side effects
    let obs_x_before = gx.observe(observer).unwrap();
    let obs_y_before = gy.observe(observer).unwrap();
    assert_eq!(obs_x_before, obs_y_before);
    assert_eq!(
        gx.step(Seat(0), Action::Vote(Ballot::No)),
        Err(Error::IllegalAction)
    );
    assert_eq!(
        gy.step(Seat(0), Action::Vote(Ballot::Yes)),
        Err(Error::IllegalAction)
    );
    assert_eq!(gx.observe(observer).unwrap(), obs_x_before);
    assert_eq!(gy.observe(observer).unwrap(), obs_y_before);
}
