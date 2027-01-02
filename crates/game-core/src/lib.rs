mod snapshot;
use rand::{
    Rng, SeedableRng, TryRngCore,
    rngs::{OsRng, StdRng},
    seq::SliceRandom,
};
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
}

impl Config {
    pub fn new(players: u8) -> Self {
        Self {
            players,
            group: Group::A,
            rules: 1,
            seed: None,
            opening: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Players,
    Group,
    Rules,
    Opening,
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
    #[serde(skip)]
    supplied_shuffle: Option<Vec<Policy>>,
    #[serde(skip)]
    invalid_shuffle: bool,
    seed: u64,
    opening: Opening,
    public: PublicState,
    history: Vec<Vec<Event>>,
    policies: Policies,
    ballots: Vec<Option<Ballot>>,
    special_election_caller: Option<Seat>,
}

pub fn new_game(config: Config) -> Result<Game, Error> {
    if !(5..=10).contains(&config.players) {
        return Err(Error::Players);
    }
    if config.group != Group::A {
        return Err(Error::Group);
    }
    if config.rules != 1 {
        return Err(Error::Rules);
    }
    if config
        .opening
        .as_ref()
        .is_some_and(|o| !o.valid(config.players))
    {
        return Err(Error::Opening);
    }
    let seed = match config.seed {
        Some(seed) => seed,
        None => OsRng.try_next_u64().map_err(|_| Error::Entropy)?,
    };
    let opening = config
        .opening
        .unwrap_or_else(|| Opening::random(config.players, seed));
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
    };
    Ok(Game {
        actions: vec![],
        shuffles: vec![],
        supplied_shuffle: None,
        invalid_shuffle: false,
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

impl Game {
    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn opening(&self) -> &Opening {
        &self.opening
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub hand: Vec<Policy>,
    pub history: Vec<Event>,
    pub seat: Seat,
    pub public: PublicState,
    pub known_roles: Vec<Option<Role>>,
}

impl Game {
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
        })
    }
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
}

impl Game {
    pub fn legal_actions(&self, seat: Seat) -> Result<Vec<Action>, Error> {
        if seat.0 >= self.public.players {
            return Err(Error::Seat);
        }
        if self.public.executed.contains(&seat) {
            return Ok(vec![]);
        }
        if seat == self.public.president && self.public.phase == Phase::Executive(Power::Execute) {
            return Ok((0..self.public.players)
                .map(Seat)
                .filter(|&target| target != seat && !self.public.executed.contains(&target))
                .map(Action::Execute)
                .collect());
        }
        if self.public.phase == Phase::VetoResponse {
            return Ok(if seat == self.public.president {
                vec![Action::AcceptVeto, Action::RejectVeto]
            } else {
                vec![]
            });
        }

        if seat == self.public.president
            && self.public.phase == Phase::Executive(Power::Investigate)
        {
            return Ok(self.investigation_targets());
        }

        if seat == self.public.president && self.public.phase == Phase::Executive(Power::Peek) {
            return Ok(vec![Action::Peek]);
        }
        if seat == self.public.president
            && self.public.phase == Phase::Executive(Power::SpecialElection)
        {
            return Ok((0..self.public.players)
                .map(Seat)
                .filter(|&target| target != seat && !self.public.executed.contains(&target))
                .map(Action::SpecialElection)
                .collect());
        }
        let hand = self.hand(seat);
        if !hand.is_empty() {
            let mut actions: Vec<_> = [Policy::Liberal, Policy::Fascist]
                .into_iter()
                .filter(|p| hand.contains(p))
                .map(Action::Discard)
                .collect();
            if self.public.phase == Phase::ChancellorDiscard && self.public.fascist >= 5 {
                actions.push(Action::RequestVeto);
            }
            return Ok(actions);
        }
        if matches!(self.public.phase, Phase::Voting(_)) {
            if self.ballots[seat.0 as usize].is_some() {
                return Ok(vec![]);
            }
            return Ok(vec![Action::Vote(Ballot::Yes), Action::Vote(Ballot::No)]);
        }
        if self.public.phase != Phase::Nomination || seat != self.public.president {
            return Ok(vec![]);
        }
        Ok((0..self.public.players)
            .map(Seat)
            .filter(|&target| {
                target != seat
                    && !self.public.executed.contains(&target)
                    && !self.public.term_limited(target)
            })
            .map(Action::Nominate)
            .collect())
    }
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
}

impl Game {
    fn announce(&mut self, event: Event) {
        for history in &mut self.history {
            history.push(event.clone());
        }
    }

    pub fn step(&mut self, seat: Seat, action: Action) -> Result<Observation, Error> {
        if !self.legal_actions(seat)?.contains(&action) {
            return Err(Error::IllegalAction);
        }
        match action {
            Action::Execute(target) => {
                self.public.executed.push(target);
                self.announce(Event::Executed(target));
                if self.opening.roles[target.0 as usize] == Role::Hitler {
                    self.end(Party::Liberal, Reason::HitlerExecuted);
                } else {
                    self.rotate();
                }
            }
            Action::SpecialElection(target) => {
                self.announce(Event::SpecialElectionCalled {
                    president: seat,
                    target,
                });
                self.special_election_caller = Some(seat);
                self.public.president = target;
                self.public.phase = Phase::Nomination;
            }
            Action::Peek => self.peek(),
            Action::Investigate(target) => self.investigate(target),
            Action::Nominate(chancellor) => {
                self.public.phase = Phase::Voting(chancellor);
                self.announce(Event::Nominated(Government {
                    president: seat,
                    chancellor,
                }));
            }
            Action::RequestVeto => {
                self.announce(Event::VetoRequested);
                self.public.phase = Phase::VetoResponse;
            }
            Action::RejectVeto => {
                self.announce(Event::VetoRejected);
                self.public.phase = Phase::ForcedDiscard;
            }
            Action::AcceptVeto => {
                self.announce(Event::VetoAccepted);
                self.policies.discarded.append(&mut self.policies.hand);
                self.advance_tracker();
            }
            Action::Discard(policy) => self.discard(seat, policy),
            Action::Vote(ballot) => {
                self.ballots[seat.0 as usize] = Some(ballot);
                self.history[seat.0 as usize].push(Event::Voted(ballot));
                if self.ballots.iter().flatten().count() == self.public.living_count() {
                    self.reveal();
                }
            }
        }
        self.actions.push((seat, action));
        self.observe(seat)
    }
}

impl Game {
    fn reveal(&mut self) {
        let votes: Vec<_> = self
            .ballots
            .iter_mut()
            .enumerate()
            .filter_map(|(i, b)| b.take().map(|vote| (Seat(i as u8), vote)))
            .collect();
        let elected = votes
            .iter()
            .filter(|(_, vote)| *vote == Ballot::Yes)
            .count()
            > votes.len() / 2;
        self.announce(Event::Revealed { votes, elected });
        if elected {
            let Phase::Voting(chancellor) = self.public.phase else {
                unreachable!()
            };
            self.public.last_government = Some(Government {
                president: self.public.president,
                chancellor,
            });
            if self.public.fascist >= 3 {
                if self.opening.roles[chancellor.0 as usize] == Role::Hitler {
                    self.end(Party::Fascist, Reason::HitlerElected);
                    return;
                }
                self.announce(Event::NotHitler(chancellor));
            }
            self.public.phase = Phase::PresidentDiscard;
            self.policies.hand = self.policies.draw.drain(..3).collect();
            self.history[self.public.president.0 as usize]
                .push(Event::Hand(self.policies.hand.clone()));
        } else {
            self.advance_tracker();
        }
    }

    fn advance_tracker(&mut self) {
        self.public.tracker += 1;
        if self.public.tracker == 3 {
            self.public.last_government = None;
            // Chaos takes the original top card, even when only one or two remain.
            if self.policies.draw.is_empty() {
                self.replenish();
            }
            let policy = self.policies.draw.remove(0);
            self.enact(policy, Enactment::Chaos);
        } else {
            self.replenish();
            self.rotate();
        }
    }

    fn rotate(&mut self) {
        // Resolve the successor only after any executive power has finished.
        let previous = self
            .special_election_caller
            .take()
            .unwrap_or(self.public.president);
        let mut next = previous;
        loop {
            next = Seat((next.0 + 1) % self.public.players);
            if !self.public.executed.contains(&next) {
                break;
            }
        }
        self.public.president = next;
        self.public.phase = Phase::Nomination;
    }
}

impl PublicState {
    pub fn living_count(&self) -> usize {
        self.players as usize - self.executed.len()
    }
    /// Applies to the chancellorship only.
    pub fn term_limited(&self, seat: Seat) -> bool {
        self.last_government.is_some_and(|g| {
            seat == g.chancellor || (self.living_count() > 5 && seat == g.president)
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policies {
    pub draw: Vec<Policy>,
    pub hand: Vec<Policy>,
    pub discarded: Vec<Policy>,
}
impl Game {
    fn hand(&self, seat: Seat) -> &[Policy] {
        match self.public.phase {
            Phase::PresidentDiscard if seat == self.public.president => &self.policies.hand,
            Phase::ChancellorDiscard | Phase::VetoResponse | Phase::ForcedDiscard
                if seat == self.public.last_government.unwrap().chancellor =>
            {
                &self.policies.hand
            }
            _ => &[],
        }
    }
    fn discard(&mut self, seat: Seat, policy: Policy) {
        let cards = &mut self.policies;
        let index = cards.hand.iter().position(|&p| p == policy).unwrap();
        cards.discarded.push(cards.hand.remove(index));
        self.history[seat.0 as usize].push(Event::Discarded(policy));
        if self.public.phase == Phase::PresidentDiscard {
            self.public.phase = Phase::ChancellorDiscard;
            // Canonical order prevents signalling through which identical copy was discarded.
            cards.hand.sort_by_key(|&p| p == Policy::Fascist);
            let c = self.public.last_government.unwrap().chancellor;
            self.history[c.0 as usize].push(Event::Hand(cards.hand.clone()));
        } else {
            let enacted = cards.hand.pop().unwrap();
            self.enact(enacted, Enactment::Legislature);
        }
    }
    pub fn policies(&self) -> &Policies {
        &self.policies
    }
    fn enact(&mut self, policy: Policy, source: Enactment) {
        self.public.tracker = 0;
        self.announce(Event::Enacted(policy));
        match policy {
            Policy::Liberal => self.public.liberal += 1,
            Policy::Fascist => self.public.fascist += 1,
        }

        if self.public.liberal == 5 {
            self.end(Party::Liberal, Reason::FiveLiberal);
        } else if self.public.fascist == 6 {
            self.end(Party::Fascist, Reason::SixFascist);
        } else {
            self.replenish();
            if matches!(source, Enactment::Legislature)
                && policy == Policy::Fascist
                && let Some(power) = self.public.power()
            {
                self.public.phase = Phase::Executive(power);
            } else {
                self.rotate();
            }
        }
    }
    fn end(&mut self, winner: Party, reason: Reason) {
        let outcome = Outcome { winner, reason };
        self.public.outcome = Some(outcome);
        self.public.phase = Phase::Terminal;
        self.announce(Event::Ended(outcome));
    }
    pub fn outcome(&self) -> Option<Outcome> {
        self.public.outcome
    }
    pub fn is_terminal(&self) -> bool {
        self.outcome().is_some()
    }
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

impl Game {
    /// Actual top-first shuffle results. Trusted controller only.
    pub fn shuffles(&self) -> &[Vec<Policy>] {
        &self.shuffles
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
        trial.supplied_shuffle = Some(order);
        let view = trial.step(seat, action)?;
        if trial.supplied_shuffle.is_some() {
            return Err(Error::Shuffle);
        }
        *self = trial;
        Ok(view)
    }
    fn replenish(&mut self) {
        let cards = &mut self.policies;
        if cards.draw.len() >= 3 {
            return;
        }
        cards.draw.append(&mut cards.discarded);
        if let Some(order) = self.supplied_shuffle.as_ref() {
            let blues = |deck: &[Policy]| deck.iter().filter(|&&p| p == Policy::Liberal).count();
            if order.len() != cards.draw.len() || blues(order) != blues(&cards.draw) {
                self.invalid_shuffle = true;
                return;
            }
            cards.draw = self.supplied_shuffle.take().unwrap();
        } else {
            // Domain-separated from opening generation. A recorded shuffle also advances this index.
            let mut seed = [0; 32];
            seed[..8].copy_from_slice(&self.seed.to_le_bytes());
            seed[8..16].copy_from_slice(&(self.shuffles.len() as u64).to_le_bytes());
            seed[16..23].copy_from_slice(b"shuffle");
            cards.draw.shuffle(&mut StdRng::from_seed(seed));
        }
        self.shuffles.push(cards.draw.clone());
        self.announce(Event::Shuffled);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    Investigate,
    SpecialElection,
    Peek,
    Execute,
}

impl PublicState {
    fn power(&self) -> Option<Power> {
        match (self.players, self.fascist) {
            (9..=10, 1) | (7..=10, 2) => Some(Power::Investigate),
            (5..=6, 3) => Some(Power::Peek),
            (7..=10, 3) => Some(Power::SpecialElection),
            (_, 4 | 5) => Some(Power::Execute),
            _ => None,
        }
    }
}

mod intelligence;

enum Enactment {
    Legislature,
    Chaos,
}

mod replay;
pub use replay::{Replay, ReplayError, Summary};
