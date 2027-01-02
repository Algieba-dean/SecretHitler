mod communication;
mod election;
mod executive;
mod legislation;
mod replay;
mod snapshot;

pub use communication::{
    ChallengeKind, ClaimRole, ClaimableLegislation, ClaimablePower, Direction, DiscussionState,
    DiscussionSubphase, EnabledCategories, InquiryTopic, PowerClaimBody, ProposalKind,
    ProposedAction, Protocol, RoleClaim, Speech, SpeechBody, SpeechCategory, SpeechOptions,
    StanceBody,
};
use communication::{CommunicationState, RoundVoteDecision};
use legislation::ShuffleSource;
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
pub use replay::{Replay, ReplayError, Summary};
use serde::{Deserialize, Serialize};
pub use snapshot::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Group {
    A,
    B,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub players: u8,
    pub group: Group,
    pub rules: u32,
    pub seed: Option<u64>,
    pub opening: Option<Opening>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<Protocol>,
}

impl Config {
    pub fn new(players: u8) -> Self {
        Self {
            players,
            group: Group::A,
            rules: 1,
            seed: None,
            opening: None,
            protocol: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Players,
    Group,
    Rules,
    Protocol,
    Opening,
    Seed,
    Seat,
    Entropy,
    Record,
    Shuffle,
    IllegalAction,
}

/// Trusted controller. Give strategies only their observation and legal actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Game {
    actions: Vec<(Seat, Action)>,
    shuffles: Vec<Vec<Policy>>,
    seed: u64,
    opening: Opening,
    public: PublicState,
    history: Vec<Vec<Event>>,
    policies: Policies,
    ballots: Vec<Option<Ballot>>,
    special_election_caller: Option<Seat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comm: Option<CommunicationState>,
}

pub fn new_game(config: Config) -> Result<Game, Error> {
    if !(5..=10).contains(&config.players) {
        return Err(Error::Players);
    }
    if config.rules != 1 {
        return Err(Error::Rules);
    }
    let comm = match (config.group, config.protocol) {
        (Group::A, None) => None,
        (Group::A, Some(_)) => return Err(Error::Protocol),
        (Group::B, proto) => {
            let protocol = proto.unwrap_or_else(Protocol::standard);
            protocol.validate()?;
            Some(CommunicationState::new(protocol, config.players))
        }
    };
    if config
        .opening
        .as_ref()
        .is_some_and(|o| !o.valid(config.players))
    {
        return Err(Error::Opening);
    }
    let seed = config.seed.ok_or(Error::Seed)?;
    let opening = config
        .opening
        .unwrap_or_else(|| Opening::random(config.players, seed));
    let discussion = comm
        .as_ref()
        .map(|state| DiscussionState::initial(&state.protocol));
    let public = PublicState {
        players: config.players,
        executed: Vec::new(),
        president: opening.president,
        phase: Phase::Nomination,
        outcome: None,
        liberal: 0,
        fascist: 0,
        tracker: 0,
        last_government: None,
        discussion,
    };
    Ok(Game {
        actions: vec![],
        shuffles: vec![],
        seed,
        policies: Policies {
            draw: opening.deck.clone(),
            ..Default::default()
        },
        opening,
        public,
        special_election_caller: None,
        ballots: vec![None; config.players as usize],
        history: vec![vec![]; config.players as usize],
        comm,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Liberal,
    Fascist,
    Hitler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Policy {
    Liberal,
    Fascist,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    pub roles: Vec<Role>,
    /// Top card first.
    pub deck: Vec<Policy>,
    pub president: Seat,
}

impl Opening {
    fn valid(&self, players: u8) -> bool {
        self.president.0 < players
            && self.roles.len() == players as usize
            && self.roles.iter().filter(|&&r| r == Role::Hitler).count() == 1
            && self.roles.iter().filter(|&&r| r == Role::Fascist).count()
                == (players as usize - 3) / 2
            && self.deck.len() == 17
            && self.deck.iter().filter(|&&p| p == Policy::Liberal).count() == 6
    }

    fn random(players: u8, seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut roles = vec![Role::Liberal; players as usize];
        roles[0] = Role::Hitler;
        roles[1..=(players as usize - 3) / 2].fill(Role::Fascist);
        roles.shuffle(&mut rng);
        let mut deck = vec![Policy::Fascist; 17];
        deck[..6].fill(Policy::Liberal);
        deck.shuffle(&mut rng);
        Self {
            roles,
            deck,
            president: Seat(rng.random_range(0..players)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicState {
    pub phase: Phase,
    pub outcome: Option<Outcome>,
    pub liberal: u8,
    pub fascist: u8,
    pub tracker: u8,
    pub last_government: Option<Government>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub executed: Vec<Seat>,
    pub players: u8,
    pub president: Seat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussion: Option<DiscussionState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub hand: Vec<Policy>,
    pub history: Vec<Event>,
    pub seat: Seat,
    pub public: PublicState,
    pub known_roles: Vec<Option<Role>>,
    pub legal_actions: Vec<Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech_options: Option<SpeechOptions>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Execute(Seat),
    Peek,
    Investigate(Seat),
    SpecialElection(Seat),
    Nominate(Seat),
    Vote(Ballot),
    Discard(Policy),
    RequestVeto,
    AcceptVeto,
    RejectVeto,
    ChooseDirection(Direction),
    Wait,
    Speak(Speech),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ballot {
    Yes,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Government {
    pub president: Seat,
    pub chancellor: Seat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Nomination,
    Voting(Seat),
    PresidentDiscard,
    ChancellorDiscard,
    VetoResponse,
    ForcedDiscard,
    Executive(Power),
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Executed(Seat),
    Peeked([Policy; 3]),
    Investigated(Seat),
    SpecialElectionCalled {
        president: Seat,
        target: Seat,
    },
    PartyRevealed(Party),
    Nominated(Government),
    Voted(Ballot),
    Hand(Vec<Policy>),
    Discarded(Policy),
    VetoRequested,
    VetoAccepted,
    VetoRejected,
    Enacted(Policy),
    Ended(Outcome),
    Shuffled,
    NotHitler(Seat),
    Revealed {
        votes: Vec<(Seat, Ballot)>,
        elected: bool,
    },
    DirectionChosen {
        direction: Direction,
        president: Seat,
        election: u32,
    },
    Spoken {
        public_id: u64,
        seat: Seat,
        election: u32,
        speech: Speech,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policies {
    pub draw: Vec<Policy>,
    pub hand: Vec<Policy>,
    pub discarded: Vec<Policy>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Party {
    Liberal,
    Fascist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    FiveLiberal,
    SixFascist,
    HitlerElected,
    HitlerExecuted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub winner: Party,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    Investigate,
    SpecialElection,
    Peek,
    Execute,
}

impl Game {
    pub(crate) fn from_opening(
        rules: u32,
        group: Group,
        seed: u64,
        opening: Opening,
        protocol: Option<Protocol>,
    ) -> Result<Self, Error> {
        let players = u8::try_from(opening.roles.len()).map_err(|_| Error::Players)?;
        new_game(Config {
            players,
            rules,
            group,
            seed: Some(seed),
            opening: Some(opening),
            protocol,
        })
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn opening(&self) -> &Opening {
        &self.opening
    }

    pub fn public(&self) -> &PublicState {
        &self.public
    }

    pub fn policies(&self) -> &Policies {
        &self.policies
    }

    /// Actual top-first shuffle results. Trusted controller only.
    pub fn shuffles(&self) -> &[Vec<Policy>] {
        &self.shuffles
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.public.outcome
    }

    pub fn is_terminal(&self) -> bool {
        self.outcome().is_some()
    }

    pub fn observe(&self, seat: Seat) -> Result<Observation, Error> {
        let roles = &self.opening.roles;
        let me = seat.0 as usize;
        let role = *roles.get(me).ok_or(Error::Seat)?;
        let informed = role == Role::Fascist || (role == Role::Hitler && roles.len() <= 6);
        let known_roles = roles
            .iter()
            .enumerate()
            .map(|(i, &r)| (i == me || (informed && r != Role::Liberal)).then_some(r))
            .collect();
        Ok(Observation {
            seat,
            public: self.public.clone(),
            known_roles,
            hand: self.hand(seat).to_vec(),
            history: self.history[me].clone(),
            legal_actions: self.legal_actions(seat)?,
            speech_options: self.speech_options(seat),
        })
    }

    pub fn legal_actions(&self, seat: Seat) -> Result<Vec<Action>, Error> {
        if seat.0 >= self.public.players {
            return Err(Error::Seat);
        }
        if self.public.executed.contains(&seat) {
            return Ok(vec![]);
        }
        let is_president = seat == self.public.president;
        let actions = match self.public.phase {
            Phase::Terminal => vec![],
            Phase::Nomination => self.nomination_legal_actions(seat, is_president),
            Phase::Voting(_) => self.voting_legal_actions(seat, is_president),
            Phase::PresidentDiscard if is_president => {
                self.legislation_action_or_empty(discard_actions(&self.policies.hand))
            }
            Phase::ChancellorDiscard if self.is_chancellor(seat) => {
                let mut actions = discard_actions(&self.policies.hand);
                if self.public.fascist >= 5 {
                    actions.push(Action::RequestVeto);
                }
                self.legislation_action_or_empty(actions)
            }
            Phase::ForcedDiscard if self.is_chancellor(seat) => {
                self.legislation_action_or_empty(discard_actions(&self.policies.hand))
            }
            Phase::VetoResponse if is_president => {
                self.legislation_action_or_empty(vec![Action::AcceptVeto, Action::RejectVeto])
            }
            Phase::Executive(power) => self.executive_legal_actions(seat, is_president, power),
            _ => vec![],
        };
        Ok(actions)
    }

    pub fn step(&mut self, seat: Seat, action: Action) -> Result<Observation, Error> {
        self.step_inner(seat, action, &mut ShuffleSource::Seeded)
    }

    /// Replay a step requiring exactly one shuffle, atomically rejecting an
    /// unexpected shuffle or a deck with the wrong composition.
    pub fn step_with_shuffle(
        &mut self,
        seat: Seat,
        action: Action,
        order: Vec<Policy>,
    ) -> Result<Observation, Error> {
        let mut trial = self.clone();
        let mut source = ShuffleSource::Required(Some(order));
        let view = trial.step_inner(seat, action, &mut source)?;
        if !matches!(source, ShuffleSource::Required(None)) {
            return Err(Error::Shuffle);
        }
        *self = trial;
        Ok(view)
    }

    pub(crate) fn step_inner(
        &mut self,
        seat: Seat,
        action: Action,
        shuffles: &mut ShuffleSource<'_>,
    ) -> Result<Observation, Error> {
        if !self.is_legal_action(seat, action)? {
            return Err(Error::IllegalAction);
        }
        match action {
            Action::Execute(target) => self.execute(target),
            Action::SpecialElection(target) => self.special_election(seat, target),
            Action::Peek => self.peek(),
            Action::Investigate(target) => self.investigate(target),
            Action::ChooseDirection(direction) => self.choose_direction(seat, direction),
            Action::Wait => match self.public.phase {
                Phase::Voting(_) => {
                    self.submit_voting_decision(seat, RoundVoteDecision::Wait, shuffles)?
                }
                Phase::Nomination | Phase::Executive(_) => self.wait_round(),
                Phase::PresidentDiscard
                | Phase::ChancellorDiscard
                | Phase::VetoResponse
                | Phase::ForcedDiscard
                | Phase::Terminal => return Err(Error::IllegalAction),
            },
            Action::Speak(speech) => self.speak(seat, speech),
            Action::Nominate(chancellor) => {
                self.public.phase = Phase::Voting(chancellor);
                self.enter_voting_window();
                self.announce(Event::Nominated(Government {
                    president: seat,
                    chancellor,
                }));
            }
            Action::RequestVeto => {
                self.announce(Event::VetoRequested);
                self.public.phase = Phase::VetoResponse;
                self.enter_legislation_spectator_window();
            }
            Action::RejectVeto => {
                self.announce(Event::VetoRejected);
                self.public.phase = Phase::ForcedDiscard;
            }
            Action::AcceptVeto => {
                self.announce(Event::VetoAccepted);
                self.policies.discarded.append(&mut self.policies.hand);
                self.advance_tracker(shuffles)?;
            }
            Action::Discard(policy) => self.discard(seat, policy, shuffles)?,
            Action::Vote(ballot) => {
                if self.comm.is_some() {
                    self.submit_voting_decision(seat, RoundVoteDecision::Vote(ballot), shuffles)?;
                } else {
                    self.ballots[seat.0 as usize] = Some(ballot);
                    self.history[seat.0 as usize].push(Event::Voted(ballot));
                    if self.ballots.iter().flatten().count() == self.public.living_count() {
                        self.reveal(shuffles)?;
                    }
                }
            }
        }
        self.actions.push((seat, action));
        self.observe(seat)
    }

    pub(crate) fn living_others(&self, seat: Seat) -> impl Iterator<Item = Seat> + '_ {
        (0..self.public.players)
            .map(Seat)
            .filter(move |&target| target != seat && !self.public.executed.contains(&target))
    }

    pub(crate) fn announce(&mut self, event: Event) {
        if let Some(d) = &mut self.public.discussion {
            d.public_id += 1;
        }
        for history in &mut self.history {
            history.push(event.clone());
        }
    }
}

fn discard_actions(hand: &[Policy]) -> Vec<Action> {
    [Policy::Liberal, Policy::Fascist]
        .into_iter()
        .filter(|p| hand.contains(p))
        .map(Action::Discard)
        .collect()
}
