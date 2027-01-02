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

fn refuse() -> Action {
    say(SpeechBody::Refuse)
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

fn elect_and_enter_discard(game: &mut Game, president: Seat, chancellor: Seat) {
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
    assert_eq!(game.public().phase, Phase::PresidentDiscard);
}

fn enact_with_discards(
    game: &mut Game,
    president: Seat,
    chancellor: Seat,
    p_discard: Policy,
    c_discard: Policy,
) {
    elect_and_enter_discard(game, president, chancellor);
    game.step(president, Action::Discard(p_discard)).unwrap();
    game.step(chancellor, Action::Discard(c_discard)).unwrap();
}

#[test]
fn policy_claim_in_claim_window_and_later_speak_rounds_with_validation() {
    let proto = Protocol::compact();
    let mut g = b_game(5, default_roles(5), fas_deck(), Seat(0), proto);

    // Enact legislation 1: hand [F, F, L], P discards F, C discards L -> F enacted
    enact_with_discards(&mut g, Seat(0), Seat(1), Policy::Fascist, Policy::Liberal);
    let d = g.public().discussion.as_ref().unwrap();
    assert_eq!(d.subphase, DiscussionSubphase::Claim);
    assert_eq!(d.legislation_id, 1);
    assert_eq!(d.speaker, Some(Seat(1)));
    assert_eq!(d.claim_role, Some(ClaimRole::Chancellor));

    let c_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert!(c_opts.in_claim_window);
    assert_eq!(c_opts.enabled_categories, vec![SpeechCategory::PolicyClaim]);
    assert_eq!(
        c_opts.claimable_legislations,
        vec![ClaimableLegislation {
            legislation_id: 1,
            election: 1,
            role: ClaimRole::Chancellor,
            max_liberals: 2,
        }]
    );
    assert!(c_opts.claimable_powers.is_empty());
    assert_eq!(c_opts.deck_estimate_range, (0, 6));

    // Reject unauthorized, out-of-range, and non-PolicyClaim bodies with zero side effects
    let before = g.fork();
    let illegal_chancellor_speeches = [
        say(SpeechBody::PolicyClaim {
            legislation_id: 1,
            role: ClaimRole::President,
            liberals: 1,
        }),
        say(SpeechBody::PolicyClaim {
            legislation_id: 0,
            role: ClaimRole::Chancellor,
            liberals: 1,
        }),
        say(SpeechBody::PolicyClaim {
            legislation_id: 2,
            role: ClaimRole::Chancellor,
            liberals: 1,
        }),
        say(SpeechBody::PolicyClaim {
            legislation_id: 1,
            role: ClaimRole::Chancellor,
            liberals: 3,
        }),
        say(SpeechBody::IdentityClaim {
            target: Seat(0),
            claim: RoleClaim::Liberal,
        }),
        say(SpeechBody::DeckEstimate {
            liberal_remaining: 4,
        }),
    ];
    for bad in illegal_chancellor_speeches {
        assert_eq!(g.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }
    // Wrong seat rejected
    assert_eq!(
        g.step(
            Seat(0),
            say(SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::President,
                liberals: 1,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before);

    // Chancellor may legally lie (actually saw [L, F] = 1L, claims 0L)
    let c_claim = SpeechBody::PolicyClaim {
        legislation_id: 1,
        role: ClaimRole::Chancellor,
        liberals: 0,
    };
    g.step(Seat(1), say(c_claim)).unwrap();

    // President claim window
    let p_opts = g.observe(Seat(0)).unwrap().speech_options.unwrap();
    assert!(p_opts.in_claim_window);
    assert_eq!(p_opts.enabled_categories, vec![SpeechCategory::PolicyClaim]);
    assert_eq!(
        p_opts.claimable_legislations,
        vec![ClaimableLegislation {
            legislation_id: 1,
            election: 1,
            role: ClaimRole::President,
            max_liberals: 3,
        }]
    );
    let before_p = g.fork();
    assert_eq!(
        g.step(
            Seat(0),
            say(SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::President,
                liberals: 4,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(
        g.step(
            Seat(0),
            say(SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::Chancellor,
                liberals: 1,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before_p);
    // President may legally claim 3L even though hand was [F, F, L]
    g.step(
        Seat(0),
        say(SpeechBody::PolicyClaim {
            legislation_id: 1,
            role: ClaimRole::President,
            liberals: 3,
        }),
    )
    .unwrap();

    // Enact legislation 2 with (1, 2): verify old legislation_id=1 is rejected in Claim 2 window
    enact_with_discards(&mut g, Seat(1), Seat(2), Policy::Fascist, Policy::Liberal);
    assert_eq!(g.public().discussion.as_ref().unwrap().legislation_id, 2);
    let before_c2 = g.fork();
    assert_eq!(
        g.step(
            Seat(2),
            say(SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::Chancellor,
                liberals: 0,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before_c2);
    g.step(
        Seat(2),
        say(SpeechBody::PolicyClaim {
            legislation_id: 2,
            role: ClaimRole::Chancellor,
            liberals: 2,
        }),
    )
    .unwrap();
    // Seat(1) held Chancellor in leg 1 and President in leg 2, but in Claim 2 ONLY (2, President) is legal
    let p2_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(
        p2_opts.claimable_legislations,
        vec![ClaimableLegislation {
            legislation_id: 2,
            election: 2,
            role: ClaimRole::President,
            max_liberals: 3,
        }]
    );
    let before_p2 = g.fork();
    assert_eq!(
        g.step(
            Seat(1),
            say(SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::Chancellor,
                liberals: 0,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before_p2);
    g.step(Seat(1), refuse()).unwrap();

    // Now in Nomination 3 Speak round: President is Seat(2), first speaker Clockwise is Seat(3)
    g.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    // Seat(3) has never held office -> PolicyClaim not enabled
    let s3_opts = g.observe(Seat(3)).unwrap().speech_options.unwrap();
    assert!(!s3_opts.in_claim_window);
    assert!(
        !s3_opts
            .enabled_categories
            .contains(&SpeechCategory::PolicyClaim)
    );
    assert!(s3_opts.claimable_legislations.is_empty());
    let before_s3 = g.fork();
    assert_eq!(
        g.step(
            Seat(3),
            say(SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::President,
                liberals: 1,
            })
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g, before_s3);
    g.step(Seat(3), silence()).unwrap();
    g.step(Seat(4), silence()).unwrap();
    g.step(Seat(0), silence()).unwrap();

    // Seat(1) speaks and CAN revise past legislation 1 (Chancellor) or 2 (President)
    let s1_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert!(
        s1_opts
            .enabled_categories
            .contains(&SpeechCategory::PolicyClaim)
    );
    assert_eq!(
        s1_opts.claimable_legislations,
        vec![
            ClaimableLegislation {
                legislation_id: 1,
                election: 1,
                role: ClaimRole::Chancellor,
                max_liberals: 2,
            },
            ClaimableLegislation {
                legislation_id: 2,
                election: 2,
                role: ClaimRole::President,
                max_liberals: 3,
            },
        ]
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
    // Seat(2) reiterates legislation 2 as Chancellor
    g.step(
        Seat(2),
        say(SpeechBody::PolicyClaim {
            legislation_id: 2,
            role: ClaimRole::Chancellor,
            liberals: 0,
        }),
    )
    .unwrap();
}

#[test]
fn power_claim_investigate_and_peek_authorization_and_lies() {
    let mut proto = Protocol::compact();
    proto.executive_rounds = 1;

    // 7p Investigate at 2F
    let mut g7 = b_game(7, default_roles(7), fas_deck(), Seat(0), proto);
    enact_with_discards(&mut g7, Seat(0), Seat(1), Policy::Liberal, Policy::Fascist);
    g7.step(Seat(1), silence()).unwrap();
    g7.step(Seat(0), silence()).unwrap();
    enact_with_discards(&mut g7, Seat(1), Seat(2), Policy::Liberal, Policy::Fascist);
    g7.step(Seat(2), silence()).unwrap();
    g7.step(Seat(1), silence()).unwrap();
    assert_eq!(g7.public().phase, Phase::Executive(Power::Investigate));
    g7.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    let inv_ord = living_order(&g7, Seat(1), Direction::Clockwise);
    speak_all(&mut g7, &inv_ord);
    g7.step(Seat(1), Action::Investigate(Seat(3))).unwrap();

    // Find the public_id assigned to Event::Investigated(Seat(3))
    let inv_public_id = g7
        .observe(Seat(0))
        .unwrap()
        .history
        .iter()
        .filter(|e| {
            !matches!(
                e,
                Event::Voted(_)
                    | Event::Hand(_)
                    | Event::Discarded(_)
                    | Event::PartyRevealed(_)
                    | Event::Peeked(_)
            )
        })
        .position(|e| matches!(e, Event::Investigated(Seat(3))))
        .unwrap() as u64
        + 1;

    // Next nomination window: President is Seat(2), Seat(1) is investigator
    g7.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    for seat in [Seat(3), Seat(4), Seat(5), Seat(6), Seat(0)] {
        let opts = g7.observe(seat).unwrap().speech_options.unwrap();
        assert!(opts.claimable_powers.is_empty());
        assert!(
            !opts
                .enabled_categories
                .contains(&SpeechCategory::PowerClaim)
        );
        let before = g7.fork();
        assert_eq!(
            g7.step(
                seat,
                say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
                    public_id: inv_public_id,
                    target: Seat(3),
                    party: Party::Liberal,
                }))
            ),
            Err(Error::IllegalAction)
        );
        assert_eq!(g7, before);
        g7.step(seat, silence()).unwrap();
    }

    let inv_opts = g7.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert!(
        inv_opts
            .enabled_categories
            .contains(&SpeechCategory::PowerClaim)
    );
    assert_eq!(
        inv_opts.claimable_powers,
        vec![ClaimablePower::Investigate {
            public_id: inv_public_id,
            election: 2,
            target: Seat(3),
        }]
    );
    let before_inv_claim = g7.fork();
    for bad in [
        say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
            public_id: inv_public_id + 1,
            target: Seat(3),
            party: Party::Liberal,
        })),
        say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
            public_id: inv_public_id,
            target: Seat(4),
            party: Party::Liberal,
        })),
        say(SpeechBody::PowerClaim(PowerClaimBody::Peek {
            public_id: inv_public_id,
            cards: [Policy::Liberal; 3],
        })),
    ] {
        assert_eq!(g7.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(g7, before_inv_claim);
    }
    // Seat(3) is actually Liberal; Seat(1) can legally lie and claim Fascist!
    g7.step(
        Seat(1),
        say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
            public_id: inv_public_id,
            target: Seat(3),
            party: Party::Fascist,
        })),
    )
    .unwrap();

    // 5p Peek at 3F
    let mut g5 = b_game(5, default_roles(5), fas_deck(), Seat(0), proto);
    for r in 0..3 {
        let p = Seat(r);
        let c = Seat((r + 1) % 5);
        enact_with_discards(&mut g5, p, c, Policy::Liberal, Policy::Fascist);
        g5.step(c, silence()).unwrap();
        g5.step(p, silence()).unwrap();
    }
    assert_eq!(g5.public().phase, Phase::Executive(Power::Peek));
    let peek_public_id = g5.public().discussion.as_ref().unwrap().public_id;
    let peek_election = g5.public().discussion.as_ref().unwrap().election;
    g5.step(Seat(2), Action::Peek).unwrap();

    // President is now Seat(3); Seat(2) is the peeker
    g5.step(Seat(3), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    for seat in [Seat(4), Seat(0), Seat(1)] {
        let opts = g5.observe(seat).unwrap().speech_options.unwrap();
        assert!(opts.claimable_powers.is_empty());
        let before = g5.fork();
        assert_eq!(
            g5.step(
                seat,
                say(SpeechBody::PowerClaim(PowerClaimBody::Peek {
                    public_id: peek_public_id,
                    cards: [Policy::Liberal; 3],
                }))
            ),
            Err(Error::IllegalAction)
        );
        assert_eq!(g5, before);
        g5.step(seat, silence()).unwrap();
    }

    let peek_opts = g5.observe(Seat(2)).unwrap().speech_options.unwrap();
    assert!(
        peek_opts
            .enabled_categories
            .contains(&SpeechCategory::PowerClaim)
    );
    assert_eq!(
        peek_opts.claimable_powers,
        vec![ClaimablePower::Peek {
            public_id: peek_public_id,
            election: peek_election,
        }]
    );
    let before_peek_claim = g5.fork();
    assert_eq!(
        g5.step(
            Seat(2),
            say(SpeechBody::PowerClaim(PowerClaimBody::Peek {
                public_id: peek_public_id + 99,
                cards: [Policy::Liberal; 3],
            }))
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(
        g5.step(
            Seat(2),
            say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
                public_id: peek_public_id,
                target: Seat(0),
                party: Party::Liberal,
            }))
        ),
        Err(Error::IllegalAction)
    );
    assert_eq!(g5, before_peek_claim);
    // Ordered 3 cards, lying allowed
    g5.step(
        Seat(2),
        say(SpeechBody::PowerClaim(PowerClaimBody::Peek {
            public_id: peek_public_id,
            cards: [Policy::Liberal, Policy::Fascist, Policy::Liberal],
        })),
    )
    .unwrap();
}

#[test]
fn identity_claim_and_deck_estimate_validation_and_executed_targets() {
    let mut g = b_game(
        5,
        default_roles(5),
        fas_deck(),
        Seat(0),
        Protocol::compact(),
    );
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();

    // Seat(1) speaks first
    let opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(
        opts.all_targets,
        vec![Seat(0), Seat(1), Seat(2), Seat(3), Seat(4)]
    );
    assert_eq!(
        opts.living_targets,
        vec![Seat(0), Seat(1), Seat(2), Seat(3), Seat(4)]
    );
    assert_eq!(opts.deck_estimate_range, (0, 6));
    assert!(
        opts.enabled_categories
            .contains(&SpeechCategory::IdentityClaim)
    );
    assert!(
        opts.enabled_categories
            .contains(&SpeechCategory::DeckEstimate)
    );

    let before = g.fork();
    for bad in [
        say(SpeechBody::IdentityClaim {
            target: Seat(5),
            claim: RoleClaim::Liberal,
        }),
        say(SpeechBody::DeckEstimate {
            liberal_remaining: 7,
        }),
        say(SpeechBody::DeckEstimate {
            liberal_remaining: 255,
        }),
    ] {
        assert_eq!(g.step(Seat(1), bad), Err(Error::IllegalAction));
        assert_eq!(g, before);
    }

    // All 4 RoleClaim variants + self + DeckEstimate boundary 0 and 6
    g.step(
        Seat(1),
        say(SpeechBody::IdentityClaim {
            target: Seat(1),
            claim: RoleClaim::Liberal,
        }),
    )
    .unwrap();
    g.step(
        Seat(2),
        say(SpeechBody::IdentityClaim {
            target: Seat(0),
            claim: RoleClaim::Hitler,
        }),
    )
    .unwrap();
    g.step(
        Seat(3),
        say(SpeechBody::IdentityClaim {
            target: Seat(0),
            claim: RoleClaim::NotHitler,
        }),
    )
    .unwrap();
    g.step(
        Seat(4),
        say(SpeechBody::IdentityClaim {
            target: Seat(1),
            claim: RoleClaim::Fascist,
        }),
    )
    .unwrap();
    g.step(
        Seat(0),
        say(SpeechBody::DeckEstimate {
            liberal_remaining: 0,
        }),
    )
    .unwrap();
    g.step(Seat(0), Action::Nominate(Seat(1))).unwrap();
    g.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    g.step(
        Seat(1),
        say(SpeechBody::DeckEstimate {
            liberal_remaining: 6,
        }),
    )
    .unwrap();

    // Advance to execute Seat(4), then verify Seat(4) is in all_targets but not living_targets,
    // and IdentityClaim targeting executed Seat(4) is still legal!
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
        enact_with_discards(&mut ge, p, c, Policy::Liberal, Policy::Fascist);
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
    let opts_after_exec = ge.observe(Seat(1)).unwrap().speech_options.unwrap();
    assert_eq!(
        opts_after_exec.living_targets,
        vec![Seat(0), Seat(1), Seat(2), Seat(3)]
    );
    assert_eq!(
        opts_after_exec.all_targets,
        vec![Seat(0), Seat(1), Seat(2), Seat(3), Seat(4)]
    );
    ge.step(
        Seat(1),
        say(SpeechBody::IdentityClaim {
            target: Seat(4),
            claim: RoleClaim::Fascist,
        }),
    )
    .unwrap();
}

#[test]
fn paired_hidden_state_zero_leakage_for_policy_investigate_and_peek() {
    use Policy::{Fascist as F, Liberal as L};
    let proto = Protocol::compact();

    // 1. Policy cards: [L, L, L] vs [F, F, F] for the first government, enacting L vs F?
    // Keep the enacted policy IDENTICAL (L) — compare [L, L, L] vs [F, L, L] (wait:
    // prompt asks BBB vs FFF for dealt cards — wait, enacting L vs F changes public board!
    // What keeps public board identical is [L, L, F] vs [L, F, F] enacting L, OR checking
    // during PresidentDiscard/Claim? Actually, if both enact L, then [L, L, F] vs [L, F, F]
    // have identical public events! Better yet, compare [L, L, F] (P discards F, C discards L -> L)
    // vs [L, F, F] (P discards F, C discards F -> L): completely different private hands for both
    // P and C, IDENTICAL public state & history!)
    let mut deck_a = vec![L, L, F, L, L, L, L, F, F, F, F, F, F, F, F, F, F];
    let mut deck_b = vec![L, F, F, L, L, L, L, L, F, F, F, F, F, F, F, F, F];
    deck_a.truncate(17);
    deck_b.truncate(17);
    let mut ga = b_game(5, default_roles(5), deck_a, Seat(0), proto);
    let mut gb = b_game(5, default_roles(5), deck_b, Seat(0), proto);
    enact_with_discards(&mut ga, Seat(0), Seat(1), Policy::Fascist, Policy::Liberal);
    enact_with_discards(&mut gb, Seat(0), Seat(1), Policy::Fascist, Policy::Fascist);
    for seat in (0..5).map(Seat) {
        assert_eq!(
            ga.observe(seat).unwrap().public,
            gb.observe(seat).unwrap().public
        );
        assert_eq!(
            ga.observe(seat).unwrap().speech_options,
            gb.observe(seat).unwrap().speech_options
        );
        if seat != Seat(0) && seat != Seat(1) {
            assert_eq!(
                ga.observe(seat).unwrap().history,
                gb.observe(seat).unwrap().history
            );
        }
    }
    // Actor (Chancellor) is NOT pruned by private truth — can claim 0, 1, or 2 in both!
    for libs in 0..=2 {
        let mut fa = ga.fork();
        let mut fb = gb.fork();
        let msg = say(SpeechBody::PolicyClaim {
            legislation_id: 1,
            role: ClaimRole::Chancellor,
            liberals: libs,
        });
        fa.step(Seat(1), msg).unwrap();
        fb.step(Seat(1), msg).unwrap();
    }

    // 2. Investigate party: Seat(3) is Liberal vs Fascist
    let roles_lib = vec![
        Role::Hitler,
        Role::Fascist,
        Role::Fascist,
        Role::Liberal,
        Role::Liberal,
        Role::Liberal,
        Role::Liberal,
    ];
    let roles_fas = vec![
        Role::Hitler,
        Role::Fascist,
        Role::Liberal,
        Role::Fascist,
        Role::Liberal,
        Role::Liberal,
        Role::Liberal,
    ];
    let mut gi_l = b_game(7, roles_lib, fas_deck(), Seat(0), proto);
    let mut gi_f = b_game(7, roles_fas, fas_deck(), Seat(0), proto);
    for g in [&mut gi_l, &mut gi_f] {
        enact_with_discards(g, Seat(0), Seat(1), Policy::Liberal, Policy::Fascist);
        g.step(Seat(1), silence()).unwrap();
        g.step(Seat(0), silence()).unwrap();
        enact_with_discards(g, Seat(1), Seat(2), Policy::Liberal, Policy::Fascist);
        g.step(Seat(2), silence()).unwrap();
        g.step(Seat(1), silence()).unwrap();
        g.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        speak_all(g, &living_order(g, Seat(1), Direction::Clockwise));
        g.step(Seat(1), Action::Investigate(Seat(3))).unwrap();
        g.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        for s in [Seat(3), Seat(4), Seat(5), Seat(6), Seat(0)] {
            g.step(s, silence()).unwrap();
        }
    }
    for seat in (0..7).map(Seat) {
        assert_eq!(
            gi_l.observe(seat).unwrap().public,
            gi_f.observe(seat).unwrap().public
        );
        assert_eq!(
            gi_l.observe(seat).unwrap().speech_options,
            gi_f.observe(seat).unwrap().speech_options
        );
        if seat != Seat(1) {
            assert_eq!(
                gi_l.observe(seat).unwrap().history,
                gi_f.observe(seat).unwrap().history
            );
        }
    }
    // Investigator can legally claim either party in both games
    let pub_id = match gi_l
        .observe(Seat(1))
        .unwrap()
        .speech_options
        .unwrap()
        .claimable_powers[0]
    {
        ClaimablePower::Investigate { public_id, .. } => public_id,
        _ => unreachable!(),
    };
    for party in [Party::Liberal, Party::Fascist] {
        let mut fl = gi_l.fork();
        let mut ff = gi_f.fork();
        let msg = say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
            public_id: pub_id,
            target: Seat(3),
            party,
        }));
        fl.step(Seat(1), msg).unwrap();
        ff.step(Seat(1), msg).unwrap();
    }

    // 3. Peek cards: [L, L, L] vs [F, F, F] after 3F (9 cards consumed)
    let deck_pl = vec![F, F, L, F, F, L, F, F, L, L, L, L, F, F, F, F, F];
    let deck_pf = vec![F, F, L, F, F, L, F, F, L, F, F, F, L, L, L, F, F];
    let mut gp_l = b_game(5, default_roles(5), deck_pl, Seat(0), proto);
    let mut gp_f = b_game(5, default_roles(5), deck_pf, Seat(0), proto);
    for g in [&mut gp_l, &mut gp_f] {
        for r in 0..3 {
            let p = Seat(r);
            let c = Seat((r + 1) % 5);
            enact_with_discards(g, p, c, Policy::Liberal, Policy::Fascist);
            g.step(c, silence()).unwrap();
            g.step(p, silence()).unwrap();
        }
        g.step(Seat(2), Action::Peek).unwrap();
        g.step(Seat(3), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        for s in [Seat(4), Seat(0), Seat(1)] {
            g.step(s, silence()).unwrap();
        }
    }
    for seat in (0..5).map(Seat) {
        assert_eq!(
            gp_l.observe(seat).unwrap().public,
            gp_f.observe(seat).unwrap().public
        );
        assert_eq!(
            gp_l.observe(seat).unwrap().speech_options,
            gp_f.observe(seat).unwrap().speech_options
        );
        if seat != Seat(2) {
            assert_eq!(
                gp_l.observe(seat).unwrap().history,
                gp_f.observe(seat).unwrap().history
            );
        }
    }
}

#[test]
fn ablation_toggles_disable_each_factual_category_without_deadlock() {
    type CategoryToggle = fn(&mut EnabledCategories);
    let cases: &[(&str, CategoryToggle)] = &[
        ("policy_claim", |c| c.policy_claim = false),
        ("power_claim", |c| c.power_claim = false),
        ("identity_claim", |c| c.identity_claim = false),
        ("deck_estimate", |c| c.deck_estimate = false),
        ("all_four", |c| {
            c.policy_claim = false;
            c.power_claim = false;
            c.identity_claim = false;
            c.deck_estimate = false;
        }),
    ];

    for (name, mutate) in cases {
        let mut proto = Protocol::compact();
        mutate(&mut proto.enabled_categories);
        let cats = proto.enabled_categories;
        let mut g = b_game(7, default_roles(7), fas_deck(), Seat(0), proto);

        // Enact 2F to acquire both a PolicyClaim record and an Investigate PowerClaim record
        enact_with_discards(&mut g, Seat(0), Seat(1), Policy::Liberal, Policy::Fascist);
        let c_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
        assert_eq!(
            c_opts
                .enabled_categories
                .contains(&SpeechCategory::PolicyClaim),
            cats.policy_claim,
            "case {name}: Claim window policy_claim toggle"
        );
        assert_eq!(
            c_opts.claimable_legislations.is_empty(),
            !cats.policy_claim,
            "case {name}: Claim window claimable_legislations"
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
        g.step(Seat(1), refuse()).unwrap();
        g.step(Seat(0), silence()).unwrap();

        enact_with_discards(&mut g, Seat(1), Seat(2), Policy::Liberal, Policy::Fascist);
        g.step(Seat(2), silence()).unwrap();
        g.step(Seat(1), silence()).unwrap();
        g.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        let inv_ord = living_order(&g, Seat(1), Direction::Clockwise);
        speak_all(&mut g, &inv_ord);
        g.step(Seat(1), Action::Investigate(Seat(3))).unwrap();

        // Next Nomination Speak window: Seat(1) has BOTH PolicyClaim and PowerClaim records
        g.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
            .unwrap();
        for s in [Seat(3), Seat(4), Seat(5), Seat(6), Seat(0)] {
            let opts = g.observe(s).unwrap().speech_options.unwrap();
            assert_eq!(
                opts.enabled_categories
                    .contains(&SpeechCategory::IdentityClaim),
                cats.identity_claim,
                "case {name}"
            );
            assert_eq!(
                opts.enabled_categories
                    .contains(&SpeechCategory::DeckEstimate),
                cats.deck_estimate,
                "case {name}"
            );
            if !cats.identity_claim {
                let before = g.fork();
                assert_eq!(
                    g.step(
                        s,
                        say(SpeechBody::IdentityClaim {
                            target: Seat(0),
                            claim: RoleClaim::Liberal,
                        })
                    ),
                    Err(Error::IllegalAction)
                );
                assert_eq!(g, before);
            }
            if !cats.deck_estimate {
                let before = g.fork();
                assert_eq!(
                    g.step(
                        s,
                        say(SpeechBody::DeckEstimate {
                            liberal_remaining: 3,
                        })
                    ),
                    Err(Error::IllegalAction)
                );
                assert_eq!(g, before);
            }
            g.step(s, silence()).unwrap();
        }

        let s1_opts = g.observe(Seat(1)).unwrap().speech_options.unwrap();
        assert_eq!(
            s1_opts
                .enabled_categories
                .contains(&SpeechCategory::PolicyClaim),
            cats.policy_claim,
            "case {name}"
        );
        assert_eq!(
            s1_opts.claimable_legislations.is_empty(),
            !cats.policy_claim,
            "case {name}"
        );
        assert_eq!(
            s1_opts
                .enabled_categories
                .contains(&SpeechCategory::PowerClaim),
            cats.power_claim,
            "case {name}"
        );
        assert_eq!(
            s1_opts.claimable_powers.is_empty(),
            !cats.power_claim,
            "case {name}"
        );
        assert!(s1_opts.silence);
        assert!(s1_opts.refuse);
        if !cats.power_claim {
            let inv_id = g
                .observe(Seat(0))
                .unwrap()
                .history
                .iter()
                .filter(|e| {
                    !matches!(
                        e,
                        Event::Voted(_)
                            | Event::Hand(_)
                            | Event::Discarded(_)
                            | Event::PartyRevealed(_)
                            | Event::Peeked(_)
                    )
                })
                .position(|e| matches!(e, Event::Investigated(Seat(3))))
                .unwrap() as u64
                + 1;
            let before = g.fork();
            assert_eq!(
                g.step(
                    Seat(1),
                    say(SpeechBody::PowerClaim(PowerClaimBody::Investigate {
                        public_id: inv_id,
                        target: Seat(3),
                        party: Party::Liberal,
                    }))
                ),
                Err(Error::IllegalAction)
            );
            assert_eq!(g, before);
        }
        g.step(Seat(1), refuse()).unwrap();
        g.step(Seat(2), silence()).unwrap();
    }
}
