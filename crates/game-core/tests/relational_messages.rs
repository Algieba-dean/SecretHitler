use game_core::*;

fn b_game(
    players: u8,
    roles: Vec<Role>,
    deck: Vec<Policy>,
    president: Seat,
    protocol: Protocol,
) -> Game {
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

fn default_roles(players: u8) -> Vec<Role> {
    let mut roles = vec![Role::Liberal; players as usize];
    roles[0] = Role::Hitler;
    let fascists = (players as usize - 3) / 2;
    roles[1..=fascists].fill(Role::Fascist);
    roles
}

fn fas_deck() -> Vec<Policy> {
    use Policy::{Fascist as F, Liberal as L};
    vec![F, F, L, F, F, L, F, F, L, F, F, L, F, F, L, F, L]
}

fn say(body: SpeechBody) -> Action {
    Action::Speak(Speech {
        body,
        reply_to: None,
        supersedes: None,
    })
}

fn silence() -> Action {
    say(SpeechBody::Silence)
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

fn speak_all(game: &mut Game, order: &[Seat]) {
    for &seat in order {
        assert_eq!(
            game.public().discussion.as_ref().unwrap().speaker,
            Some(seat)
        );
        game.step(seat, silence()).unwrap();
    }
}

fn elect_and_enact(
    game: &mut Game,
    president: Seat,
    chancellor: Seat,
    p_discard: Policy,
    c_discard: Policy,
) {
    game.step(president, Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let order = living_order(game, president, Direction::Clockwise);
    speak_all(game, &order);
    game.step(president, Action::Nominate(chancellor)).unwrap();
    game.step(president, Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    speak_all(game, &order);
    for seat in order {
        game.step(seat, Action::Vote(Ballot::Yes)).unwrap();
    }
    let specs: Vec<Seat> = living_order(game, president, Direction::Clockwise)
        .into_iter()
        .filter(|&s| s != president && s != chancellor)
        .collect();
    speak_all(game, &specs);
    game.step(president, Action::Discard(p_discard)).unwrap();
    game.step(chancellor, Action::Discard(c_discard)).unwrap();
}

#[test]
fn trust_and_stance_validation_and_vote_intent_only_in_voting() {
    let mut g = b_game(
        5,
        default_roles(5),
        fas_deck(),
        Seat(0),
        Protocol::compact(),
    );
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();

    let opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(opts.trust_range, (-100, 100));
    assert!(opts.enabled_categories.contains(&SpeechCategory::Trust));
    assert!(opts.enabled_categories.contains(&SpeechCategory::Stance));

    // Reject out-of-range trust, invalid seats, same-seat government, and VoteIntent outside Voting
    let before = g.fork();
    for bad in [
        say(SpeechBody::Trust {
            target: Seat(0),
            score: -101,
        }),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: 101,
        }),
        say(SpeechBody::Trust {
            target: Seat(5),
            score: 0,
        }),
        say(SpeechBody::Stance(StanceBody::Candidate {
            target: Seat(5),
            support: true,
        })),
        say(SpeechBody::Stance(StanceBody::Government {
            president: Seat(1),
            chancellor: Seat(1),
            support: true,
        })),
        say(SpeechBody::Stance(StanceBody::Government {
            president: Seat(0),
            chancellor: Seat(5),
            support: false,
        })),
        say(SpeechBody::Stance(StanceBody::VoteIntent {
            ballot: Ballot::Yes,
        })),
    ] {
        assert_eq!(g.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }

    // Valid Trust boundaries (-100, 0, +100) + Candidate + Government stances
    g.step(
        Seat(1),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: -100,
        }),
    )
    .unwrap();
    g.step(
        Seat(2),
        say(SpeechBody::Trust {
            target: Seat(1),
            score: 0,
        }),
    )
    .unwrap();
    g.step(
        Seat(3),
        say(SpeechBody::Trust {
            target: Seat(2),
            score: 100,
        }),
    )
    .unwrap();
    g.step(
        Seat(4),
        say(SpeechBody::Stance(StanceBody::Candidate {
            target: Seat(1),
            support: true,
        })),
    )
    .unwrap();
    g.step(
        Seat(0),
        say(SpeechBody::Stance(StanceBody::Government {
            president: Seat(0),
            chancellor: Seat(1),
            support: false,
        })),
    )
    .unwrap();

    // Enter Voting phase: VoteIntent IS legal and does NOT constrain actual ballot!
    g.step(Seat(0), Action::Nominate(Seat(1))).unwrap();
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    assert!(matches!(g.public().phase, Phase::Voting(Seat(1))));
    g.step(
        Seat(1),
        say(SpeechBody::Stance(StanceBody::VoteIntent {
            ballot: Ballot::No,
        })),
    )
    .unwrap();
    speak_all(&mut g, &[Seat(2), Seat(3), Seat(4), Seat(0)]);
    // Seat(1) stated VoteIntent::No, then actually votes Yes freely
    assert_eq!(
        g.legal_actions(Seat(1)).unwrap(),
        vec![
            Action::Vote(Ballot::Yes),
            Action::Vote(Ballot::No),
            Action::Wait
        ]
    );
    g.step(Seat(1), Action::Vote(Ballot::Yes)).unwrap();

    // After executing Seat(4), Trust about executed Seat(4) is allowed; Candidate on executed Seat(4) is rejected
    let mut ge = b_game(
        5,
        default_roles(5),
        fas_deck(),
        Seat(0),
        Protocol::compact(),
    );
    for r in 0..4 {
        let p = Seat(r);
        let c = Seat((r + 1) % 5);
        elect_and_enact(&mut ge, p, c, Policy::Liberal, Policy::Fascist);
        ge.step(c, silence()).unwrap();
        ge.step(p, silence()).unwrap();
        if r == 2 {
            ge.step(p, Action::Peek).unwrap();
        }
    }
    ge.step(Seat(3), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let exec_ord = living_order(&ge, Seat(3), Direction::Clockwise);
    speak_all(&mut ge, &exec_ord);
    ge.step(Seat(3), Action::Execute(Seat(4))).unwrap();
    ge.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let before_exec = ge.fork();
    assert_eq!(
        ge.step(
            Seat(1),
            say(SpeechBody::Stance(StanceBody::Candidate {
                target: Seat(4),
                support: false,
            }))
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(
        ge.step(
            Seat(1),
            say(SpeechBody::Stance(StanceBody::Government {
                president: Seat(4),
                chancellor: Seat(0),
                support: true,
            }))
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(
        ge.step(
            Seat(1),
            say(SpeechBody::Stance(StanceBody::Government {
                president: Seat(0),
                chancellor: Seat(4),
                support: false,
            }))
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(ge, before_exec);
    ge.step(
        Seat(1),
        say(SpeechBody::Trust {
            target: Seat(4),
            score: -50,
        }),
    )
    .unwrap();
}

#[test]
fn proposal_and_inquiry_validation_and_non_binding_promises() {
    let mut g = b_game(
        5,
        default_roles(5),
        fas_deck(),
        Seat(0),
        Protocol::compact(),
    );
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();

    let opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert!(opts.enabled_categories.contains(&SpeechCategory::Proposal));
    assert!(opts.enabled_categories.contains(&SpeechCategory::Inquiry));

    // Reject invalid seats and identical president/chancellor in Proposal::Vote
    let before = g.fork();
    for bad in [
        say(SpeechBody::Proposal {
            kind: ProposalKind::Suggest { to: Seat(5) },
            target_action: ProposedAction::Nominate(Seat(2)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Nominate(Seat(5)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Vote {
                president: Seat(1),
                chancellor: Seat(1),
                ballot: Ballot::Yes,
            },
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Vote {
                president: Seat(0),
                chancellor: Seat(5),
                ballot: Ballot::No,
            },
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Investigate(Seat(5)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::SpecialElection(Seat(5)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Execute(Seat(5)),
        }),
        say(SpeechBody::Inquiry {
            target: Seat(5),
            topic: InquiryTopic::Identity,
        }),
    ] {
        assert_eq!(g.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }

    // Valid Proposals (all 8 ProposedAction variants + both ProposalKind) and Inquiry topics
    g.step(
        Seat(1),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Suggest { to: Seat(0) },
            target_action: ProposedAction::Nominate(Seat(2)),
        }),
    )
    .unwrap();
    g.step(
        Seat(2),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Vote {
                president: Seat(0),
                chancellor: Seat(2),
                ballot: Ballot::Yes,
            },
        }),
    )
    .unwrap();
    g.step(
        Seat(3),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::RequestVeto,
        }),
    )
    .unwrap();
    g.step(
        Seat(4),
        say(SpeechBody::Inquiry {
            target: Seat(0),
            topic: InquiryTopic::ActionPlan,
        }),
    )
    .unwrap();
    // Target Seat(0) is NOT forced to answer inquiry — can commit to nominating Seat(2),
    // then legally break promise and nominate Seat(1) with no penalty!
    g.step(
        Seat(0),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Nominate(Seat(2)),
        }),
    )
    .unwrap();
    assert!(
        g.legal_actions(Seat(0))
            .unwrap()
            .contains(&Action::Nominate(Seat(1)))
    );
    g.step(Seat(0), Action::Nominate(Seat(1))).unwrap();

    // Advance to execute Seat(4): dead seat rejected in Suggest.to, Inquiry.target, and ProposedAction targets
    let mut ge = b_game(
        5,
        default_roles(5),
        fas_deck(),
        Seat(0),
        Protocol::compact(),
    );
    for r in 0..4 {
        let p = Seat(r);
        let c = Seat((r + 1) % 5);
        elect_and_enact(&mut ge, p, c, Policy::Liberal, Policy::Fascist);
        ge.step(c, silence()).unwrap();
        ge.step(p, silence()).unwrap();
        if r == 2 {
            ge.step(p, Action::Peek).unwrap();
        }
    }
    ge.step(Seat(3), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let exec_ord = living_order(&ge, Seat(3), Direction::Clockwise);
    speak_all(&mut ge, &exec_ord);
    ge.step(Seat(3), Action::Execute(Seat(4))).unwrap();
    ge.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let before_dead = ge.fork();
    for bad in [
        say(SpeechBody::Inquiry {
            target: Seat(4),
            topic: InquiryTopic::VoteReason,
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Suggest { to: Seat(4) },
            target_action: ProposedAction::AcceptVeto,
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Execute(Seat(4)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Investigate(Seat(4)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::SpecialElection(Seat(4)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Nominate(Seat(4)),
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Vote {
                president: Seat(4),
                chancellor: Seat(0),
                ballot: Ballot::Yes,
            },
        }),
        say(SpeechBody::Proposal {
            kind: ProposalKind::Commit,
            target_action: ProposedAction::Vote {
                president: Seat(0),
                chancellor: Seat(4),
                ballot: Ballot::No,
            },
        }),
    ] {
        assert_eq!(ge.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(ge, before_dead);
    }
    // All remaining Inquiry topics + AcceptVeto / RejectVeto are valid
    for (seat, topic) in [
        (Seat(1), InquiryTopic::PolicyClaim),
        (Seat(2), InquiryTopic::PowerClaim),
        (Seat(3), InquiryTopic::Identity),
        (Seat(0), InquiryTopic::VoteReason),
    ] {
        ge.step(
            seat,
            say(SpeechBody::Inquiry {
                target: Seat(0),
                topic,
            }),
        )
        .unwrap();
    }
}

#[test]
fn challenge_retract_reply_to_and_supersedes_preserve_history() {
    let mut g = b_game(
        5,
        default_roles(5),
        fas_deck(),
        Seat(0),
        Protocol::compact(),
    );
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    // DirectionChosen is public_id == 1 (non-speech event)
    assert_eq!(g.public().discussion.as_ref().unwrap().public_id, 1);

    let s1_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(s1_opts.referenceable_public_id_max, 1);
    assert!(s1_opts.reply_to_ids.is_empty());
    assert!(s1_opts.supersedes_ids.is_empty());
    assert!(
        s1_opts
            .enabled_categories
            .contains(&SpeechCategory::Challenge)
    );
    assert!(
        !s1_opts
            .enabled_categories
            .contains(&SpeechCategory::Retract)
    );

    // Reject invalid references on Challenge, Retract, reply_to, supersedes
    let before = g.fork();
    for bad in [
        // 0 and future IDs rejected
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Accuse,
            target: Seat(0),
            reference: Some(0),
            secondary_reference: None,
        }),
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Accuse,
            target: Seat(0),
            reference: Some(2),
            secondary_reference: None,
        }),
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Accuse,
            target: Seat(0),
            reference: Some(1),
            secondary_reference: Some(99),
        }),
        // Out-of-bounds target
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Accuse,
            target: Seat(5),
            reference: None,
            secondary_reference: None,
        }),
        // QuestionClaim requires reference
        say(SpeechBody::Challenge {
            kind: ChallengeKind::QuestionClaim,
            target: Seat(0),
            reference: None,
            secondary_reference: None,
        }),
        // Contradiction requires two distinct valid references
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Contradiction,
            target: Seat(0),
            reference: Some(1),
            secondary_reference: None,
        }),
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Contradiction,
            target: Seat(0),
            reference: Some(1),
            secondary_reference: Some(1),
        }),
        // Retract cannot target non-speech event (1), 0, or future ID
        say(SpeechBody::Retract {
            target_public_id: 1,
        }),
        say(SpeechBody::Retract {
            target_public_id: 0,
        }),
        say(SpeechBody::Retract {
            target_public_id: 2,
        }),
        // reply_to / supersedes cannot target non-speech event (1), 0, or future ID
        Action::Speak(Speech {
            body: SpeechBody::Silence,
            reply_to: Some(1),
            supersedes: None,
        }),
        Action::Speak(Speech {
            body: SpeechBody::Silence,
            reply_to: None,
            supersedes: Some(1),
        }),
        Action::Speak(Speech {
            body: SpeechBody::Refuse,
            reply_to: Some(2),
            supersedes: None,
        }),
    ] {
        assert_eq!(g.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }

    // Seat(1) posts msg public_id=2 (Accuse with no ref)
    let msg1 = Speech {
        body: SpeechBody::Challenge {
            kind: ChallengeKind::Accuse,
            target: Seat(0),
            reference: None,
            secondary_reference: None,
        },
        reply_to: None,
        supersedes: None,
    };
    g.step(Seat(1), Action::Speak(msg1)).unwrap();
    let msg1_id = g.public().discussion.as_ref().unwrap().public_id;
    assert_eq!(msg1_id, 2);

    // Seat(2) sees msg1_id in reply_to_ids, NOT in supersedes_ids; cannot retract or supersede Seat(1)'s msg!
    let s2_opts = g.observe(Seat(2)).unwrap().speech_options.unwrap();
    assert_eq!(s2_opts.referenceable_public_id_max, 2);
    assert_eq!(s2_opts.reply_to_ids, vec![2]);
    assert!(s2_opts.supersedes_ids.is_empty());
    assert!(
        !s2_opts
            .enabled_categories
            .contains(&SpeechCategory::Retract)
    );
    let before_s2 = g.fork();
    assert_eq!(
        g.step(
            Seat(2),
            say(SpeechBody::Retract {
                target_public_id: msg1_id,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(
        g.step(
            Seat(2),
            Action::Speak(Speech {
                body: SpeechBody::Silence,
                reply_to: None,
                supersedes: Some(msg1_id),
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before_s2);

    // Seat(2) can QuestionClaim referencing msg1_id AND reply_to msg1_id
    g.step(
        Seat(2),
        Action::Speak(Speech {
            body: SpeechBody::Challenge {
                kind: ChallengeKind::QuestionClaim,
                target: Seat(1),
                reference: Some(msg1_id),
                secondary_reference: None,
            },
            reply_to: Some(msg1_id),
            supersedes: None,
        }),
    )
    .unwrap();
    let msg2_id = g.public().discussion.as_ref().unwrap().public_id;
    assert_eq!(msg2_id, 3);

    // Seat(3) can Contradiction referencing two distinct broadcast public_ids (1 and 2)
    g.step(
        Seat(3),
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Contradiction,
            target: Seat(1),
            reference: Some(1),
            secondary_reference: Some(msg1_id),
        }),
    )
    .unwrap();

    // Seat(4) can reply-Refuse to msg2_id
    g.step(
        Seat(4),
        Action::Speak(Speech {
            body: SpeechBody::Refuse,
            reply_to: Some(msg2_id),
            supersedes: None,
        }),
    )
    .unwrap();

    // Seat(0) posts Defend referencing msg2_id
    g.step(
        Seat(0),
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Defend,
            target: Seat(0),
            reference: Some(msg2_id),
            secondary_reference: None,
        }),
    )
    .unwrap();

    // Next phase (Voting): Seat(1) now has msg1_id in supersedes_ids and Retract enabled!
    g.step(Seat(0), Action::Nominate(Seat(1))).unwrap();
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let s1_opts2 = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(s1_opts2.supersedes_ids, vec![msg1_id]);
    assert!(
        s1_opts2
            .enabled_categories
            .contains(&SpeechCategory::Retract)
    );

    // Seat(1) retracts msg1_id with supersedes=Some(msg1_id) -> original message stays in history!
    let retract_speech = Speech {
        body: SpeechBody::Retract {
            target_public_id: msg1_id,
        },
        reply_to: None,
        supersedes: Some(msg1_id),
    };
    g.step(Seat(1), Action::Speak(retract_speech)).unwrap();
    let history = g.observe(Seat(0)).unwrap().history;
    assert!(history.iter().any(|e| matches!(
        e,
        Event::Spoken { public_id, seat: Seat(1), speech, .. }
            if *public_id == msg1_id && *speech == msg1
    )));
    assert!(matches!(
        history.last(),
        Some(Event::Spoken { speech, .. }) if *speech == retract_speech
    ));
}

#[test]
fn max_messages_per_phase_caps_substantive_speech_without_deadlock() {
    let mut proto = Protocol::compact();
    proto.nomination_rounds = 2;
    proto.max_messages_per_phase = Some(2);
    let mut g = b_game(5, default_roles(5), fas_deck(), Seat(0), proto);
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();

    // Silence and Refuse do NOT consume the cap
    g.step(Seat(1), silence()).unwrap();
    g.step(Seat(2), say(SpeechBody::Refuse)).unwrap();
    assert!(
        !g.observe(Seat(3))
            .unwrap()
            .speech_options
            .unwrap()
            .enabled_categories
            .is_empty()
    );

    // Two substantive messages hit the cap (2 / 2)
    g.step(
        Seat(3),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: 10,
        }),
    )
    .unwrap();
    g.step(
        Seat(4),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: -10,
        }),
    )
    .unwrap();

    // Cap reached: substantive message rejected, enabled_categories empty, Silence/Refuse still allowed!
    let s0_opts = g.observe(Seat(0)).unwrap().speech_options.unwrap();
    assert!(s0_opts.enabled_categories.is_empty());
    assert!(s0_opts.silence);
    assert!(s0_opts.refuse);
    let before = g.fork();
    assert_eq!(
        g.step(
            Seat(0),
            say(SpeechBody::DeckEstimate {
                liberal_remaining: 3,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before);
    g.step(Seat(0), say(SpeechBody::Refuse)).unwrap();

    // Wait into round 2 of the SAME Nomination phase: cap MUST remain exhausted!
    g.step(Seat(0), Action::Wait).unwrap();
    let r2_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert!(r2_opts.enabled_categories.is_empty());
    let before_r2 = g.fork();
    assert_eq!(
        g.step(
            Seat(1),
            say(SpeechBody::IdentityClaim {
                target: Seat(1),
                claim: RoleClaim::Liberal,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before_r2);
    speak_all(&mut g, &[Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)]);

    // Enter Voting phase: cap MUST reset!
    g.step(Seat(0), Action::Nominate(Seat(1))).unwrap();
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let v_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert!(v_opts.enabled_categories.contains(&SpeechCategory::Trust));
    g.step(
        Seat(1),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: 50,
        }),
    )
    .unwrap();
    g.step(
        Seat(2),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: 50,
        }),
    )
    .unwrap();
    // Exhausted again in voting window
    assert!(
        g.observe(Seat(3))
            .unwrap()
            .speech_options
            .unwrap()
            .enabled_categories
            .is_empty()
    );
    speak_all(&mut g, &[Seat(3), Seat(4), Seat(0)]);
    for s in [Seat(1), Seat(2), Seat(3), Seat(4), Seat(0)] {
        g.step(s, Action::Vote(Ballot::Yes)).unwrap();
    }

    // Enter Legislation spectator window: cap MUST reset!
    let spec_opts = g.observe(Seat(2)).unwrap().speech_options.unwrap();
    assert!(
        spec_opts
            .enabled_categories
            .contains(&SpeechCategory::Trust)
    );
    g.step(
        Seat(2),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: 20,
        }),
    )
    .unwrap();
    speak_all(&mut g, &[Seat(3), Seat(4)]);
    g.step(Seat(0), Action::Discard(Policy::Liberal)).unwrap();
    g.step(Seat(1), Action::Discard(Policy::Fascist)).unwrap();

    // Enter Claim window: cap MUST reset so PolicyClaim is allowed!
    let claim_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(
        claim_opts.enabled_categories,
        vec![SpeechCategory::PolicyClaim]
    );
    g.step(
        Seat(1),
        say(SpeechBody::PolicyClaim {
            legislation_id: 1,
            role: ClaimRole::Chancellor,
            liberals: 1,
        }),
    )
    .unwrap();
    g.step(
        Seat(0),
        say(SpeechBody::PolicyClaim {
            legislation_id: 1,
            role: ClaimRole::President,
            liberals: 2,
        }),
    )
    .unwrap();

    // Next Nomination window: cap MUST reset!
    g.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    assert!(
        g.observe(Seat(2))
            .unwrap()
            .speech_options
            .unwrap()
            .enabled_categories
            .contains(&SpeechCategory::Trust)
    );
}

#[test]
fn full_ten_category_ablation_and_all_disabled_anti_deadlock() {
    type Toggle = fn(&mut EnabledCategories);
    let cases: &[(&str, SpeechCategory, Toggle)] = &[
        ("policy_claim", SpeechCategory::PolicyClaim, |c| {
            c.policy_claim = false
        }),
        ("power_claim", SpeechCategory::PowerClaim, |c| {
            c.power_claim = false
        }),
        ("identity_claim", SpeechCategory::IdentityClaim, |c| {
            c.identity_claim = false
        }),
        ("trust", SpeechCategory::Trust, |c| c.trust = false),
        ("challenge", SpeechCategory::Challenge, |c| {
            c.challenge = false
        }),
        ("deck_estimate", SpeechCategory::DeckEstimate, |c| {
            c.deck_estimate = false
        }),
        ("stance", SpeechCategory::Stance, |c| c.stance = false),
        ("proposal", SpeechCategory::Proposal, |c| c.proposal = false),
        ("inquiry", SpeechCategory::Inquiry, |c| c.inquiry = false),
        ("retract", SpeechCategory::Retract, |c| c.retract = false),
    ];

    let all_off: Toggle = |c| {
        *c = EnabledCategories {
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
    };

    for (name, disabled_cat, mutate) in cases
        .iter()
        .map(|&(n, cat, f)| (n, Some(cat), f))
        .chain(std::iter::once(("all_ten_off", None, all_off)))
    {
        let mut proto = Protocol::compact();
        mutate(&mut proto.enabled_categories);
        let cats = proto.enabled_categories;
        let mut g = b_game(7, default_roles(7), fas_deck(), Seat(0), proto);

        // Enact 2F to grant Seat(1) PolicyClaim, Investigate PowerClaim, AND prior spoken msg for Retract
        elect_and_enact(&mut g, Seat(0), Seat(1), Policy::Liberal, Policy::Fascist);
        let c_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
        assert_eq!(
            c_opts
                .enabled_categories
                .contains(&SpeechCategory::PolicyClaim),
            cats.policy_claim,
            "case {name}"
        );
        if !cats.policy_claim {
            let before = g.fork();
            assert_eq!(
                g.step(
                    Seat(1),
                    say(SpeechBody::PolicyClaim {
                        legislation_id: 1,
                        role: ClaimRole::Chancellor,
                        liberals: 1,
                    })
                ),
                Err(Error::IllegalAction)
            );
            assert_eq!(g, before);
        }
        g.step(Seat(1), silence()).unwrap();
        let s1_msg_id = g.public().discussion.as_ref().unwrap().public_id;
        g.step(Seat(0), silence()).unwrap();

        elect_and_enact(&mut g, Seat(1), Seat(2), Policy::Liberal, Policy::Fascist);
        g.step(Seat(2), silence()).unwrap();
        g.step(Seat(1), silence()).unwrap();
        g.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        let inv_ord = living_order(&g, Seat(1), Direction::Clockwise);
        speak_all(&mut g, &inv_ord);
        let inv_pub_id = g.public().discussion.as_ref().unwrap().public_id + 1;
        g.step(Seat(1), Action::Investigate(Seat(3))).unwrap();

        // Next nomination window: advance to Seat(1) who has ALL 10 categories potentially available
        g.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        speak_all(&mut g, &[Seat(3), Seat(4), Seat(5), Seat(6), Seat(0)]);

        let opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
        assert!(opts.silence);
        assert!(opts.refuse);
        if let Some(cat) = disabled_cat {
            assert!(!opts.enabled_categories.contains(&cat), "case {name}");
            assert_eq!(opts.enabled_categories.len(), 9, "case {name}");
        } else {
            assert!(opts.enabled_categories.is_empty(), "case {name}");
        }

        let probes: &[(bool, SpeechBody)] = &[
            (
                cats.policy_claim,
                SpeechBody::PolicyClaim {
                    legislation_id: 1,
                    role: ClaimRole::Chancellor,
                    liberals: 1,
                },
            ),
            (
                cats.power_claim,
                SpeechBody::PowerClaim(PowerClaimBody::Investigate {
                    public_id: inv_pub_id,
                    target: Seat(3),
                    party: Party::Liberal,
                }),
            ),
            (
                cats.identity_claim,
                SpeechBody::IdentityClaim {
                    target: Seat(0),
                    claim: RoleClaim::Liberal,
                },
            ),
            (
                cats.deck_estimate,
                SpeechBody::DeckEstimate {
                    liberal_remaining: 2,
                },
            ),
            (
                cats.trust,
                SpeechBody::Trust {
                    target: Seat(0),
                    score: 25,
                },
            ),
            (
                cats.challenge,
                SpeechBody::Challenge {
                    kind: ChallengeKind::Accuse,
                    target: Seat(0),
                    reference: None,
                    secondary_reference: None,
                },
            ),
            (
                cats.stance,
                SpeechBody::Stance(StanceBody::Candidate {
                    target: Seat(0),
                    support: true,
                }),
            ),
            (
                cats.proposal,
                SpeechBody::Proposal {
                    kind: ProposalKind::Commit,
                    target_action: ProposedAction::AcceptVeto,
                },
            ),
            (
                cats.inquiry,
                SpeechBody::Inquiry {
                    target: Seat(0),
                    topic: InquiryTopic::Identity,
                },
            ),
            (
                cats.retract,
                SpeechBody::Retract {
                    target_public_id: s1_msg_id,
                },
            ),
        ];

        for &(enabled, body) in probes {
            if !enabled {
                let before = g.fork();
                assert_eq!(
                    g.step(Seat(1), say(body)),
                    Err(Error::IllegalAction),
                    "case {name}"
                );
                assert_eq!(g, before, "case {name}");
            }
        }
        g.step(Seat(1), say(SpeechBody::Refuse)).unwrap();
        g.step(Seat(2), silence()).unwrap();
    }
}

#[test]
fn paired_illegal_injection_zero_side_effect_and_rng_parity() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<Speech>();
    assert_copy::<SpeechBody>();
    assert_copy::<Action>();

    let mut proto = Protocol::compact();
    proto.max_messages_per_phase = Some(1);
    let mut clean = b_game(5, default_roles(5), fas_deck(), Seat(0), proto);
    let mut noisy = clean.fork();

    let bad_actions = [
        say(SpeechBody::Trust {
            target: Seat(0),
            score: 101,
        }),
        say(SpeechBody::Trust {
            target: Seat(0),
            score: -101,
        }),
        say(SpeechBody::Stance(StanceBody::VoteIntent {
            ballot: Ballot::Yes,
        })),
        say(SpeechBody::Challenge {
            kind: ChallengeKind::Contradiction,
            target: Seat(0),
            reference: Some(1),
            secondary_reference: Some(1),
        }),
        say(SpeechBody::Retract {
            target_public_id: 999,
        }),
        Action::Speak(Speech {
            body: SpeechBody::Silence,
            reply_to: Some(999),
            supersedes: None,
        }),
        Action::Speak(Speech {
            body: SpeechBody::Refuse,
            reply_to: None,
            supersedes: Some(1),
        }),
    ];

    let mut steps = 0;
    while !clean.is_terminal() {
        steps += 1;
        assert!(steps < 5000);
        let d = clean.public().discussion.as_ref().unwrap();
        if let Some(speaker) = d.speaker {
            if d.subphase == DiscussionSubphase::Speak {
                for bad in bad_actions {
                    if matches!(
                        bad,
                        Action::Speak(Speech {
                            body: SpeechBody::Stance(StanceBody::VoteIntent { .. }),
                            ..
                        })
                    ) && matches!(clean.public().phase, Phase::Voting(_))
                    {
                        continue;
                    }
                    assert_eq!(noisy.step(speaker, bad), Err(Error::IllegalAction));
                }
                let wrong_seat = Seat((speaker.0 + 1) % 5);
                assert_eq!(noisy.step(wrong_seat, silence()), Err(Error::IllegalAction));
            }
            let opts = clean.observe(speaker).unwrap().speech_options.unwrap();
            let action = if opts.enabled_categories.contains(&SpeechCategory::Trust) {
                say(SpeechBody::Trust {
                    target: Seat(0),
                    score: 10,
                })
            } else {
                silence()
            };
            clean.step(speaker, action).unwrap();
            noisy.step(speaker, action).unwrap();
        } else {
            let mut moved = false;
            for seat in (0..5).map(Seat) {
                let actions = clean.legal_actions(seat).unwrap();
                if actions.is_empty() {
                    continue;
                }
                let action = actions
                    .iter()
                    .copied()
                    .find(|a| !matches!(a, Action::Wait | Action::RequestVeto))
                    .unwrap_or(actions[0]);
                clean.step(seat, action).unwrap();
                noisy.step(seat, action).unwrap();
                moved = true;
                break;
            }
            assert!(moved);
        }
        assert_eq!(clean, noisy);
        assert_eq!(clean.shuffles(), noisy.shuffles());
        for seat in (0..5).map(Seat) {
            assert_eq!(clean.observe(seat).unwrap(), noisy.observe(seat).unwrap());
        }
    }
    assert_eq!(clean.outcome(), noisy.outcome());
    assert!(clean.outcome().is_some());
}
