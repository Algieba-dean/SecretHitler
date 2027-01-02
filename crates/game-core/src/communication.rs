use crate::{
    Action, Ballot, Error, Event, Game, Party, Phase, Policy, Power, Seat,
    legislation::ShuffleSource,
};
use serde::{Deserialize, Serialize};

const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnabledCategories {
    pub policy_claim: bool,
    pub power_claim: bool,
    pub identity_claim: bool,
    pub trust: bool,
    pub challenge: bool,
    pub deck_estimate: bool,
    pub stance: bool,
    pub proposal: bool,
    pub inquiry: bool,
    pub retract: bool,
}

impl Default for EnabledCategories {
    fn default() -> Self {
        Self {
            policy_claim: true,
            power_claim: true,
            identity_claim: true,
            trust: true,
            challenge: true,
            deck_estimate: true,
            stance: true,
            proposal: true,
            inquiry: true,
            retract: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Protocol {
    pub version: u32,
    pub nomination_rounds: u8,
    pub voting_rounds: u8,
    pub executive_rounds: u8,
    pub legislation_spectator_rounds: u8,
    pub enabled_categories: EnabledCategories,
    pub max_messages_per_phase: Option<u32>,
}

impl Protocol {
    pub fn standard() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            nomination_rounds: 2,
            voting_rounds: 4,
            executive_rounds: 4,
            legislation_spectator_rounds: 1,
            enabled_categories: EnabledCategories::default(),
            max_messages_per_phase: None,
        }
    }

    pub fn compact() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            nomination_rounds: 1,
            voting_rounds: 2,
            executive_rounds: 2,
            legislation_spectator_rounds: 1,
            enabled_categories: EnabledCategories::default(),
            max_messages_per_phase: None,
        }
    }

    pub fn relaxed() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            nomination_rounds: 3,
            voting_rounds: 6,
            executive_rounds: 6,
            legislation_spectator_rounds: 1,
            enabled_categories: EnabledCategories::default(),
            max_messages_per_phase: None,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.version != PROTOCOL_VERSION
            || self.nomination_rounds == 0
            || self.voting_rounds == 0
            || self.executive_rounds == 0
            || self.max_messages_per_phase == Some(0)
        {
            return Err(Error::Protocol);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Clockwise,
    CounterClockwise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiscussionSubphase {
    ChooseDirection,
    Speak,
    ActOrWait,
    Claim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClaimRole {
    Chancellor,
    President,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscussionState {
    pub public_id: u64,
    pub election: u32,
    pub legislation_id: u32,
    pub subphase: DiscussionSubphase,
    pub round: u8,
    pub max_rounds: u8,
    pub direction: Option<Direction>,
    pub speaker: Option<Seat>,
    pub claim_role: Option<ClaimRole>,
}

impl DiscussionState {
    pub(crate) fn initial(protocol: &Protocol) -> Self {
        Self {
            public_id: 0,
            election: 1,
            legislation_id: 0,
            subphase: DiscussionSubphase::ChooseDirection,
            round: 1,
            max_rounds: protocol.nomination_rounds,
            direction: None,
            speaker: None,
            claim_role: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoleClaim {
    Liberal,
    Fascist,
    Hitler,
    NotHitler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerClaimBody {
    Investigate {
        public_id: u64,
        target: Seat,
        party: Party,
    },
    Peek {
        public_id: u64,
        cards: [Policy; 3],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeechCategory {
    PolicyClaim,
    PowerClaim,
    IdentityClaim,
    Trust,
    Challenge,
    DeckEstimate,
    Stance,
    Proposal,
    Inquiry,
    Retract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StanceBody {
    Candidate {
        target: Seat,
        support: bool,
    },
    Government {
        president: Seat,
        chancellor: Seat,
        support: bool,
    },
    VoteIntent {
        ballot: Ballot,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProposalKind {
    Suggest { to: Seat },
    Commit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProposedAction {
    Nominate(Seat),
    Vote {
        president: Seat,
        chancellor: Seat,
        ballot: Ballot,
    },
    Investigate(Seat),
    SpecialElection(Seat),
    Execute(Seat),
    RequestVeto,
    AcceptVeto,
    RejectVeto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeKind {
    Accuse,
    Defend,
    QuestionClaim,
    Contradiction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InquiryTopic {
    PolicyClaim,
    PowerClaim,
    Identity,
    VoteReason,
    ActionPlan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeechBody {
    Silence,
    Refuse,
    PolicyClaim {
        legislation_id: u32,
        role: ClaimRole,
        liberals: u8,
    },
    PowerClaim(PowerClaimBody),
    IdentityClaim {
        target: Seat,
        claim: RoleClaim,
    },
    DeckEstimate {
        liberal_remaining: u8,
    },
    Trust {
        target: Seat,
        score: i8,
    },
    Stance(StanceBody),
    Proposal {
        kind: ProposalKind,
        target_action: ProposedAction,
    },
    Inquiry {
        target: Seat,
        topic: InquiryTopic,
    },
    Challenge {
        kind: ChallengeKind,
        target: Seat,
        reference: Option<u64>,
        secondary_reference: Option<u64>,
    },
    Retract {
        target_public_id: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    pub body: SpeechBody,
    pub reply_to: Option<u64>,
    pub supersedes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimableLegislation {
    pub legislation_id: u32,
    pub election: u32,
    pub role: ClaimRole,
    pub max_liberals: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClaimablePower {
    Investigate {
        public_id: u64,
        election: u32,
        target: Seat,
    },
    Peek {
        public_id: u64,
        election: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechOptions {
    pub silence: bool,
    pub refuse: bool,
    pub in_claim_window: bool,
    pub enabled_categories: Vec<SpeechCategory>,
    pub claimable_legislations: Vec<ClaimableLegislation>,
    pub claimable_powers: Vec<ClaimablePower>,
    pub deck_estimate_range: (u8, u8),
    pub trust_range: (i8, i8),
    pub living_targets: Vec<Seat>,
    pub all_targets: Vec<Seat>,
    pub referenceable_public_id_max: u64,
    pub reply_to_ids: Vec<u64>,
    pub supersedes_ids: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PublicLegislationRecord {
    pub(crate) legislation_id: u32,
    pub(crate) election: u32,
    pub(crate) president: Seat,
    pub(crate) chancellor: Seat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PublicPowerRecord {
    Investigate {
        public_id: u64,
        election: u32,
        president: Seat,
        target: Seat,
    },
    Peek {
        public_id: u64,
        election: u32,
        president: Seat,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum RoundVoteDecision {
    Vote(Ballot),
    Wait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SpeakContext {
    Round,
    LegislationSpectator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SpokenRef {
    pub(crate) public_id: u64,
    pub(crate) seat: Seat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CommunicationState {
    pub(crate) protocol: Protocol,
    pub(crate) queue: Vec<Seat>,
    pub(crate) round_vote_decisions: Vec<Option<RoundVoteDecision>>,
    pub(crate) speak_context: SpeakContext,
    pub(crate) pending_power: Option<Power>,
    pub(crate) legislation_records: Vec<PublicLegislationRecord>,
    pub(crate) power_records: Vec<PublicPowerRecord>,
    #[serde(default)]
    pub(crate) spoken_messages: Vec<SpokenRef>,
    #[serde(default)]
    pub(crate) phase_message_count: u32,
}

impl CommunicationState {
    pub(crate) fn new(protocol: Protocol, players: u8) -> Self {
        Self {
            protocol,
            queue: Vec::new(),
            round_vote_decisions: vec![None; players as usize],
            speak_context: SpeakContext::Round,
            pending_power: None,
            legislation_records: Vec::new(),
            power_records: Vec::new(),
            spoken_messages: Vec::new(),
            phase_message_count: 0,
        }
    }

    pub(crate) fn cap_reached(&self) -> bool {
        self.protocol
            .max_messages_per_phase
            .is_some_and(|cap| self.phase_message_count >= cap)
    }
}

fn max_liberals(role: ClaimRole) -> u8 {
    match role {
        ClaimRole::Chancellor => 2,
        ClaimRole::President => 3,
    }
}

const DECK_ESTIMATE_MAX: u8 = 6;
const TRUST_MIN: i8 = -100;
const TRUST_MAX: i8 = 100;

fn build_speaker_queue(
    players: u8,
    executed: &[Seat],
    president: Seat,
    direction: Direction,
) -> Vec<Seat> {
    let n = players as usize;
    let start = president.0 as usize;
    let mut order = Vec::with_capacity(n);
    for offset in 1..=n {
        let idx = match direction {
            Direction::Clockwise => (start + offset) % n,
            Direction::CounterClockwise => (start + n - offset) % n,
        };
        let seat = Seat(idx as u8);
        if !executed.contains(&seat) {
            order.push(seat);
        }
    }
    order
}

fn build_spectator_queue(
    players: u8,
    executed: &[Seat],
    president: Seat,
    chancellor: Seat,
    direction: Direction,
) -> Vec<Seat> {
    build_speaker_queue(players, executed, president, direction)
        .into_iter()
        .filter(|&seat| seat != president && seat != chancellor)
        .collect()
}

impl Game {
    pub(crate) fn nomination_legal_actions(&self, seat: Seat, is_president: bool) -> Vec<Action> {
        let nominate = || {
            self.living_others(seat)
                .filter(|&target| !self.public.term_limited(target))
                .map(Action::Nominate)
                .collect::<Vec<_>>()
        };
        let Some(d) = &self.public.discussion else {
            return if is_president { nominate() } else { vec![] };
        };
        if !is_president {
            return vec![];
        }
        match d.subphase {
            DiscussionSubphase::ChooseDirection => vec![
                Action::ChooseDirection(Direction::Clockwise),
                Action::ChooseDirection(Direction::CounterClockwise),
            ],
            DiscussionSubphase::Speak => vec![],
            DiscussionSubphase::ActOrWait => {
                let mut actions = nominate();
                if d.round < d.max_rounds {
                    actions.push(Action::Wait);
                }
                actions
            }
            DiscussionSubphase::Claim => vec![],
        }
    }

    pub(crate) fn voting_legal_actions(&self, seat: Seat, is_president: bool) -> Vec<Action> {
        let already_voted = self.ballots[seat.0 as usize].is_some();
        let (Some(comm), Some(d)) = (&self.comm, &self.public.discussion) else {
            return if already_voted {
                vec![]
            } else {
                vec![Action::Vote(Ballot::Yes), Action::Vote(Ballot::No)]
            };
        };
        match d.subphase {
            DiscussionSubphase::ChooseDirection if is_president => vec![
                Action::ChooseDirection(Direction::Clockwise),
                Action::ChooseDirection(Direction::CounterClockwise),
            ],
            DiscussionSubphase::ActOrWait
                if !already_voted && comm.round_vote_decisions[seat.0 as usize].is_none() =>
            {
                let mut actions = vec![Action::Vote(Ballot::Yes), Action::Vote(Ballot::No)];
                if d.round < d.max_rounds {
                    actions.push(Action::Wait);
                }
                actions
            }
            DiscussionSubphase::ChooseDirection
            | DiscussionSubphase::Speak
            | DiscussionSubphase::ActOrWait
            | DiscussionSubphase::Claim => vec![],
        }
    }

    pub(crate) fn submit_voting_decision(
        &mut self,
        seat: Seat,
        decision: RoundVoteDecision,
        shuffles: &mut ShuffleSource<'_>,
    ) -> Result<(), Error> {
        if let RoundVoteDecision::Vote(ballot) = decision {
            self.history[seat.0 as usize].push(Event::Voted(ballot));
        }
        let all_submitted = {
            let comm = self.comm.as_mut().expect("group B communication");
            comm.round_vote_decisions[seat.0 as usize] = Some(decision);
            (0..self.public.players).all(|i| {
                self.public.executed.contains(&Seat(i))
                    || self.ballots[i as usize].is_some()
                    || comm.round_vote_decisions[i as usize].is_some()
            })
        };
        if !all_submitted {
            return Ok(());
        }
        let comm = self.comm.as_mut().expect("group B communication");
        for (i, slot) in comm.round_vote_decisions.iter_mut().enumerate() {
            if let Some(RoundVoteDecision::Vote(ballot)) = slot.take() {
                self.ballots[i] = Some(ballot);
            }
        }
        if self.ballots.iter().flatten().count() == self.public.living_count() {
            self.reveal(shuffles)
        } else {
            self.wait_round();
            Ok(())
        }
    }

    pub(crate) fn speech_options(&self, seat: Seat) -> Option<SpeechOptions> {
        let comm = self.comm.as_ref()?;
        let d = self.public.discussion.as_ref()?;
        if self.public.phase == Phase::Terminal
            || self.public.executed.contains(&seat)
            || !matches!(
                d.subphase,
                DiscussionSubphase::Speak | DiscussionSubphase::Claim
            )
            || d.speaker != Some(seat)
        {
            return None;
        }
        let in_claim_window = d.subphase == DiscussionSubphase::Claim;
        let cats = comm.protocol.enabled_categories;
        let cap_reached = comm.cap_reached();

        let claimable_legislations = if !cap_reached && cats.policy_claim {
            comm.legislation_records
                .iter()
                .filter_map(|rec| {
                    let role = if rec.chancellor == seat {
                        ClaimRole::Chancellor
                    } else if rec.president == seat {
                        ClaimRole::President
                    } else {
                        return None;
                    };
                    if in_claim_window
                        && (rec.legislation_id != d.legislation_id || d.claim_role != Some(role))
                    {
                        return None;
                    }
                    Some(ClaimableLegislation {
                        legislation_id: rec.legislation_id,
                        election: rec.election,
                        role,
                        max_liberals: max_liberals(role),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        let claimable_powers = if !cap_reached && !in_claim_window && cats.power_claim {
            comm.power_records
                .iter()
                .filter_map(|rec| match *rec {
                    PublicPowerRecord::Investigate {
                        public_id,
                        election,
                        president,
                        target,
                    } if president == seat => Some(ClaimablePower::Investigate {
                        public_id,
                        election,
                        target,
                    }),
                    PublicPowerRecord::Peek {
                        public_id,
                        election,
                        president,
                    } if president == seat => Some(ClaimablePower::Peek {
                        public_id,
                        election,
                    }),
                    _ => None,
                })
                .collect()
        } else {
            Vec::new()
        };

        let reply_to_ids: Vec<u64> = comm.spoken_messages.iter().map(|m| m.public_id).collect();
        let supersedes_ids: Vec<u64> = comm
            .spoken_messages
            .iter()
            .filter(|m| m.seat == seat)
            .map(|m| m.public_id)
            .collect();

        let mut enabled_categories = Vec::new();
        if !cap_reached {
            if cats.policy_claim && !claimable_legislations.is_empty() {
                enabled_categories.push(SpeechCategory::PolicyClaim);
            }
            if !in_claim_window {
                if cats.power_claim && !claimable_powers.is_empty() {
                    enabled_categories.push(SpeechCategory::PowerClaim);
                }
                if cats.identity_claim {
                    enabled_categories.push(SpeechCategory::IdentityClaim);
                }
                if cats.deck_estimate {
                    enabled_categories.push(SpeechCategory::DeckEstimate);
                }
                if cats.trust {
                    enabled_categories.push(SpeechCategory::Trust);
                }
                if cats.challenge {
                    enabled_categories.push(SpeechCategory::Challenge);
                }
                if cats.stance {
                    enabled_categories.push(SpeechCategory::Stance);
                }
                if cats.proposal {
                    enabled_categories.push(SpeechCategory::Proposal);
                }
                if cats.inquiry {
                    enabled_categories.push(SpeechCategory::Inquiry);
                }
                if cats.retract && !supersedes_ids.is_empty() {
                    enabled_categories.push(SpeechCategory::Retract);
                }
            }
        }

        let (living_targets, all_targets) = if in_claim_window {
            (Vec::new(), Vec::new())
        } else {
            let all: Vec<Seat> = (0..self.public.players).map(Seat).collect();
            let living: Vec<Seat> = all
                .iter()
                .copied()
                .filter(|s| !self.public.executed.contains(s))
                .collect();
            (living, all)
        };

        Some(SpeechOptions {
            silence: true,
            refuse: true,
            in_claim_window,
            enabled_categories,
            claimable_legislations,
            claimable_powers,
            deck_estimate_range: (0, DECK_ESTIMATE_MAX),
            trust_range: (TRUST_MIN, TRUST_MAX),
            living_targets,
            all_targets,
            referenceable_public_id_max: d.public_id,
            reply_to_ids,
            supersedes_ids,
        })
    }

    pub(crate) fn is_legal_speech(&self, seat: Seat, speech: Speech) -> bool {
        let Some(opts) = self.speech_options(seat) else {
            return false;
        };
        let (Some(comm), Some(d)) = (&self.comm, &self.public.discussion) else {
            return false;
        };
        if let Some(id) = speech.reply_to
            && !comm.spoken_messages.iter().any(|m| m.public_id == id)
        {
            return false;
        }
        if let Some(id) = speech.supersedes
            && !comm
                .spoken_messages
                .iter()
                .any(|m| m.public_id == id && m.seat == seat)
        {
            return false;
        }
        let cats = comm.protocol.enabled_categories;
        if matches!(speech.body, SpeechBody::Silence | SpeechBody::Refuse) {
            return true;
        }
        if comm.cap_reached() {
            return false;
        }
        match speech.body {
            SpeechBody::Silence | SpeechBody::Refuse => unreachable!(),
            SpeechBody::PolicyClaim {
                legislation_id,
                role,
                liberals,
            } => {
                if !cats.policy_claim || liberals > max_liberals(role) {
                    return false;
                }
                if d.subphase == DiscussionSubphase::Claim
                    && (legislation_id != d.legislation_id || d.claim_role != Some(role))
                {
                    return false;
                }
                comm.legislation_records.iter().any(|rec| {
                    rec.legislation_id == legislation_id
                        && match role {
                            ClaimRole::Chancellor => rec.chancellor == seat,
                            ClaimRole::President => rec.president == seat,
                        }
                })
            }
            SpeechBody::PowerClaim(body) => {
                if opts.in_claim_window || !cats.power_claim {
                    return false;
                }
                comm.power_records.iter().any(|rec| match (*rec, body) {
                    (
                        PublicPowerRecord::Investigate {
                            public_id: rec_id,
                            president,
                            target: rec_target,
                            ..
                        },
                        PowerClaimBody::Investigate {
                            public_id, target, ..
                        },
                    ) => president == seat && rec_id == public_id && rec_target == target,
                    (
                        PublicPowerRecord::Peek {
                            public_id: rec_id,
                            president,
                            ..
                        },
                        PowerClaimBody::Peek { public_id, .. },
                    ) => president == seat && rec_id == public_id,
                    _ => false,
                })
            }
            SpeechBody::IdentityClaim { target, .. } => {
                !opts.in_claim_window && cats.identity_claim && target.0 < self.public.players
            }
            SpeechBody::DeckEstimate { liberal_remaining } => {
                !opts.in_claim_window
                    && cats.deck_estimate
                    && liberal_remaining <= DECK_ESTIMATE_MAX
            }
            SpeechBody::Trust { target, score } => {
                !opts.in_claim_window
                    && cats.trust
                    && target.0 < self.public.players
                    && (TRUST_MIN..=TRUST_MAX).contains(&score)
            }
            SpeechBody::Stance(body) => {
                if opts.in_claim_window || !cats.stance {
                    return false;
                }
                match body {
                    StanceBody::Candidate { target, .. } => {
                        target.0 < self.public.players && !self.public.executed.contains(&target)
                    }
                    StanceBody::Government {
                        president,
                        chancellor,
                        ..
                    } => {
                        president.0 < self.public.players
                            && chancellor.0 < self.public.players
                            && president != chancellor
                    }
                    StanceBody::VoteIntent { .. } => matches!(self.public.phase, Phase::Voting(_)),
                }
            }
            SpeechBody::Proposal {
                kind,
                target_action,
            } => {
                if opts.in_claim_window || !cats.proposal {
                    return false;
                }
                let kind_ok = match kind {
                    ProposalKind::Suggest { to } => self.is_living(to),
                    ProposalKind::Commit => true,
                };
                let action_ok = match target_action {
                    ProposedAction::Nominate(s)
                    | ProposedAction::Investigate(s)
                    | ProposedAction::SpecialElection(s)
                    | ProposedAction::Execute(s) => self.is_living(s),
                    ProposedAction::Vote {
                        president,
                        chancellor,
                        ..
                    } => {
                        president.0 < self.public.players
                            && chancellor.0 < self.public.players
                            && president != chancellor
                    }
                    ProposedAction::RequestVeto
                    | ProposedAction::AcceptVeto
                    | ProposedAction::RejectVeto => true,
                };
                kind_ok && action_ok
            }
            SpeechBody::Inquiry { target, .. } => {
                !opts.in_claim_window && cats.inquiry && self.is_living(target)
            }
            SpeechBody::Challenge {
                kind,
                target,
                reference,
                secondary_reference,
            } => {
                if opts.in_claim_window || !cats.challenge || target.0 >= self.public.players {
                    return false;
                }
                let valid_id = |id: u64| id >= 1 && id <= d.public_id;
                if reference.is_some_and(|id| !valid_id(id))
                    || secondary_reference.is_some_and(|id| !valid_id(id))
                {
                    return false;
                }
                match kind {
                    ChallengeKind::Accuse | ChallengeKind::Defend => true,
                    ChallengeKind::QuestionClaim => reference.is_some(),
                    ChallengeKind::Contradiction => {
                        matches!((reference, secondary_reference), (Some(a), Some(b)) if a != b)
                    }
                }
            }
            SpeechBody::Retract { target_public_id } => {
                !opts.in_claim_window
                    && cats.retract
                    && comm
                        .spoken_messages
                        .iter()
                        .any(|m| m.public_id == target_public_id && m.seat == seat)
            }
        }
    }

    fn is_living(&self, seat: Seat) -> bool {
        seat.0 < self.public.players && !self.public.executed.contains(&seat)
    }

    pub(crate) fn is_legal_action(&self, seat: Seat, action: Action) -> Result<bool, Error> {
        match action {
            Action::Speak(speech) => {
                if seat.0 >= self.public.players {
                    return Err(Error::Seat);
                }
                Ok(self.is_legal_speech(seat, speech))
            }
            _ => Ok(self.legal_actions(seat)?.contains(&action)),
        }
    }

    pub(crate) fn choose_direction(&mut self, seat: Seat, direction: Direction) {
        let election = self
            .public
            .discussion
            .as_ref()
            .expect("group B discussion")
            .election;
        self.announce(Event::DirectionChosen {
            direction,
            president: seat,
            election,
        });
        let queue = build_speaker_queue(
            self.public.players,
            &self.public.executed,
            self.public.president,
            direction,
        );
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            d.direction = Some(direction);
            d.subphase = DiscussionSubphase::Speak;
            comm.queue = queue;
            d.speaker = Some(comm.queue.remove(0));
        }
    }

    pub(crate) fn wait_round(&mut self) {
        let direction = self
            .public
            .discussion
            .as_ref()
            .and_then(|d| d.direction)
            .expect("direction chosen before wait");
        let queue = build_speaker_queue(
            self.public.players,
            &self.public.executed,
            self.public.president,
            direction,
        );
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            d.round += 1;
            d.subphase = DiscussionSubphase::Speak;
            comm.queue = queue;
            d.speaker = Some(comm.queue.remove(0));
        }
    }

    pub(crate) fn executive_legal_actions(
        &self,
        seat: Seat,
        is_president: bool,
        power: Power,
    ) -> Vec<Action> {
        if !is_president {
            return vec![];
        }
        let power_actions = || match power {
            Power::Investigate => self.investigation_targets(),
            Power::Peek => vec![Action::Peek],
            Power::SpecialElection => self
                .living_others(seat)
                .map(Action::SpecialElection)
                .collect(),
            Power::Execute => self.living_others(seat).map(Action::Execute).collect(),
        };
        let Some(d) = &self.public.discussion else {
            return power_actions();
        };
        match d.subphase {
            DiscussionSubphase::ChooseDirection => vec![
                Action::ChooseDirection(Direction::Clockwise),
                Action::ChooseDirection(Direction::CounterClockwise),
            ],
            DiscussionSubphase::Speak | DiscussionSubphase::Claim => vec![],
            DiscussionSubphase::ActOrWait => {
                let mut actions = power_actions();
                if power != Power::Peek && d.round < d.max_rounds {
                    actions.push(Action::Wait);
                }
                actions
            }
        }
    }

    pub(crate) fn enter_executive_power(&mut self, power: Power) {
        self.public.phase = Phase::Executive(power);
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            comm.pending_power = None;
            comm.speak_context = SpeakContext::Round;
            comm.phase_message_count = 0;
            d.direction = None;
            d.speaker = None;
            d.claim_role = None;
            if power == Power::Peek {
                d.subphase = DiscussionSubphase::ActOrWait;
                d.round = 0;
                d.max_rounds = 0;
            } else {
                d.subphase = DiscussionSubphase::ChooseDirection;
                d.round = 1;
                d.max_rounds = comm.protocol.executive_rounds;
            }
        }
    }

    pub(crate) fn legislation_action_or_empty(&self, actions: Vec<Action>) -> Vec<Action> {
        match &self.public.discussion {
            None => actions,
            Some(d) if d.subphase == DiscussionSubphase::ActOrWait => actions,
            Some(_) => vec![],
        }
    }

    pub(crate) fn enter_legislation_spectator_window(&mut self) {
        let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) else {
            return;
        };
        let rounds = comm.protocol.legislation_spectator_rounds;
        let gov = self
            .public
            .last_government
            .expect("legislation has elected government");
        let direction = d.direction.expect("voting direction preserved");
        let mut queue = if rounds == 0 {
            Vec::new()
        } else {
            build_spectator_queue(
                self.public.players,
                &self.public.executed,
                gov.president,
                gov.chancellor,
                direction,
            )
        };
        comm.round_vote_decisions.fill(None);
        comm.phase_message_count = 0;
        d.claim_role = None;
        if queue.is_empty() {
            d.subphase = DiscussionSubphase::ActOrWait;
            d.round = 0;
            d.max_rounds = 0;
            d.speaker = None;
            comm.queue.clear();
            comm.speak_context = SpeakContext::Round;
        } else {
            d.subphase = DiscussionSubphase::Speak;
            d.round = 1;
            d.max_rounds = rounds;
            d.speaker = Some(queue.remove(0));
            comm.queue = queue;
            comm.speak_context = SpeakContext::LegislationSpectator;
        }
    }

    pub(crate) fn enter_claim_window(&mut self, pending_power: Option<Power>) {
        let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) else {
            return;
        };
        let gov = self
            .public
            .last_government
            .expect("normal legislation has elected government");
        d.legislation_id += 1;
        d.subphase = DiscussionSubphase::Claim;
        d.round = 1;
        d.max_rounds = 1;
        d.speaker = Some(gov.chancellor);
        d.claim_role = Some(ClaimRole::Chancellor);
        comm.legislation_records.push(PublicLegislationRecord {
            legislation_id: d.legislation_id,
            election: d.election,
            president: gov.president,
            chancellor: gov.chancellor,
        });
        comm.queue = vec![gov.president];
        comm.round_vote_decisions.fill(None);
        comm.speak_context = SpeakContext::Round;
        comm.pending_power = pending_power;
        comm.phase_message_count = 0;
    }

    pub(crate) fn record_investigate(&mut self, president: Seat, target: Seat) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &self.public.discussion) {
            comm.power_records.push(PublicPowerRecord::Investigate {
                public_id: d.public_id,
                election: d.election,
                president,
                target,
            });
        }
    }

    pub(crate) fn record_peek(&mut self, president: Seat) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &self.public.discussion) {
            comm.power_records.push(PublicPowerRecord::Peek {
                public_id: d.public_id,
                election: d.election,
                president,
            });
        }
    }

    pub(crate) fn speak(&mut self, seat: Seat, speech: Speech) {
        let (public_id, election) = {
            let d = self.public.discussion.as_ref().expect("group B discussion");
            (d.public_id + 1, d.election)
        };
        self.announce(Event::Spoken {
            public_id,
            seat,
            election,
            speech,
        });
        let claim_done =
            if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
                comm.spoken_messages.push(SpokenRef { public_id, seat });
                if !matches!(speech.body, SpeechBody::Silence | SpeechBody::Refuse) {
                    comm.phase_message_count += 1;
                }
                if d.subphase == DiscussionSubphase::Claim {
                    if !comm.queue.is_empty() {
                        d.speaker = Some(comm.queue.remove(0));
                        d.claim_role = Some(ClaimRole::President);
                        None
                    } else {
                        d.speaker = None;
                        d.claim_role = None;
                        Some(comm.pending_power.take())
                    }
                } else if !comm.queue.is_empty() {
                    d.speaker = Some(comm.queue.remove(0));
                    None
                } else if comm.speak_context == SpeakContext::LegislationSpectator
                    && d.round < d.max_rounds
                {
                    let direction = d.direction.expect("voting direction preserved");
                    let gov = self
                        .public
                        .last_government
                        .expect("legislation has elected government");
                    let mut next_queue = build_spectator_queue(
                        self.public.players,
                        &self.public.executed,
                        gov.president,
                        gov.chancellor,
                        direction,
                    );
                    if next_queue.is_empty() {
                        d.speaker = None;
                        d.subphase = DiscussionSubphase::ActOrWait;
                        comm.speak_context = SpeakContext::Round;
                    } else {
                        d.round += 1;
                        d.speaker = Some(next_queue.remove(0));
                        comm.queue = next_queue;
                    }
                    None
                } else {
                    d.speaker = None;
                    d.subphase = DiscussionSubphase::ActOrWait;
                    comm.speak_context = SpeakContext::Round;
                    None
                }
            } else {
                None
            };
        if let Some(pending_power) = claim_done {
            if let Some(power) = pending_power {
                self.enter_executive_power(power);
            } else {
                self.rotate();
            }
        }
    }

    pub(crate) fn enter_nomination_window(&mut self) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            d.election += 1;
            d.subphase = DiscussionSubphase::ChooseDirection;
            d.round = 1;
            d.max_rounds = comm.protocol.nomination_rounds;
            d.direction = None;
            d.speaker = None;
            d.claim_role = None;
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            comm.speak_context = SpeakContext::Round;
            comm.phase_message_count = 0;
        }
    }

    pub(crate) fn enter_voting_window(&mut self) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            d.subphase = DiscussionSubphase::ChooseDirection;
            d.round = 1;
            d.max_rounds = comm.protocol.voting_rounds;
            d.direction = None;
            d.speaker = None;
            d.claim_role = None;
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            comm.speak_context = SpeakContext::Round;
            comm.phase_message_count = 0;
        }
    }

    pub(crate) fn clear_voting_turn(&mut self) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            comm.pending_power = None;
            comm.speak_context = SpeakContext::Round;
            d.speaker = None;
            d.claim_role = None;
        }
    }

    pub(crate) fn clear_discussion_turn(&mut self) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            comm.pending_power = None;
            comm.speak_context = SpeakContext::Round;
            comm.phase_message_count = 0;
            d.subphase = DiscussionSubphase::ActOrWait;
            d.direction = None;
            d.speaker = None;
            d.claim_role = None;
        }
    }
}
