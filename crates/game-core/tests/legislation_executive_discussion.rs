use game_core::*;

fn b_game_with(players: u8, president: Seat, deck: Vec<Policy>, protocol: Protocol) -> Game {
    use Role::*;
    let mut roles = vec![Liberal; players as usize];
    roles[0] = Hitler;
    let fascists = (players as usize - 3) / 2;
    roles[1..=fascists].fill(Fascist);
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

fn lib_deck() -> Vec<Policy> {
    let mut deck = vec![Policy::Liberal; 6];
    deck.extend([Policy::Fascist; 11]);
    deck
}

fn fas_deck() -> Vec<Policy> {
    use Policy::{Fascist as F, Liberal as L};
    vec![F, F, L, F, F, L, F, F, L, F, F, L, F, F, L, F, L]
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

fn speak_order(game: &mut Game, order: &[Seat], speech: Speech) {
    for &seat in order {
        let d = game.public().discussion.as_ref().unwrap();
        assert_eq!(d.subphase, DiscussionSubphase::Speak);
        assert_eq!(d.speaker, Some(seat));
        let players = game.public().players;
        for other in (0..players).map(Seat) {
            assert!(game.legal_actions(other).unwrap().is_empty());
            if other == seat {
                assert!(game.observe(other).unwrap().speech_options.is_some());
            } else {
                assert_eq!(game.observe(other).unwrap().speech_options, None);
                assert_eq!(
                    game.step(other, Action::Speak(speech)),
                    Err(Error::IllegalAction)
                );
            }
        }
        game.step(seat, Action::Speak(speech)).unwrap();
    }
}

fn living_order(game: &Game, start: Seat, dir: Direction) -> Vec<Seat> {
    let n = game.public().players as usize;
    let s = start.0 as usize;
    (1..=n)
        .map(|off| {
            let idx = match dir {
                Direction::Clockwise => (s + off) % n,
                Direction::CounterClockwise => (s + n - off) % n,
            };
            Seat(idx as u8)
        })
        .filter(|seat| !game.public().executed.contains(seat))
        .collect()
}

fn elect(game: &mut Game, president: Seat, chancellor: Seat, dir: Direction) {
    game.step(president, Action::ChooseDirection(dir)).unwrap();
    let order = living_order(game, president, dir);
    speak_order(game, &order, silence());
    game.step(president, Action::Nominate(chancellor)).unwrap();
    game.step(president, Action::ChooseDirection(dir)).unwrap();
    speak_order(game, &order, silence());
    for seat in order {
        game.step(seat, Action::Vote(Ballot::Yes)).unwrap();
    }
    assert_eq!(game.public().phase, Phase::PresidentDiscard);
}

fn claim_order(game: &mut Game, chancellor: Seat, president: Seat, expected_leg_id: u32) {
    let d = game.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::Claim);
    assert_eq!(d.legislation_id, expected_leg_id);
    assert_eq!(d.claim_role, Some(ClaimRole::Chancellor));
    assert_eq!(d.speaker, Some(chancellor));

    let players = game.public().players;
    for seat in (0..players).map(Seat) {
        assert!(game.legal_actions(seat).unwrap().is_empty());
        assert!(game.observe(seat).unwrap().hand.is_empty());
        if seat != chancellor {
            assert_eq!(game.observe(seat).unwrap().speech_options, None);
            assert_eq!(
                game.step(seat, Action::Speak(silence())),
                Err(Error::IllegalAction)
            );
        }
    }
    assert!(game.observe(chancellor).unwrap().speech_options.is_some());
    assert_eq!(
        game.step(chancellor, Action::Discard(Policy::Liberal)),
        Err(Error::IllegalAction)
    );
    let id_before_c = game.public().discussion.as_ref().unwrap().public_id;
    let c_speech = refuse();
    game.step(chancellor, Action::Speak(c_speech)).unwrap();

    // President now speaks and sees Chancellor's public choice before speaking
    let d = game.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::Claim);
    assert_eq!(d.legislation_id, expected_leg_id);
    assert_eq!(d.claim_role, Some(ClaimRole::President));
    assert_eq!(d.speaker, Some(president));
    assert_eq!(d.public_id, id_before_c + 1);
    let p_obs = game.observe(president).unwrap();
    assert!(p_obs.speech_options.is_some());
    assert_eq!(
        p_obs.history.last(),
        Some(&Event::Spoken {
            public_id: id_before_c + 1,
            seat: chancellor,
            election: d.election,
            speech: c_speech,
        })
    );
    for seat in (0..players).map(Seat) {
        assert!(game.legal_actions(seat).unwrap().is_empty());
        assert!(game.observe(seat).unwrap().hand.is_empty());
        if seat != president {
            assert_eq!(game.observe(seat).unwrap().speech_options, None);
        }
    }
    game.step(president, Action::Speak(silence())).unwrap();
}

fn enact_fascist_round(game: &mut Game, p: Seat, c: Seat, expected_leg_id: u32) {
    elect(game, p, c, Direction::Clockwise);
    let specs: Vec<Seat> = living_order(game, p, Direction::Clockwise)
        .into_iter()
        .filter(|&s| s != p && s != c)
        .collect();
    speak_order(game, &specs, silence());
    game.step(p, Action::Discard(Policy::Liberal)).unwrap();
    game.step(c, Action::Discard(Policy::Fascist)).unwrap();
    claim_order(game, c, p, expected_leg_id);
}

#[test]
fn legislation_spectator_reuses_voting_direction_and_mutes_government() {
    let mut proto = Protocol::compact();
    proto.legislation_spectator_rounds = 2;
    let mut g = b_game_with(5, Seat(1), lib_deck(), proto);

    elect(&mut g, Seat(1), Seat(2), Direction::CounterClockwise);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.direction, Some(Direction::CounterClockwise));
    assert_eq!(d.subphase, DiscussionSubphase::Speak);
    assert_eq!(d.round, 1);
    assert_eq!(d.max_rounds, 2);
    assert_eq!(d.claim_role, None);

    // Living spectators starting after Seat(1) CounterClockwise, skipping Seat(1) and Seat(2): 0, 4, 3
    let spectators = [Seat(0), Seat(4), Seat(3)];
    for gov_seat in [Seat(1), Seat(2)] {
        assert!(g.legal_actions(gov_seat).unwrap().is_empty());
        assert_eq!(g.observe(gov_seat).unwrap().speech_options, None);
        assert_eq!(
            g.step(gov_seat, Action::Speak(silence())),
            Err(Error::IllegalAction)
        );
    }
    assert_eq!(
        g.step(Seat(1), Action::Discard(Policy::Liberal)),
        Err(Error::IllegalAction)
    );

    let id_before_spec = g.public().discussion.as_ref().unwrap().public_id;
    speak_order(&mut g, &spectators, silence());
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::Speak);
    assert_eq!(d.round, 2);
    assert_eq!(d.max_rounds, 2);
    assert_eq!(d.direction, Some(Direction::CounterClockwise));
    assert_eq!(d.public_id, id_before_spec + 3);

    speak_order(&mut g, &spectators, refuse());
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::ActOrWait);
    assert_eq!(d.speaker, None);
    assert_eq!(d.public_id, id_before_spec + 6);
    assert_eq!(
        g.legal_actions(Seat(1)).unwrap(),
        vec![Action::Discard(Policy::Liberal)]
    );
}

#[test]
fn legislation_spectator_zero_rounds_skips_straight_to_discard() {
    let mut proto = Protocol::compact();
    proto.legislation_spectator_rounds = 0;
    let mut g = b_game_with(5, Seat(0), lib_deck(), proto);

    elect(&mut g, Seat(0), Seat(1), Direction::Clockwise);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::ActOrWait);
    assert_eq!(d.speaker, None);
    assert_eq!(
        g.legal_actions(Seat(0)).unwrap(),
        vec![Action::Discard(Policy::Liberal)]
    );
}

#[test]
fn post_legislation_claim_order_defers_rotation_and_tracks_legislation_id() {
    let mut g = b_game_with(5, Seat(0), lib_deck(), Protocol::compact());
    elect(&mut g, Seat(0), Seat(1), Direction::Clockwise);
    assert_eq!(g.public().discussion.as_ref().unwrap().legislation_id, 0);
    speak_order(&mut g, &[Seat(2), Seat(3), Seat(4)], silence());
    g.step(Seat(0), Action::Discard(Policy::Liberal)).unwrap();
    g.step(Seat(1), Action::Discard(Policy::Liberal)).unwrap();

    // Still on election 1 with last_government pointing to (0, 1) and phase ChancellorDiscard
    assert_eq!(g.public().phase, Phase::ChancellorDiscard);
    assert_eq!(g.public().president, Seat(0));
    assert_eq!(
        g.public().last_government,
        Some(Government {
            president: Seat(0),
            chancellor: Seat(1),
        })
    );
    assert_eq!(g.public().discussion.as_ref().unwrap().election, 1);

    claim_order(&mut g, Seat(1), Seat(0), 1);

    // Rotation happens only after both claiming turns complete
    assert_eq!(g.public().phase, Phase::Nomination);
    assert_eq!(g.public().president, Seat(1));
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.election, 2);
    assert_eq!(d.legislation_id, 1);
    assert_eq!(d.subphase, DiscussionSubphase::ChooseDirection);
    assert_eq!(d.claim_role, None);
    assert_eq!(d.speaker, None);
}

#[test]
fn veto_spectator_discussion_accepted_skips_claim_and_rejected_claims_after_forced_discard() {
    let mut proto = Protocol::compact();
    proto.legislation_spectator_rounds = 1;
    let mut g = b_game_with(5, Seat(0), fas_deck(), proto);

    for round in 0..5 {
        let p = g.public().president;
        let c = Seat((p.0 + 1) % 5);
        enact_fascist_round(&mut g, p, c, round + 1);
        match round {
            2 => {
                assert_eq!(g.public().phase, Phase::Executive(Power::Peek));
                g.step(p, Action::Peek).unwrap();
            }
            3 | 4 => {
                assert_eq!(g.public().phase, Phase::Executive(Power::Execute));
                let victim = if round == 3 { Seat(4) } else { Seat(3) };
                g.step(p, Action::ChooseDirection(Direction::Clockwise))
                    .unwrap();
                let ord = living_order(&g, p, Direction::Clockwise);
                speak_order(&mut g, &ord, silence());
                g.step(p, Action::Execute(victim)).unwrap();
            }
            _ => {}
        }
    }
    assert_eq!(g.public().fascist, 5);
    assert_eq!(g.public().executed, vec![Seat(4), Seat(3)]);
    let leg_id_at_5f = g.public().discussion.as_ref().unwrap().legislation_id;
    assert_eq!(leg_id_at_5f, 5);

    // Living seats: 0, 1, 2; president is Seat(1), chancellor Seat(2), spectator Seat(0)
    let p = g.public().president;
    let living = living_order(&g, p, Direction::Clockwise);
    let c = living[0];
    let spec = living[1];

    // Branch A: VetoAccepted -> no Claim, legislation_id unchanged
    let mut g_acc = g.fork();
    elect(&mut g_acc, p, c, Direction::CounterClockwise);
    speak_order(&mut g_acc, &[spec], silence());
    let p_hand = g_acc.observe(p).unwrap().hand;
    g_acc.step(p, Action::Discard(p_hand[0])).unwrap();
    g_acc.step(c, Action::RequestVeto).unwrap();
    assert_eq!(g_acc.public().phase, Phase::VetoResponse);
    let d = g_acc.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::Speak);
    assert_eq!(d.speaker, Some(spec));
    assert_eq!(d.direction, Some(Direction::CounterClockwise));
    assert!(g_acc.legal_actions(p).unwrap().is_empty());
    assert_eq!(g_acc.step(p, Action::AcceptVeto), Err(Error::IllegalAction));
    speak_order(&mut g_acc, &[spec], silence());
    assert_eq!(
        g_acc.legal_actions(p).unwrap(),
        vec![Action::AcceptVeto, Action::RejectVeto]
    );
    g_acc.step(p, Action::AcceptVeto).unwrap();
    assert_eq!(g_acc.public().phase, Phase::Nomination);
    assert_eq!(
        g_acc.public().discussion.as_ref().unwrap().legislation_id,
        leg_id_at_5f
    );

    // Branch B: VetoRejected -> ForcedDiscard -> Claim runs if non-terminal
    let mut g_rej = g.fork();
    elect(&mut g_rej, p, c, Direction::Clockwise);
    speak_order(&mut g_rej, &[spec], silence());
    let p_hand = g_rej.observe(p).unwrap().hand;
    g_rej
        .step(
            p,
            Action::Discard(if p_hand.contains(&Policy::Fascist) {
                Policy::Fascist
            } else {
                Policy::Liberal
            }),
        )
        .unwrap();
    g_rej.step(c, Action::RequestVeto).unwrap();
    speak_order(&mut g_rej, &[spec], silence());
    g_rej.step(p, Action::RejectVeto).unwrap();
    assert_eq!(g_rej.public().phase, Phase::ForcedDiscard);
    let c_hand = g_rej.observe(c).unwrap().hand;
    let discard_policy = if c_hand.contains(&Policy::Fascist) {
        Policy::Fascist
    } else {
        Policy::Liberal
    };
    g_rej.step(c, Action::Discard(discard_policy)).unwrap();
    if g_rej.public().phase != Phase::Terminal {
        assert_eq!(g_rej.public().phase, Phase::ForcedDiscard);
        claim_order(&mut g_rej, c, p, leg_id_at_5f + 1);
        assert_eq!(g_rej.public().phase, Phase::Nomination);
    }
}

#[test]
fn chaos_enactment_skips_claim_and_keeps_legislation_id() {
    let mut g = b_game_with(5, Seat(0), lib_deck(), Protocol::compact());
    for _ in 0..3 {
        let p = g.public().president;
        let c = Seat((p.0 + 1) % 5);
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        let ord = living_order(&g, p, Direction::Clockwise);
        speak_order(&mut g, &ord, silence());
        g.step(p, Action::Nominate(c)).unwrap();
        g.step(p, Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        speak_order(&mut g, &ord, silence());
        for s in ord {
            g.step(s, Action::Vote(Ballot::No)).unwrap();
        }
    }
    assert_eq!(g.public().liberal, 1);
    assert_eq!(g.public().phase, Phase::Nomination);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.legislation_id, 0);
    assert_eq!(d.subphase, DiscussionSubphase::ChooseDirection);
    assert_eq!(d.claim_role, None);
    assert_eq!(d.speaker, None);
}

#[test]
fn executive_windows_for_investigate_special_election_execute_and_peek_bypass() {
    let mut proto = Protocol::compact();
    proto.executive_rounds = 2;
    let mut g5 = b_game_with(5, Seat(0), fas_deck(), proto);
    for round in 0..3 {
        let p = g5.public().president;
        let c = Seat((p.0 + 1) % 5);
        enact_fascist_round(&mut g5, p, c, round + 1);
    }
    let p_peek = g5.public().president;
    assert_eq!(g5.public().phase, Phase::Executive(Power::Peek));
    let d = g5.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::ActOrWait);
    assert_eq!(d.speaker, None);
    assert_eq!(d.claim_role, None);
    assert_eq!(g5.legal_actions(p_peek).unwrap(), vec![Action::Peek]);
    assert_eq!(
        g5.step(p_peek, Action::ChooseDirection(Direction::Clockwise)),
        Err(Error::IllegalAction)
    );
    assert_eq!(g5.step(p_peek, Action::Wait), Err(Error::IllegalAction));
    for other in (0..5).map(Seat).filter(|&s| s != p_peek) {
        assert!(g5.legal_actions(other).unwrap().is_empty());
        assert_eq!(g5.observe(other).unwrap().speech_options, None);
    }
    let id_before_peek = g5.public().discussion.as_ref().unwrap().public_id;
    let prev_election = g5.public().discussion.as_ref().unwrap().election;
    g5.step(p_peek, Action::Peek).unwrap();
    assert_eq!(g5.public().phase, Phase::Nomination);
    let d = g5.public().discussion.as_ref().unwrap();
    assert_eq!(d.public_id, id_before_peek);
    assert_eq!(d.election, prev_election + 1);
    assert_eq!(d.subphase, DiscussionSubphase::ChooseDirection);
    assert_eq!(d.max_rounds, proto.nomination_rounds);

    // 7p: Investigate (2F) and SpecialElection (3F) run ChooseDirection -> Speak -> ActOrWait
    let mut g7 = b_game_with(7, Seat(0), fas_deck(), proto);
    enact_fascist_round(&mut g7, Seat(0), Seat(1), 1);
    enact_fascist_round(&mut g7, Seat(1), Seat(2), 2);
    assert_eq!(g7.public().phase, Phase::Executive(Power::Investigate));
    assert_eq!(
        g7.legal_actions(Seat(1)).unwrap(),
        vec![
            Action::ChooseDirection(Direction::Clockwise),
            Action::ChooseDirection(Direction::CounterClockwise),
        ]
    );
    g7.step(
        Seat(1),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    let inv_order = living_order(&g7, Seat(1), Direction::CounterClockwise);
    speak_order(&mut g7, &inv_order, silence());
    assert!(g7.legal_actions(Seat(1)).unwrap().contains(&Action::Wait));
    g7.step(Seat(1), Action::Wait).unwrap();
    assert_eq!(g7.public().discussion.as_ref().unwrap().round, 2);
    speak_order(&mut g7, &inv_order, refuse());
    assert!(!g7.legal_actions(Seat(1)).unwrap().contains(&Action::Wait));
    assert_eq!(g7.step(Seat(1), Action::Wait), Err(Error::IllegalAction));
    g7.step(Seat(1), Action::Investigate(Seat(3))).unwrap();
    assert_eq!(g7.public().phase, Phase::Nomination);

    // 3F SpecialElection: early termination on round 1
    enact_fascist_round(&mut g7, Seat(2), Seat(3), 3);
    assert_eq!(g7.public().phase, Phase::Executive(Power::SpecialElection));
    g7.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let se_order = living_order(&g7, Seat(2), Direction::Clockwise);
    speak_order(&mut g7, &se_order, silence());
    assert!(g7.legal_actions(Seat(2)).unwrap().contains(&Action::Wait));
    g7.step(Seat(2), Action::SpecialElection(Seat(5))).unwrap();
    assert_eq!(g7.public().phase, Phase::Nomination);
    assert_eq!(g7.public().president, Seat(5));
    assert_eq!(
        g7.public().discussion.as_ref().unwrap().subphase,
        DiscussionSubphase::ChooseDirection
    );
}

#[test]
fn terminal_sealing_and_executed_player_permanent_mute() {
    fn assert_sealed(game: &mut Game) {
        assert_eq!(game.public().phase, Phase::Terminal);
        assert!(game.outcome().is_some());
        let d = game.public().discussion.as_ref().unwrap();
        assert_eq!(d.subphase, DiscussionSubphase::ActOrWait);
        assert_eq!(d.speaker, None);
        assert_eq!(d.claim_role, None);
        assert_eq!(d.direction, None);
        for s in (0..game.public().players).map(Seat) {
            assert!(game.legal_actions(s).unwrap().is_empty());
            assert_eq!(game.observe(s).unwrap().speech_options, None);
            assert_eq!(
                game.step(s, Action::Speak(silence())),
                Err(Error::IllegalAction)
            );
            assert_eq!(game.step(s, Action::Wait), Err(Error::IllegalAction));
        }
    }

    // 1. FiveLiberal (1L+2F per round enacts L when both discard F)
    use Policy::{Fascist as F, Liberal as L};
    let deck_5l = vec![L, F, F, L, F, F, L, F, F, L, F, F, L, F, F, L, F];
    let mut g_lib = b_game_with(5, Seat(0), deck_5l, Protocol::compact());
    for round in 0..5 {
        let p = g_lib.public().president;
        let c = Seat((p.0 + 1) % 5);
        elect(&mut g_lib, p, c, Direction::Clockwise);
        let specs: Vec<Seat> = living_order(&g_lib, p, Direction::Clockwise)
            .into_iter()
            .filter(|&s| s != p && s != c)
            .collect();
        speak_order(&mut g_lib, &specs, silence());
        g_lib.step(p, Action::Discard(Policy::Fascist)).unwrap();
        g_lib.step(c, Action::Discard(Policy::Fascist)).unwrap();
        if round < 4 {
            claim_order(&mut g_lib, c, p, round + 1);
        }
    }
    assert_eq!(g_lib.outcome().unwrap().reason, Reason::FiveLiberal);
    assert_sealed(&mut g_lib);

    // 2. SixFascist via 3 chaos F + 3 normal F legislations
    let mut g_fas = b_game_with(5, Seat(0), fas_deck(), Protocol::compact());
    for round in 0..5 {
        let p = g_fas.public().president;
        let c = Seat((p.0 + 1) % 5);
        enact_fascist_round(&mut g_fas, p, c, round + 1);
        if round == 2 {
            g_fas.step(p, Action::Peek).unwrap();
        } else if round >= 3 {
            let victim = if round == 3 { Seat(4) } else { Seat(3) };
            g_fas
                .step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            let ord = living_order(&g_fas, p, Direction::Clockwise);
            speak_order(&mut g_fas, &ord, silence());
            g_fas.step(p, Action::Execute(victim)).unwrap();
        }
    }
    // Executed players are permanently muted & rejected on any action or speech
    for dead in [Seat(3), Seat(4)] {
        assert!(g_fas.legal_actions(dead).unwrap().is_empty());
        assert_eq!(g_fas.observe(dead).unwrap().speech_options, None);
        assert_eq!(
            g_fas.step(dead, Action::Speak(silence())),
            Err(Error::IllegalAction)
        );
        assert_eq!(g_fas.step(dead, Action::Wait), Err(Error::IllegalAction));
    }
    let deck_6f = vec![F, F, F, F, F, L, F, F, L, F, F, L, L, L, L, F, F];
    let mut g_6f = b_game_with(5, Seat(1), deck_6f, Protocol::compact());
    // 3 chaos enactments -> 3F (consumes indices 0, 1, 2: F, F, F)
    for _ in 0..3 {
        for _ in 0..3 {
            let p = g_6f.public().president;
            let ord = living_order(&g_6f, p, Direction::Clockwise);
            let c = ord[0];
            g_6f.step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            speak_order(&mut g_6f, &ord, silence());
            g_6f.step(p, Action::Nominate(c)).unwrap();
            g_6f.step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            speak_order(&mut g_6f, &ord, silence());
            for s in ord {
                g_6f.step(s, Action::Vote(Ballot::No)).unwrap();
            }
        }
    }
    assert_eq!(g_6f.public().fascist, 3);
    assert_eq!(g_6f.public().liberal, 0);
    // Now 3 normal legislations of F (each draws [F, F, L]), avoiding electing Hitler (Seat(0))
    for round in 0..3 {
        let p = g_6f.public().president;
        let ord = living_order(&g_6f, p, Direction::Clockwise);
        let c = ord.iter().copied().find(|&s| s != Seat(0)).unwrap();
        elect(&mut g_6f, p, c, Direction::Clockwise);
        let specs: Vec<Seat> = ord.into_iter().filter(|&s| s != p && s != c).collect();
        speak_order(&mut g_6f, &specs, silence());
        g_6f.step(p, Action::Discard(Policy::Liberal)).unwrap();
        g_6f.step(c, Action::Discard(Policy::Fascist)).unwrap();
        if round < 2 {
            claim_order(&mut g_6f, c, p, round + 1);
            let ord = living_order(&g_6f, p, Direction::Clockwise);
            g_6f.step(p, Action::ChooseDirection(Direction::Clockwise))
                .unwrap();
            speak_order(&mut g_6f, &ord, silence());
            let victim = if round == 0 { Seat(4) } else { Seat(3) };
            g_6f.step(p, Action::Execute(victim)).unwrap();
        }
    }
    assert_eq!(g_6f.outcome().unwrap().reason, Reason::SixFascist);
    assert_sealed(&mut g_6f);

    // 3. HitlerExecuted (at 4F Execute)
    let mut g_hit_exec = b_game_with(5, Seat(0), fas_deck(), Protocol::compact());
    for round in 0..4 {
        let p = g_hit_exec.public().president;
        let c = Seat((p.0 + 1) % 5);
        enact_fascist_round(&mut g_hit_exec, p, c, round + 1);
        if round == 2 {
            g_hit_exec.step(p, Action::Peek).unwrap();
        }
    }
    let p_exec = g_hit_exec.public().president;
    g_hit_exec
        .step(p_exec, Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let ord = living_order(&g_hit_exec, p_exec, Direction::Clockwise);
    speak_order(&mut g_hit_exec, &ord, silence());
    g_hit_exec.step(p_exec, Action::Execute(Seat(0))).unwrap();
    assert_eq!(g_hit_exec.outcome().unwrap().reason, Reason::HitlerExecuted);
    assert_sealed(&mut g_hit_exec);

    // 4. HitlerElected (at 3F)
    let mut g_hit_el = b_game_with(5, Seat(0), fas_deck(), Protocol::compact());
    for round in 0..3 {
        let p = g_hit_el.public().president;
        let c = Seat((p.0 + 1) % 5);
        enact_fascist_round(&mut g_hit_el, p, c, round + 1);
        if round == 2 {
            g_hit_el.step(p, Action::Peek).unwrap();
        }
    }
    let p = g_hit_el.public().president;
    g_hit_el
        .step(p, Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let ord = living_order(&g_hit_el, p, Direction::Clockwise);
    speak_order(&mut g_hit_el, &ord, silence());
    g_hit_el.step(p, Action::Nominate(Seat(0))).unwrap();
    g_hit_el
        .step(p, Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_order(&mut g_hit_el, &ord, silence());
    for s in ord {
        g_hit_el.step(s, Action::Vote(Ballot::Yes)).unwrap();
    }
    assert_eq!(g_hit_el.outcome().unwrap().reason, Reason::HitlerElected);
    assert_sealed(&mut g_hit_el);
}

#[test]
fn group_b_5_to_10_players_end_to_end() {
    for players in 5..=10 {
        let mut g = new_game(Config {
            players,
            group: Group::B,
            rules: 1,
            seed: Some(100 + u64::from(players)),
            opening: None,
            protocol: Some(Protocol::compact()),
        })
        .unwrap();
        let mut steps = 0usize;
        while !g.is_terminal() {
            steps += 1;
            assert!(steps < 5000, "game stalled for {players} players");
            let d = g.public().discussion.as_ref().unwrap().clone();
            if let Some(speaker) = d.speaker {
                assert!(g.observe(speaker).unwrap().speech_options.is_some());
                g.step(speaker, Action::Speak(silence())).unwrap();
                continue;
            }
            let mut progressed = false;
            for seat in (0..players).map(Seat) {
                let actions = g.legal_actions(seat).unwrap();
                if actions.is_empty() {
                    continue;
                }
                let action = actions
                    .iter()
                    .copied()
                    .find(|a| !matches!(a, Action::Wait | Action::RequestVeto))
                    .unwrap_or(actions[0]);
                g.step(seat, action).unwrap();
                progressed = true;
                break;
            }
            assert!(progressed, "no legal move for {players} players");
        }
        assert!(g.outcome().is_some());
        assert_eq!(g.public().discussion.as_ref().unwrap().speaker, None);
        assert_eq!(g.public().discussion.as_ref().unwrap().claim_role, None);
    }
}
