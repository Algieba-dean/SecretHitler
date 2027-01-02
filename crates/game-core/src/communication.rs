use crate::{Action, Ballot, Error, Event, Game, Phase, Seat, legislation::ShuffleSource};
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
pub enum SpeechBody {
    Silence,
    Refuse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    pub body: SpeechBody,
    pub reply_to: Option<u64>,
    pub supersedes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechOptions {
    pub silence: bool,
    pub refuse: bool,
    pub reply_to_ids: Vec<u64>,
    pub supersedes_ids: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum RoundVoteDecision {
    Vote(Ballot),
    Wait,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CommunicationState {
    pub(crate) protocol: Protocol,
    pub(crate) queue: Vec<Seat>,
    pub(crate) round_vote_decisions: Vec<Option<RoundVoteDecision>>,
}

impl CommunicationState {
    pub(crate) fn new(protocol: Protocol, players: u8) -> Self {
        Self {
            protocol,
            queue: Vec::new(),
            round_vote_decisions: vec![None; players as usize],
        }
    }
}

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
        let d = self.public.discussion.as_ref()?;
        if self.public.phase == Phase::Terminal
            || self.public.executed.contains(&seat)
            || d.subphase != DiscussionSubphase::Speak
            || d.speaker != Some(seat)
        {
            return None;
        }
        Some(SpeechOptions {
            silence: true,
            refuse: true,
            reply_to_ids: Vec::new(),
            supersedes_ids: Vec::new(),
        })
    }

    pub(crate) fn is_legal_speech(&self, seat: Seat, speech: Speech) -> bool {
        if self.speech_options(seat).is_none() {
            return false;
        }
        speech.reply_to.is_none() && speech.supersedes.is_none()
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
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            if comm.queue.is_empty() {
                d.speaker = None;
                d.subphase = DiscussionSubphase::ActOrWait;
            } else {
                d.speaker = Some(comm.queue.remove(0));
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
        }
    }

    pub(crate) fn clear_voting_turn(&mut self) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            d.speaker = None;
            d.claim_role = None;
            d.legislation_id += 1;
        }
    }

    pub(crate) fn clear_discussion_turn(&mut self) {
        if let (Some(comm), Some(d)) = (&mut self.comm, &mut self.public.discussion) {
            comm.queue.clear();
            comm.round_vote_decisions.fill(None);
            d.direction = None;
            d.speaker = None;
            d.claim_role = None;
        }
    }
}
