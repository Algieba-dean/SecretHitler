use crate::{Action, Error, Game, Group, Opening, Policy, Seat, legislation::ShuffleSource};
use serde::{Deserialize, Serialize, de::Error as _};
use serde_json::Value;

const VERSION: u32 = 1;

/// Omniscient checkpoint. Keep this with the controller, away from strategies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    version: u32,
    rules: u32,
    group: Group,
    position: usize,
    game: Game,
}

impl Snapshot {
    pub fn position(&self) -> usize {
        self.position
    }
}

impl Game {
    /// Number of accepted actions, including ballots pending revelation.
    pub fn position(&self) -> usize {
        self.actions.len()
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            version: VERSION,
            rules: 1,
            group: Group::A,
            position: self.position(),
            game: self.fork(),
        }
    }

    pub fn restore(snapshot: &Snapshot) -> Self {
        snapshot.game.fork()
    }

    /// Copies all state at this decision point, including private memories.
    pub fn fork(&self) -> Self {
        self.clone()
    }
}

// Never deserialize Game directly. Only the opening, accepted actions and
// actual random inputs are authoritative when importing an external checkpoint.
#[derive(Deserialize)]
struct SnapshotEnvelope {
    version: u32,
    rules: u32,
    group: Group,
    position: usize,
    game: Prefix,
}

#[derive(Deserialize)]
struct Prefix {
    seed: u64,
    opening: Opening,
    actions: Vec<(Seat, Action)>,
    shuffles: Vec<Vec<Policy>>,
}

impl<'de> Deserialize<'de> for Snapshot {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = Value::deserialize(deserializer)?;
        let inputs = SnapshotEnvelope::deserialize(&wire).map_err(D::Error::custom)?;
        let prefix = inputs.game;
        if inputs.version != VERSION
            || inputs.group != Group::A
            || inputs.position != prefix.actions.len()
        {
            return Err(D::Error::custom(format!(
                "snapshot position {}: incompatible snapshot version or position",
                inputs.position
            )));
        }
        let mut game = Game::from_opening(
            inputs.rules,
            inputs.group,
            prefix.seed,
            prefix.opening,
            None,
        )
        .map_err(|_| D::Error::custom("snapshot position 0: invalid snapshot configuration"))?;
        let mut orders = prefix.shuffles.into_iter();
        for (idx, (seat, action)) in prefix.actions.into_iter().enumerate() {
            let pos = idx + 1;
            // Supply only actual recorded outcomes on demand. A short or invalid
            // shuffle list must never fall back to seeded random generation.
            let mut source = ShuffleSource::RecordedStream(&mut orders);
            game.step_inner(seat, action, &mut source)
                .map_err(|error| match error {
                    Error::Shuffle => D::Error::custom(format!(
                        "snapshot position {pos}: missing or invalid shuffle"
                    )),
                    _ => D::Error::custom(format!("snapshot position {pos}: invalid action")),
                })?;
        }
        if orders.next().is_some() {
            return Err(D::Error::custom(format!(
                "snapshot position {}: unexpected extra shuffle",
                inputs.position
            )));
        }
        let snapshot = Snapshot {
            version: inputs.version,
            rules: inputs.rules,
            group: inputs.group,
            position: inputs.position,
            game,
        };
        if serde_json::to_value(&snapshot).map_err(D::Error::custom)? != wire {
            return Err(D::Error::custom(format!(
                "snapshot position {}: inconsistent snapshot state",
                inputs.position
            )));
        }
        Ok(snapshot)
    }
}
