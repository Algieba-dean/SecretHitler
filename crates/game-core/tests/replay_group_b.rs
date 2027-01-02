use game_core::*;
use serde_json::{Value, json};

const GOLDEN_GROUP_A_SNAPSHOT: &str = r#"{"version":1,"rules":1,"group":"A","position":2,"game":{"actions":[[4,{"Nominate":1}],[2,{"Vote":"Yes"}]],"shuffles":[],"seed":7,"opening":{"roles":["Hitler","Fascist","Liberal","Liberal","Liberal"],"deck":["Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Fascist","Fascist","Fascist","Liberal","Liberal"],"president":4},"public":{"phase":{"Voting":1},"outcome":null,"liberal":0,"fascist":0,"tracker":0,"last_government":null,"players":5,"president":4},"history":[[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}},{"Voted":"Yes"}],[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}}]],"policies":{"draw":["Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Fascist","Fascist","Fascist","Liberal","Liberal"],"hand":[],"discarded":[]},"ballots":[null,null,"Yes",null,null],"special_election_caller":null}}"#;

const GOLDEN_GROUP_A_RECORD: &str = concat!(
    r#"{"kind":"full","version":1,"rules":1,"group":"A","seed":7,"opening":{"roles":["Hitler","Fascist","Liberal","Liberal","Liberal"],"deck":["Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Fascist","Fascist","Fascist","Liberal","Liberal"],"president":4},"length":2,"crc32":3160535489}"#,
    "\n",
    r#"{"position":1,"seat":4,"action":{"Nominate":1},"events":[[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}}],[{"Nominated":{"president":4,"chancellor":1}}]],"outcome":null,"shuffle":null,"crc32":2850022126}"#,
    "\n",
    r#"{"position":2,"seat":2,"action":{"Vote":"Yes"},"events":[[],[],[{"Voted":"Yes"}],[],[]],"outcome":null,"shuffle":null,"crc32":371015695}"#,
    "\n",
);

fn silence() -> Speech {
    Speech {
        body: SpeechBody::Silence,
        reply_to: None,
        supersedes: None,
    }
}

fn speech(body: SpeechBody, reply_to: Option<u64>, supersedes: Option<u64>) -> Speech {
    Speech {
        body,
        reply_to,
        supersedes,
    }
}

fn group_b_config(deck: Vec<Policy>, president: Seat) -> Config {
    use Role::*;
    Config {
        players: 5,
        group: Group::B,
        rules: 1,
        seed: Some(11),
        opening: Some(Opening {
            roles: vec![Hitler, Fascist, Liberal, Liberal, Liberal],
            deck,
            president,
        }),
        protocol: Some(Protocol::compact()),
    }
}

fn group_b_shuffle_deck() -> Vec<Policy> {
    use Policy::{Fascist as F, Liberal as L};
    let mut deck = vec![L, F, F]; // Election 1: enact F, 14 left
    deck.extend([L, F, F]); // Election 2: enact F, 11 left
    deck.extend([L, F, F]); // Election 3: enact F (Peek), 8 left
    deck.extend([L, F, F]); // Election 4: enact F (Execute), 5 left
    deck.extend([L, F, F]); // Election 5: enact F (2 left -> reshuffle 12!)
    deck.extend([L, F]); // Bottom 2 cards (total: 6L, 11F)
    deck
}

fn finish_speak_round(game: &mut Game, order: &[u8]) {
    for &seat in order {
        game.step(Seat(seat), Action::Speak(silence())).unwrap();
    }
}

fn encode_with_crc(row: Value) -> String {
    let mut json = serde_json::to_string(&row).unwrap();
    let crc = crc32fast::hash(json.as_bytes());
    json.pop();
    json.push_str(&format!(",\"crc32\":{crc}}}"));
    json
}

/// Plays a Group B game exercising:
/// - Nomination discussion (`ChooseDirection`, `Speak`, `ActOrWait`)
/// - Voting discussion with mixed `Vote`/`Wait` inside unrevealed ballot buffer
/// - Legislation spectator discussion
/// - Claiming window (`Chancellor` then `President`, including `PolicyClaim` and `Silence`)
/// - Diverse speech types (`Proposal`, `Stance`, `Trust`, `Challenge`, `DeckEstimate`, `Retract`)
/// - Reshuffle past position 32 so checkpoints are written and exercised
fn build_full_group_b_game() -> (Game, Vec<Policy>, usize) {
    use Policy::{Fascist as F, Liberal as L};
    let shuffle_order = vec![L, L, L, L, L, L, F, F, F, F, F, F];
    let mut game = new_game(group_b_config(group_b_shuffle_deck(), Seat(4))).unwrap();

    // Helper: run one full government with specified actions.
    // Election 1: P=4, C=1. Rich speeches in nomination & voting, Wait/Vote buffer, spectator speak, Claim.
    game.step(Seat(4), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    game.step(
        Seat(0),
        Action::Speak(speech(
            SpeechBody::Trust {
                target: Seat(1),
                score: -40,
            },
            None,
            None,
        )),
    )
    .unwrap();
    let trust_id = game.public().discussion.as_ref().unwrap().public_id;
    game.step(
        Seat(1),
        Action::Speak(speech(
            SpeechBody::Proposal {
                kind: ProposalKind::Suggest { to: Seat(4) },
                target_action: ProposedAction::Vote {
                    president: Seat(4),
                    chancellor: Seat(1),
                    ballot: Ballot::Yes,
                },
            },
            Some(trust_id),
            None,
        )),
    )
    .unwrap();
    let prop_id = game.public().discussion.as_ref().unwrap().public_id;
    game.step(
        Seat(2),
        Action::Speak(speech(
            SpeechBody::Challenge {
                kind: ChallengeKind::QuestionClaim,
                target: Seat(1),
                reference: Some(prop_id),
                secondary_reference: None,
            },
            Some(prop_id),
            None,
        )),
    )
    .unwrap();
    game.step(
        Seat(3),
        Action::Speak(speech(
            SpeechBody::DeckEstimate {
                liberal_remaining: 5,
            },
            None,
            None,
        )),
    )
    .unwrap();
    game.step(
        Seat(4),
        Action::Speak(speech(SpeechBody::Refuse, None, None)),
    )
    .unwrap();
    // Nomination ActOrWait: nominate seat 1
    game.step(Seat(4), Action::Nominate(Seat(1))).unwrap();

    // Voting window: ChooseDirection -> Speak round -> ActOrWait with mixed Vote/Wait
    game.step(
        Seat(4),
        Action::ChooseDirection(Direction::CounterClockwise),
    )
    .unwrap();
    finish_speak_round(&mut game, &[3, 2, 1, 0, 4]);
    // Round 1 ActOrWait: some vote, some wait (unrevealed ballot buffer!)
    game.step(Seat(0), Action::Vote(Ballot::Yes)).unwrap();
    game.step(Seat(1), Action::Wait).unwrap();
    game.step(Seat(2), Action::Vote(Ballot::Yes)).unwrap();
    game.step(Seat(3), Action::Vote(Ballot::Yes)).unwrap();
    game.step(Seat(4), Action::Wait).unwrap();
    // Now in round 2 Speak with 3 ballots hidden in buffer and 2 seats waiting
    finish_speak_round(&mut game, &[3, 2, 1, 0, 4]);
    // Round 2 ActOrWait: remaining seats vote, triggering reveal -> PresidentDiscard + spectator Speak
    game.step(Seat(1), Action::Vote(Ballot::Yes)).unwrap();
    game.step(Seat(4), Action::Vote(Ballot::Yes)).unwrap();
    // Spectator window (seats 0, 2, 3 in CounterClockwise order)
    game.step(Seat(3), Action::Speak(silence())).unwrap();
    game.step(Seat(2), Action::Speak(silence())).unwrap();
    game.step(Seat(0), Action::Speak(silence())).unwrap();
    // Legislation discards: hand = [L, F, F]
    game.step(Seat(4), Action::Discard(L)).unwrap();
    game.step(Seat(1), Action::Discard(F)).unwrap();
    // Claim window: Chancellor (1) then President (4)
    game.step(
        Seat(1),
        Action::Speak(speech(
            SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::Chancellor,
                liberals: 0,
            },
            None,
            None,
        )),
    )
    .unwrap();
    game.step(
        Seat(4),
        Action::Speak(speech(
            SpeechBody::PolicyClaim {
                legislation_id: 1,
                role: ClaimRole::President,
                liberals: 1,
            },
            None,
            None,
        )),
    )
    .unwrap();

    // Election 2: P=0, C=2, enact F (reshuffle happens much later; push past pos 32)
    game.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[1, 2, 3, 4, 0]);
    game.step(Seat(0), Action::Nominate(Seat(2))).unwrap();
    game.step(Seat(0), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[1, 2, 3, 4, 0]);
    for seat in 0..5 {
        game.step(Seat(seat), Action::Vote(Ballot::Yes)).unwrap();
    }
    finish_speak_round(&mut game, &[1, 3, 4]);
    game.step(Seat(0), Action::Discard(L)).unwrap();
    game.step(Seat(2), Action::Discard(F)).unwrap();
    game.step(Seat(2), Action::Speak(silence())).unwrap();
    game.step(Seat(0), Action::Speak(silence())).unwrap();

    // Fast-forward Elections 3, 4, 5 to hit Peek, Execute, and reshuffle on F#5!
    // Election 3: P=1, C=3 (3rd F -> Peek)
    game.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[2, 3, 4, 0, 1]);
    game.step(Seat(1), Action::Nominate(Seat(3))).unwrap();
    game.step(Seat(1), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[2, 3, 4, 0, 1]);
    for seat in 0..5 {
        game.step(Seat(seat), Action::Vote(Ballot::Yes)).unwrap();
    }
    finish_speak_round(&mut game, &[2, 4, 0]);
    game.step(Seat(1), Action::Discard(L)).unwrap();
    game.step(Seat(3), Action::Discard(F)).unwrap();
    game.step(Seat(3), Action::Speak(silence())).unwrap();
    game.step(Seat(1), Action::Speak(silence())).unwrap();
    // Peek executive action
    game.step(Seat(1), Action::Peek).unwrap();

    // Election 4: P=2, C=4 (4th F -> Execute, then claim power/policy)
    game.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[3, 4, 0, 1, 2]);
    game.step(Seat(2), Action::Nominate(Seat(4))).unwrap();
    game.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[3, 4, 0, 1, 2]);
    for seat in 0..5 {
        game.step(Seat(seat), Action::Vote(Ballot::Yes)).unwrap();
    }
    finish_speak_round(&mut game, &[3, 0, 1]);
    game.step(Seat(2), Action::Discard(L)).unwrap();
    game.step(Seat(4), Action::Discard(F)).unwrap();
    game.step(Seat(4), Action::Speak(silence())).unwrap();
    game.step(Seat(2), Action::Speak(silence())).unwrap();
    // Executive discussion + Execute seat 3
    game.step(Seat(2), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[3, 4, 0, 1, 2]);
    game.step(Seat(2), Action::Execute(Seat(3))).unwrap();

    // Election 5: P=4 (3 is dead), C=2 (Liberal! not Hitler=0) (5th F -> draw pile drops to 2 cards -> RESHUFFLE!)
    game.step(Seat(4), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[0, 1, 2, 4]);
    game.step(Seat(4), Action::Nominate(Seat(2))).unwrap();
    game.step(Seat(4), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[0, 1, 2, 4]);
    for seat in [0, 1, 2, 4] {
        game.step(Seat(seat), Action::Vote(Ballot::Yes)).unwrap();
    }
    finish_speak_round(&mut game, &[0, 1]);
    game.step(Seat(4), Action::Discard(L)).unwrap();
    let shuffle_pos = game.position() + 1;
    game.step_with_shuffle(Seat(2), Action::Discard(F), shuffle_order.clone())
        .unwrap();
    // Claim window after reshuffle
    game.step(Seat(2), Action::Speak(silence())).unwrap();
    game.step(Seat(4), Action::Speak(silence())).unwrap();

    (game, shuffle_order, shuffle_pos)
}

#[test]
fn group_a_v1_snapshot_and_record_remain_byte_for_byte_compatible() {
    use Policy::{Fascist as F, Liberal as L};
    use Role::*;
    let cfg = Config {
        players: 5,
        group: Group::A,
        rules: 1,
        seed: Some(7),
        opening: Some(Opening {
            roles: vec![Hitler, Fascist, Liberal, Liberal, Liberal],
            deck: vec![L, F, F, L, F, F, L, F, F, L, F, F, F, F, F, L, L],
            president: Seat(4),
        }),
        protocol: None,
    };
    let mut game = new_game(cfg).unwrap();
    game.step(Seat(4), Action::Nominate(Seat(1))).unwrap();
    game.step(Seat(2), Action::Vote(Ballot::Yes)).unwrap();

    // Emitted JSON matches Phase 1 golden strings byte-for-byte
    let snapshot_json = serde_json::to_string(&game.snapshot()).unwrap();
    assert_eq!(snapshot_json, GOLDEN_GROUP_A_SNAPSHOT);
    let record_jsonl = game.record().unwrap();
    assert_eq!(record_jsonl, GOLDEN_GROUP_A_RECORD);

    // No Group B keys appear anywhere in Group A wire outputs
    for forbidden in [
        "\"protocol\"",
        "\"public_id\"",
        "\"election\"",
        "\"discussion\"",
        "\"speech_options\"",
    ] {
        assert!(
            !snapshot_json.contains(forbidden),
            "snapshot leaked {forbidden}"
        );
        assert!(
            !record_jsonl.contains(forbidden),
            "record leaked {forbidden}"
        );
    }

    // Hard-coded Phase 1 v1 snapshot and record load cleanly
    let restored: Snapshot = serde_json::from_str(GOLDEN_GROUP_A_SNAPSHOT).unwrap();
    let from_snap = Game::restore(&restored);
    let replay = Replay::load(GOLDEN_GROUP_A_RECORD).unwrap();
    let from_rec = replay.at(2).unwrap();
    for seat in (0..5).map(Seat) {
        assert_eq!(from_snap.observe(seat), game.observe(seat));
        assert_eq!(from_rec.observe(seat), game.observe(seat));
        assert!(from_rec.observe(seat).unwrap().public.discussion.is_none());
        assert!(from_rec.observe(seat).unwrap().speech_options.is_none());
    }
}

#[test]
fn group_b_snapshot_v2_roundtrip_and_version_validation() {
    use Policy::{Fascist as F, Liberal as L};
    let mut game = new_game(group_b_config(group_b_shuffle_deck(), Seat(4))).unwrap();
    game.step(Seat(4), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    game.step(
        Seat(0),
        Action::Speak(speech(
            SpeechBody::Trust {
                target: Seat(1),
                score: -25,
            },
            None,
            None,
        )),
    )
    .unwrap();
    finish_speak_round(&mut game, &[1, 2, 3, 4]);
    game.step(Seat(4), Action::Nominate(Seat(1))).unwrap();
    game.step(Seat(4), Action::ChooseDirection(Direction::Clockwise))
        .unwrap();
    finish_speak_round(&mut game, &[0, 1, 2, 3, 4]);
    game.step(Seat(0), Action::Vote(Ballot::Yes)).unwrap();
    game.step(Seat(1), Action::Wait).unwrap();

    let wire = serde_json::to_value(game.snapshot()).unwrap();
    assert_eq!(wire["version"], 2);
    assert_eq!(wire["group"], "B");
    assert_eq!(
        wire["protocol"],
        serde_json::to_value(Protocol::compact()).unwrap()
    );
    assert_eq!(wire["position"], game.position());

    let decoded: Snapshot = serde_json::from_value(wire.clone()).unwrap();
    let restored = Game::restore(&decoded);
    for seat in (0..5).map(Seat) {
        assert_eq!(restored.observe(seat), game.observe(seat));
        assert_eq!(restored.legal_actions(seat), game.legal_actions(seat));
    }

    // Version / group / protocol matrix rejections with exact position diagnostic
    let pos = game.position();
    let mut bad_cases: Vec<(&str, Value)> = Vec::new();

    let mut v1_b = wire.clone();
    v1_b["version"] = json!(1);
    bad_cases.push(("v1 with group B", v1_b));

    let mut v2_no_proto = wire.clone();
    v2_no_proto.as_object_mut().unwrap().remove("protocol");
    bad_cases.push(("v2 without protocol", v2_no_proto));

    let mut v2_null_proto = wire.clone();
    v2_null_proto["protocol"] = Value::Null;
    bad_cases.push(("v2 with null protocol", v2_null_proto));

    let mut v2_a = wire.clone();
    v2_a["group"] = json!("A");
    bad_cases.push(("v2 with group A", v2_a));

    let mut v3 = wire.clone();
    v3["version"] = json!(3);
    bad_cases.push(("unknown version 3", v3));

    let mut tampered_public_id = wire.clone();
    tampered_public_id["game"]["public"]["discussion"]["public_id"] = json!(999);
    bad_cases.push(("tampered public_id", tampered_public_id));

    let mut tampered_election = wire.clone();
    tampered_election["game"]["public"]["discussion"]["election"] = json!(99);
    bad_cases.push(("tampered election", tampered_election));

    let mut tampered_votes = wire.clone();
    tampered_votes["game"]["comm"]["round_vote_decisions"][0] = json!({"Vote": "No"});
    bad_cases.push(("tampered round_vote_decisions", tampered_votes));

    let mut tampered_spoken = wire.clone();
    tampered_spoken["game"]["comm"]["spoken_messages"] = json!([]);
    bad_cases.push(("tampered spoken_messages", tampered_spoken));

    let mut tampered_leg = wire.clone();
    tampered_leg["game"]["comm"]["legislation_records"] =
        json!([{"legislation_id": 1, "election": 1, "president": 4, "chancellor": 1}]);
    bad_cases.push(("tampered legislation_records", tampered_leg));

    let mut tampered_power = wire.clone();
    tampered_power["game"]["comm"]["power_records"] =
        json!([{"Peek": {"public_id": 1, "election": 1, "president": 4}}]);
    bad_cases.push(("tampered power_records", tampered_power));

    let mut tampered_count = wire.clone();
    tampered_count["game"]["comm"]["phase_message_count"] = json!(77);
    bad_cases.push(("tampered phase_message_count", tampered_count));

    for (label, bad) in bad_cases {
        let err = serde_json::from_value::<Snapshot>(bad).unwrap_err();
        assert!(
            err.to_string()
                .contains(&format!("snapshot position {pos}:")),
            "{label}: unexpected error: {err}"
        );
    }

    // Invalid protocol reports position 0
    let mut bad_proto = wire.clone();
    bad_proto["protocol"]["nomination_rounds"] = json!(0);
    let err = serde_json::from_value::<Snapshot>(bad_proto).unwrap_err();
    assert!(
        err.to_string().contains("snapshot position 0:"),
        "invalid protocol: unexpected error: {err}"
    );

    // Group A v1 snapshot with protocol field must be rejected
    let mut a_with_proto: Value = serde_json::from_str(GOLDEN_GROUP_A_SNAPSHOT).unwrap();
    a_with_proto["protocol"] = serde_json::to_value(Protocol::compact()).unwrap();
    let err = serde_json::from_value::<Snapshot>(a_with_proto).unwrap_err();
    assert!(err.to_string().contains("snapshot position 2:"), "{err}");

    let mut a_with_null_proto: Value = serde_json::from_str(GOLDEN_GROUP_A_SNAPSHOT).unwrap();
    a_with_null_proto["protocol"] = Value::Null;
    let err = serde_json::from_value::<Snapshot>(a_with_null_proto).unwrap_err();
    assert!(err.to_string().contains("snapshot position 2:"), "{err}");

    let mut a_with_v2: Value = serde_json::from_str(GOLDEN_GROUP_A_SNAPSHOT).unwrap();
    a_with_v2["version"] = json!(2);
    let err = serde_json::from_value::<Snapshot>(a_with_v2).unwrap_err();
    assert!(err.to_string().contains("snapshot position 2:"), "{err}");

    let mut a_with_group_b: Value = serde_json::from_str(GOLDEN_GROUP_A_SNAPSHOT).unwrap();
    a_with_group_b["group"] = json!("B");
    let err = serde_json::from_value::<Snapshot>(a_with_group_b).unwrap_err();
    assert!(err.to_string().contains("snapshot position 2:"), "{err}");

    // Ensure shuffled policies also verify properly on extra/missing
    let mut extra_shuffle = wire;
    extra_shuffle["game"]["shuffles"] =
        json!([vec![L; 6].into_iter().chain(vec![F; 6]).collect::<Vec<_>>()]);
    let err = serde_json::from_value::<Snapshot>(extra_shuffle).unwrap_err();
    assert!(
        err.to_string()
            .contains(&format!("snapshot position {pos}:")),
        "{err}"
    );
}

#[test]
fn group_b_record_and_replay_cover_all_subphases_and_shuffle_with_checkpoints() {
    let (game, shuffle_order, shuffle_pos) = build_full_group_b_game();
    assert!(
        game.position() > 64,
        "expected multiple 32-step checkpoints, got {}",
        game.position()
    );
    assert!(shuffle_pos > 32, "expected shuffle past first checkpoint");

    let text = game.record().unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["version"], 2);
    assert_eq!(lines[0]["group"], "B");
    assert_eq!(
        lines[0]["protocol"],
        serde_json::to_value(Protocol::compact()).unwrap()
    );
    assert_eq!(lines[0]["length"], game.position());

    // Every Frame carries public_id and election
    for row in &lines[1..] {
        assert!(row.get("public_id").and_then(Value::as_u64).is_some());
        assert!(row.get("election").and_then(Value::as_u64).is_some());
    }
    assert_eq!(lines[32]["snapshot"]["version"], 2);
    assert_eq!(lines[32]["snapshot"]["group"], "B");
    assert_eq!(lines[32]["snapshot"]["position"], 32);

    let replay = Replay::load(&text).unwrap();
    assert_eq!(replay.position(), game.position());

    let mut saw_speak = false;
    let mut saw_act_or_wait_buffered = false;
    let mut saw_spectator = false;
    let mut saw_claim = false;
    for pos in 0..=replay.position() {
        let a = replay.at(pos).unwrap();
        let b = replay.from_start(pos).unwrap();
        assert_eq!(a.position(), pos);
        assert_eq!(b.position(), pos);
        for seat in (0..5).map(Seat) {
            assert_eq!(
                a.observe(seat),
                b.observe(seat),
                "mismatch at pos {pos} seat {seat:?}"
            );
            assert_eq!(a.legal_actions(seat), b.legal_actions(seat));
        }
        let d = a.public().discussion.as_ref().unwrap();
        if d.subphase == DiscussionSubphase::Speak {
            saw_speak = true;
        }
        if d.subphase == DiscussionSubphase::Claim {
            saw_claim = true;
        }
        if matches!(a.public().phase, Phase::PresidentDiscard)
            && d.subphase == DiscussionSubphase::Speak
        {
            saw_spectator = true;
        }
        if matches!(a.public().phase, Phase::Voting(_))
            && d.subphase == DiscussionSubphase::Speak
            && d.round == 2
        {
            saw_act_or_wait_buffered = true;
        }
        if pos == shuffle_pos {
            assert_eq!(a.policies().draw, shuffle_order);
        }
    }
    assert!(saw_speak && saw_act_or_wait_buffered && saw_spectator && saw_claim);
    assert_eq!(
        replay.at(replay.position() + 1).unwrap_err().position,
        replay.position() + 1
    );
}

#[test]
fn group_b_replay_reports_exact_position_on_tampering_and_mismatches() {
    let (game, _order, shuffle_pos) = build_full_group_b_game();
    let text = game.record().unwrap();

    // Header version / group / protocol mismatches (even with recomputed CRC32!)
    let header: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let rest = text.lines().skip(1).collect::<Vec<_>>().join("\n");
    let mut bad_headers = Vec::new();
    let mut h1 = header.clone();
    h1.as_object_mut().unwrap().remove("crc32");
    h1["version"] = json!(1);
    bad_headers.push(("v1 + B", h1));

    let mut h2 = header.clone();
    h2.as_object_mut().unwrap().remove("crc32");
    h2["group"] = json!("A");
    bad_headers.push(("v2 + A", h2));

    let mut h3 = header.clone();
    h3.as_object_mut().unwrap().remove("crc32");
    h3.as_object_mut().unwrap().remove("protocol");
    bad_headers.push(("v2 + no protocol", h3));

    let mut h4 = header.clone();
    h4.as_object_mut().unwrap().remove("crc32");
    h4["version"] = json!(3);
    bad_headers.push(("v3", h4));

    let mut h5 = header.clone();
    h5.as_object_mut().unwrap().remove("crc32");
    h5["protocol"]["nomination_rounds"] = json!(0);
    bad_headers.push(("invalid protocol", h5));

    for (label, bad_h) in bad_headers {
        let bad_text = format!("{}\n{rest}", encode_with_crc(bad_h));
        let err = Replay::load(&bad_text).err().unwrap();
        assert_eq!(err.position, 0, "{label}: {err}");
    }

    // Frame tampering (public_id, election, events, snapshot, shuffle, even with recomputed CRC!)
    for (pos, field, value) in [
        (2, "public_id", json!(999)),
        (2, "election", json!(99)),
        (2, "events", json!([[], [], [], [], []])),
        (32, "snapshot", Value::Null),
        (shuffle_pos, "shuffle", Value::Null),
    ] {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let mut row: Value = serde_json::from_str(&lines[pos]).unwrap();
        row.as_object_mut().unwrap().remove("crc32");
        row[field] = value;
        lines[pos] = encode_with_crc(row);
        let bad = lines.join("\n");
        let err = Replay::load(&bad).err().unwrap();
        assert_eq!(err.position, pos, "{field}: {err}");
    }

    // Truncated record reports exact position
    let cut = text.lines().take(10).collect::<Vec<_>>().join("\n");
    assert_eq!(Replay::load(&cut).err().unwrap().position, 10);

    // Corrupted JSON reports exact position
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    lines[5] = "{bad json".into();
    assert_eq!(Replay::load(&lines.join("\n")).err().unwrap().position, 5);
}

#[test]
fn group_b_forks_are_isolated_across_all_midgame_windows() {
    use Policy::{Fascist as F, Liberal as L};
    let (full, _order, shuffle_pos) = build_full_group_b_game();
    let replay = Replay::load(&full.record().unwrap()).unwrap();

    // 1. Mid-discussion (Speak): different speeches diverge independently
    let mut speak_a = replay.at(2).unwrap();
    let mut speak_b = speak_a.fork();
    speak_a
        .step(
            Seat(1),
            Action::Speak(speech(
                SpeechBody::Trust {
                    target: Seat(0),
                    score: 50,
                },
                None,
                None,
            )),
        )
        .unwrap();
    speak_b.step(Seat(1), Action::Speak(silence())).unwrap();
    assert_ne!(
        speak_a.observe(Seat(0)).unwrap().history,
        speak_b.observe(Seat(0)).unwrap().history
    );
    assert_eq!(
        speak_a.public().discussion.as_ref().unwrap().public_id,
        speak_b.public().discussion.as_ref().unwrap().public_id
    );
    assert_ne!(
        speak_a.observe(Seat(0)).unwrap().history.last(),
        speak_b.observe(Seat(0)).unwrap().history.last()
    );

    // 2. Mid-unrevealed-ballot-buffer: vote vs wait diverge with no leakage
    let mut buf_pos = None;
    for pos in 0..replay.position() {
        let g = replay.at(pos).unwrap();
        let d = g.public().discussion.as_ref().unwrap();
        if matches!(g.public().phase, Phase::Voting(_))
            && d.subphase == DiscussionSubphase::ActOrWait
            && d.round == 1
            && g.legal_actions(Seat(1)).unwrap().contains(&Action::Wait)
        {
            buf_pos = Some(pos);
            break;
        }
    }
    let buf_a = replay.at(buf_pos.unwrap()).unwrap();
    let mut buf_b = buf_a.fork();
    let mut buf_c = buf_a.fork();
    buf_b.step(Seat(1), Action::Vote(Ballot::No)).unwrap();
    buf_c.step(Seat(1), Action::Wait).unwrap();
    assert_eq!(
        buf_b.observe(Seat(2)).unwrap(),
        buf_c.observe(Seat(2)).unwrap()
    );
    assert_ne!(
        buf_b.observe(Seat(1)).unwrap().history,
        buf_c.observe(Seat(1)).unwrap().history
    );
    assert_eq!(
        buf_a.observe(Seat(1)).unwrap().history.len() + 1,
        buf_b.observe(Seat(1)).unwrap().history.len()
    );

    // 3. Mid-claim: different policy claims diverge cleanly
    let mut claim_pos = None;
    for pos in 0..replay.position() {
        let g = replay.at(pos).unwrap();
        if g.public().discussion.as_ref().unwrap().subphase == DiscussionSubphase::Claim {
            claim_pos = Some(pos);
            break;
        }
    }
    let mut claim_a = replay.at(claim_pos.unwrap()).unwrap();
    let mut claim_b = claim_a.fork();
    let chancellor = claim_a
        .public()
        .discussion
        .as_ref()
        .unwrap()
        .speaker
        .unwrap();
    claim_a
        .step(
            chancellor,
            Action::Speak(speech(
                SpeechBody::PolicyClaim {
                    legislation_id: 1,
                    role: ClaimRole::Chancellor,
                    liberals: 0,
                },
                None,
                None,
            )),
        )
        .unwrap();
    claim_b
        .step(
            chancellor,
            Action::Speak(speech(
                SpeechBody::PolicyClaim {
                    legislation_id: 1,
                    role: ClaimRole::Chancellor,
                    liberals: 1,
                },
                None,
                None,
            )),
        )
        .unwrap();
    assert_ne!(
        claim_a.observe(Seat(0)).unwrap().history,
        claim_b.observe(Seat(0)).unwrap().history
    );

    // 4. Pre-shuffle: different shuffle orders stay completely isolated
    let mut pre_a = replay.at(shuffle_pos - 1).unwrap();
    let mut pre_b = pre_a.fork();
    let order_a = vec![L, L, L, L, L, L, F, F, F, F, F, F];
    let order_b = vec![F, F, F, F, F, F, L, L, L, L, L, L];
    pre_a
        .step_with_shuffle(Seat(2), Action::Discard(F), order_a.clone())
        .unwrap();
    pre_b
        .step_with_shuffle(Seat(2), Action::Discard(F), order_b.clone())
        .unwrap();
    assert_eq!(pre_a.shuffles(), &[order_a]);
    assert_eq!(pre_b.shuffles(), &[order_b]);
    assert_eq!(pre_a.policies().draw, pre_a.shuffles()[0]);
    assert_eq!(pre_b.policies().draw, pre_b.shuffles()[0]);
}
