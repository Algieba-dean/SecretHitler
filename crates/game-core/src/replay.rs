use crate::{
    Action, Error, Event, Game, Group, Opening, Outcome, Policy, Protocol, Seat, Snapshot,
    legislation::ShuffleSource,
    snapshot::{GROUP_A_VERSION, GROUP_B_VERSION, valid_version_envelope},
};
use serde::{Deserialize, Serialize};

const SNAPSHOT_INTERVAL: usize = 32;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    protocol: Option<Protocol>,
    seed: u64,
    opening: Opening,
    length: usize,
}

impl Header {
    fn start(&self) -> Result<Game, ReplayError> {
        if !valid_version_envelope(self.version, self.group, self.protocol) {
            return Err(error(0, "incompatible version, group, or protocol"));
        }
        Game::from_opening(
            self.rules,
            self.group,
            self.seed,
            self.opening.clone(),
            self.protocol,
        )
        .map_err(|_| error(0, "incompatible or invalid opening"))
    }
}

#[derive(Serialize)]
struct Frame<'a> {
    position: usize,
    seat: Seat,
    action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    public_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    election: Option<u32>,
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
        let (public_id, election) = match self.public.discussion.as_ref() {
            Some(d) => (Some(d.public_id), Some(d.election)),
            None => (None, None),
        };
        Frame {
            position,
            seat,
            action,
            public_id,
            election,
            snapshot: position
                .is_multiple_of(SNAPSHOT_INTERVAL)
                .then(|| self.snapshot()),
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

    /// Omniscient UTF-8 JSON Lines. Only build these on demand.
    pub fn record(&self) -> Result<String, ReplayError> {
        let (version, group, protocol) = match &self.comm {
            None => (GROUP_A_VERSION, Group::A, None),
            Some(comm) => (GROUP_B_VERSION, Group::B, Some(comm.protocol)),
        };
        let header = Header {
            kind: "full".into(),
            version,
            rules: 1,
            group,
            protocol,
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
            let expected = self.shuffles.get(index).map(Vec::as_slice);
            let mut source = ShuffleSource::RecordedExact(expected);
            game.step_inner(seat, action, &mut source)
                .map_err(|err| match err {
                    Error::Shuffle => error(position, "invalid shuffle"),
                    _ => error(position, "illegal action"),
                })?;
            text.push_str(&encode(position, game.frame(lengths, index))?);
            text.push('\n');
        }
        Ok(text)
    }

    pub fn summary(&self) -> Summary {
        Summary {
            kind: "summary",
            replayable: false,
            length: self.position(),
            outcome: self.outcome(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub kind: &'static str,
    pub replayable: bool,
    pub length: usize,
    pub outcome: Option<Outcome>,
}

#[derive(Deserialize)]
struct RecordStep {
    seat: Seat,
    action: Action,
    shuffle: Option<Vec<Policy>>,
}

impl RecordStep {
    fn apply(&self, game: &mut Game) -> Result<(), ReplayError> {
        let position = game.position() + 1;
        let mut source = ShuffleSource::RecordedExact(self.shuffle.as_deref());
        game.step_inner(self.seat, self.action, &mut source)
            .map_err(|err| match err {
                Error::Shuffle => error(position, "missing or invalid shuffle"),
                _ => error(position, "illegal action"),
            })?;
        let unconsumed = matches!(source, ShuffleSource::RecordedExact(Some(_)));
        if unconsumed {
            return Err(error(position, "missing or invalid shuffle"));
        }
        Ok(())
    }
}

/// A verified immutable record. The original controller need no longer exist.
pub struct Replay {
    header: Header,
    steps: Vec<RecordStep>,
    snapshots: Vec<Snapshot>,
}

impl Replay {
    pub fn load(text: &str) -> Result<Self, ReplayError> {
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default();
        let header: Header = serde_json::from_str(first)
            .map_err(|_| error(0, "invalid header or non-replayable summary"))?;
        if header.kind != "full"
            || !valid_version_envelope(header.version, header.group, header.protocol)
            || encode(0, &header)? != first
        {
            return Err(error(0, "incompatible record"));
        }
        let mut game = header.start()?;
        let mut steps = Vec::new();
        let mut snapshots = Vec::new();
        for line in lines {
            let position = steps.len() + 1;
            let step: RecordStep = serde_json::from_str(line)
                .map_err(|_| error(position, "invalid JSON, action or shuffle"))?;
            let lengths = game.history.iter().map(Vec::len).collect();
            let index = game.shuffles.len();
            step.apply(&mut game)?;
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
            steps.push(step);
        }
        if steps.len() != header.length {
            return Err(error(steps.len().min(header.length) + 1, "length mismatch"));
        }
        Ok(Self {
            header,
            steps,
            snapshots,
        })
    }

    pub fn position(&self) -> usize {
        self.steps.len()
    }

    pub fn at(&self, position: usize) -> Result<Game, ReplayError> {
        self.seek(position, position / SNAPSHOT_INTERVAL)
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
        for step in &self.steps[game.position()..position] {
            step.apply(&mut game)?;
        }
        Ok(game)
    }
}
