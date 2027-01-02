use super::*;

#[derive(Debug)]
pub struct ReplayError {
    pub position: usize,
    pub reason: &'static str,
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "record position {}: {}", self.position, self.reason)
    }
}

impl std::error::Error for ReplayError {}

fn error(position: usize, reason: &'static str) -> ReplayError {
    ReplayError { position, reason }
}

#[derive(Serialize, Deserialize)]
struct Header {
    kind: String,
    version: u32,
    rules: u32,
    group: Group,
    seed: u64,
    opening: Opening,
    length: usize,
}

impl Header {
    fn start(&self) -> Result<Game, ReplayError> {
        new_game(Config {
            players: self
                .opening
                .roles
                .len()
                .try_into()
                .map_err(|_| error(0, "players"))?,
            rules: self.rules,
            group: self.group,
            seed: Some(self.seed),
            opening: Some(self.opening.clone()),
        })
        .map_err(|_| error(0, "incompatible or invalid opening"))
    }
}

#[derive(Serialize)]
struct Frame<'a> {
    position: usize,
    seat: Seat,
    action: Action,
    events: Vec<&'a [Event]>,
    outcome: Option<Outcome>,
    shuffle: Option<&'a [Policy]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshot: Option<Snapshot>,
}

// Compact canonical rows make byte corruption visible even if it happens to
// turn a seed or shuffle into another legal input with identical visible events.
fn encode(position: usize, row: impl Serialize) -> Result<String, ReplayError> {
    use std::fmt::Write;
    let mut json = serde_json::to_string(&row).map_err(|_| error(position, "serialization"))?;
    let crc = crc32fast::hash(json.as_bytes());
    json.pop();
    write!(json, ",\"crc32\":{crc}}}").unwrap();
    Ok(json)
}

impl Game {
    fn frame(&self, lengths: Vec<usize>, index: usize) -> Frame<'_> {
        let position = self.position();
        let (seat, action) = self.actions[position - 1];
        Frame {
            position,
            seat,
            action,
            snapshot: position.is_multiple_of(INTERVAL).then(|| self.snapshot()),
            events: self
                .history
                .iter()
                .zip(lengths)
                .map(|(h, n)| &h[n..])
                .collect(),
            outcome: self.outcome(),
            shuffle: self.shuffles.get(index).map(Vec::as_slice),
        }
    }
}

impl Game {
    /// Omniscient UTF-8 JSON Lines. Only build these on demand.
    pub fn record(&self) -> Result<String, ReplayError> {
        let header = Header {
            kind: "full".into(),
            version: 1,
            rules: 1,
            group: Group::A,
            seed: self.seed,
            opening: self.opening.clone(),
            length: self.position(),
        };
        let mut game = header.start()?;
        let mut text = encode(0, header)?;
        text.push('\n');
        for &(seat, action) in &self.actions {
            let position = game.position() + 1;
            let lengths: Vec<_> = game.history.iter().map(Vec::len).collect();
            let index = game.shuffles.len();
            game.supplied_shuffle
                .get_or_insert_with(|| self.shuffles.get(index).cloned().unwrap_or_default());
            game.step(seat, action)
                .map_err(|_| error(position, "illegal action"))?;
            if game.invalid_shuffle {
                return Err(error(position, "invalid shuffle"));
            }
            text.push_str(&encode(position, game.frame(lengths, index))?);
            text.push('\n');
        }
        Ok(text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub kind: &'static str,
    pub replayable: bool,
    pub length: usize,
    pub outcome: Option<Outcome>,
}

impl Game {
    pub fn summary(&self) -> Summary {
        Summary {
            kind: "summary",
            replayable: false,
            length: self.position(),
            outcome: self.outcome(),
        }
    }
}

const INTERVAL: usize = 32;

#[derive(Deserialize)]
struct Input {
    seat: Seat,
    action: Action,
    shuffle: Option<Vec<Policy>>,
}

impl Input {
    fn apply(&self, game: &mut Game) -> Result<(), ReplayError> {
        let position = game.position() + 1;
        // An empty sentinel makes unrecorded demand fail instead of using the seed.
        game.supplied_shuffle = Some(self.shuffle.clone().unwrap_or_default());
        game.step(self.seat, self.action)
            .map_err(|_| error(position, "illegal action"))?;
        let used = game.supplied_shuffle.take().is_none();
        if game.invalid_shuffle || used != self.shuffle.is_some() {
            return Err(error(position, "missing or invalid shuffle"));
        }
        Ok(())
    }
}

/// A verified immutable record. The original controller need no longer exist.
pub struct Replay {
    header: Header,
    inputs: Vec<Input>,
    snapshots: Vec<Snapshot>,
}

impl Replay {
    pub fn load(text: &str) -> Result<Self, ReplayError> {
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default();
        let header: Header = serde_json::from_str(first)
            .map_err(|_| error(0, "invalid header or non-replayable summary"))?;
        if header.kind != "full" || header.version != 1 || encode(0, &header)? != first {
            return Err(error(0, "incompatible record"));
        }
        let mut game = header.start()?;
        let mut inputs = Vec::new();
        let mut snapshots = Vec::new();
        for line in lines {
            let position = inputs.len() + 1;
            let input: Input = serde_json::from_str(line)
                .map_err(|_| error(position, "invalid JSON, action or shuffle"))?;
            let lengths = game.history.iter().map(Vec::len).collect();
            let index = game.shuffles.len();
            input.apply(&mut game)?;
            let frame = game.frame(lengths, index);
            if encode(position, &frame)? != line {
                return Err(error(
                    position,
                    "event, result, checkpoint or checksum mismatch",
                ));
            }
            if let Some(snapshot) = frame.snapshot {
                snapshots.push(snapshot);
            }
            inputs.push(input);
        }
        if inputs.len() != header.length {
            return Err(error(
                inputs.len().min(header.length) + 1,
                "length mismatch",
            ));
        }
        Ok(Self {
            header,
            inputs,
            snapshots,
        })
    }

    pub fn position(&self) -> usize {
        self.inputs.len()
    }

    pub fn at(&self, position: usize) -> Result<Game, ReplayError> {
        self.seek(position, position / INTERVAL)
    }

    pub fn from_start(&self, position: usize) -> Result<Game, ReplayError> {
        self.seek(position, 0)
    }

    fn seek(&self, position: usize, checkpoint: usize) -> Result<Game, ReplayError> {
        if position > self.position() {
            return Err(error(position, "out of range"));
        }
        let mut game = if checkpoint == 0 {
            self.header.start()?
        } else {
            Game::restore(&self.snapshots[checkpoint - 1])
        };
        for input in &self.inputs[game.position()..position] {
            input.apply(&mut game)?;
        }
        Ok(game)
    }
}
