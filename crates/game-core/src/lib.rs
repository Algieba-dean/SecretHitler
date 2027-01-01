use rand::{
    Rng, SeedableRng, TryRngCore,
    rngs::{OsRng, StdRng},
    seq::SliceRandom,
};
use serde::{Deserialize, Serialize};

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
    IllegalAction,
}

/// Trusted controller. Give strategies only their observation and legal actions.
pub struct Game {
    seed: u64,
    opening: Opening,
    public: PublicState,
    history: Vec<Vec<Event>>,
    ballots: Vec<Option<Ballot>>,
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
        president: opening.president,
        phase: Phase::Nomination,
        tracker: 0,
        last_government: None,
    };
    Ok(Game {
        seed,
        opening,
        public,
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
    pub tracker: u8,
    pub last_government: Option<Government>,
    pub players: u8,
    pub president: Seat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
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
            history: self.history[me].clone(),
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Nominate(Seat),
    Vote(Ballot),
}

impl Game {
    pub fn legal_actions(&self, seat: Seat) -> Result<Vec<Action>, Error> {
        if seat.0 >= self.public.players {
            return Err(Error::Seat);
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
            .filter(|&target| target != seat && !self.public.term_limited(target))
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
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Nominated(Government),
    Voted(Ballot),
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
            Action::Nominate(chancellor) => {
                self.public.phase = Phase::Voting(chancellor);
                self.announce(Event::Nominated(Government {
                    president: seat,
                    chancellor,
                }));
            }
            Action::Vote(ballot) => {
                self.ballots[seat.0 as usize] = Some(ballot);
                self.history[seat.0 as usize].push(Event::Voted(ballot));
                if self.ballots.iter().all(Option::is_some) {
                    self.reveal();
                }
            }
        }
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
            self.public.phase = Phase::PresidentDiscard;
        } else {
            self.public.tracker += 1;
            self.rotate();
        }
    }

    fn rotate(&mut self) {
        self.public.president = Seat((self.public.president.0 + 1) % self.public.players);
        self.public.phase = Phase::Nomination;
    }
}

impl PublicState {
    /// Applies to the chancellorship only.
    pub fn term_limited(&self, seat: Seat) -> bool {
        self.last_government
            .is_some_and(|g| seat == g.chancellor || (self.players > 5 && seat == g.president))
    }
}
