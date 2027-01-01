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
}

/// Trusted controller. Give strategies only their observation and legal actions.
pub struct Game {
    seed: u64,
    opening: Opening,
    public: PublicState,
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
    };
    Ok(Game {
        seed,
        opening,
        public,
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
    pub players: u8,
    pub president: Seat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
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
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Nominate(Seat),
}

impl Game {
    pub fn legal_actions(&self, seat: Seat) -> Result<Vec<Action>, Error> {
        if seat.0 >= self.public.players {
            return Err(Error::Seat);
        }
        if seat != self.public.president {
            return Ok(vec![]);
        }
        Ok((0..self.public.players)
            .map(Seat)
            .filter(|&target| target != seat)
            .map(Action::Nominate)
            .collect())
    }
}
