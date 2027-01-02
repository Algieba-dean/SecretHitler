mod batch;
pub use batch::*;
use game_core::{
    Action, Ballot, ChallengeKind, ClaimablePower, Config, Error, Game, Group, InquiryTopic, Party,
    Phase, Policy, PowerClaimBody, ProposalKind, ProposedAction, RoleClaim, Seat, Speech,
    SpeechBody, SpeechCategory, SpeechOptions, StanceBody, new_game,
};
use rand::{
    Rng, SeedableRng, TryRngCore,
    rngs::{OsRng, StdRng},
    seq::IndexedRandom,
};

pub const DEFAULT_MAX_STEPS: usize = 512;
pub const DEFAULT_MAX_STEPS_GROUP_B: usize = 4096;

pub fn default_max_steps(group: Group) -> usize {
    match group {
        Group::A => DEFAULT_MAX_STEPS,
        Group::B => DEFAULT_MAX_STEPS_GROUP_B,
    }
}

/// Resolve an explicit seed or obtain a fresh starting seed from the OS.
pub fn resolve_seed(seed: Option<u64>) -> Result<u64, Error> {
    match seed {
        Some(seed) => Ok(seed),
        None => OsRng.try_next_u64().map_err(|_| Error::Entropy),
    }
}

#[derive(Debug)]
pub struct Run {
    pub game: Game,
    pub anomaly: Option<Anomaly>,
    pub policy_seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum AnomalyCause {
    StepLimit,
    NoLegalAction,
}

#[derive(Clone, Copy)]
enum Choice {
    Silence,
    Refuse,
    Category(SpeechCategory),
}

#[derive(Clone, Copy)]
enum StanceKind {
    Candidate,
    Government,
    VoteIntent,
}

#[derive(Clone, Copy)]
enum ProposedActionKind {
    RequestVeto,
    AcceptVeto,
    RejectVeto,
    Nominate,
    Investigate,
    SpecialElection,
    Execute,
    Vote,
}

// Uniform play needs only the legal subset of the player's inputs.
struct RandomPlayer(StdRng);

impl RandomPlayer {
    fn choose(&mut self, legal: &[Action]) -> Option<Action> {
        legal.choose(&mut self.0).copied()
    }

    fn choose_speech(&mut self, phase: Phase, opts: &SpeechOptions) -> Option<Action> {
        let mut choices = Vec::with_capacity(opts.enabled_categories.len() + 2);
        if opts.silence {
            choices.push(Choice::Silence);
        }
        if opts.refuse {
            choices.push(Choice::Refuse);
        }
        for &cat in &opts.enabled_categories {
            let available = match cat {
                SpeechCategory::PolicyClaim => !opts.claimable_legislations.is_empty(),
                SpeechCategory::PowerClaim => !opts.claimable_powers.is_empty(),
                SpeechCategory::IdentityClaim => !opts.all_targets.is_empty(),
                SpeechCategory::DeckEstimate => {
                    opts.deck_estimate_range.0 <= opts.deck_estimate_range.1
                }
                SpeechCategory::Trust => {
                    !opts.all_targets.is_empty() && opts.trust_range.0 <= opts.trust_range.1
                }
                SpeechCategory::Challenge => !opts.all_targets.is_empty(),
                SpeechCategory::Stance => {
                    !opts.living_targets.is_empty() || matches!(phase, Phase::Voting(_))
                }
                SpeechCategory::Proposal => true,
                SpeechCategory::Inquiry => !opts.living_targets.is_empty(),
                SpeechCategory::Retract => !opts.supersedes_ids.is_empty(),
            };
            if available {
                choices.push(Choice::Category(cat));
            }
        }
        let body = match *choices.choose(&mut self.0)? {
            Choice::Silence => SpeechBody::Silence,
            Choice::Refuse => SpeechBody::Refuse,
            Choice::Category(cat) => self.sample_body(cat, phase, opts)?,
        };
        let reply_to = self.optional_id(&opts.reply_to_ids);
        let supersedes = self.optional_id(&opts.supersedes_ids);
        Some(Action::Speak(Speech {
            body,
            reply_to,
            supersedes,
        }))
    }

    fn optional_id(&mut self, ids: &[u64]) -> Option<u64> {
        if !ids.is_empty() && self.0.random_bool(0.5) {
            ids.choose(&mut self.0).copied()
        } else {
            None
        }
    }

    fn distinct_pair(&mut self, seats: &[Seat]) -> (Seat, Seat) {
        let first_idx = self.0.random_range(0..seats.len());
        let mut second_idx = self.0.random_range(0..seats.len() - 1);
        if second_idx >= first_idx {
            second_idx += 1;
        }
        (seats[first_idx], seats[second_idx])
    }

    fn random_ballot(&mut self) -> Ballot {
        if self.0.random_bool(0.5) {
            Ballot::Yes
        } else {
            Ballot::No
        }
    }

    fn random_policy(&mut self) -> Policy {
        if self.0.random_bool(0.5) {
            Policy::Liberal
        } else {
            Policy::Fascist
        }
    }

    fn optional_ref(&mut self, max_id: u64) -> Option<u64> {
        if max_id >= 1 && self.0.random_bool(0.5) {
            Some(self.0.random_range(1..=max_id))
        } else {
            None
        }
    }

    fn sample_body(
        &mut self,
        category: SpeechCategory,
        phase: Phase,
        opts: &SpeechOptions,
    ) -> Option<SpeechBody> {
        let body = match category {
            SpeechCategory::PolicyClaim => {
                let rec = opts.claimable_legislations.choose(&mut self.0)?;
                SpeechBody::PolicyClaim {
                    legislation_id: rec.legislation_id,
                    role: rec.role,
                    liberals: self.0.random_range(0..=rec.max_liberals),
                }
            }
            SpeechCategory::PowerClaim => {
                let power = match *opts.claimable_powers.choose(&mut self.0)? {
                    ClaimablePower::Investigate {
                        public_id, target, ..
                    } => PowerClaimBody::Investigate {
                        public_id,
                        target,
                        party: if self.0.random_bool(0.5) {
                            Party::Liberal
                        } else {
                            Party::Fascist
                        },
                    },
                    ClaimablePower::Peek { public_id, .. } => PowerClaimBody::Peek {
                        public_id,
                        cards: [
                            self.random_policy(),
                            self.random_policy(),
                            self.random_policy(),
                        ],
                    },
                };
                SpeechBody::PowerClaim(power)
            }
            SpeechCategory::IdentityClaim => {
                let target = *opts.all_targets.choose(&mut self.0)?;
                let claim = *[
                    RoleClaim::Liberal,
                    RoleClaim::Fascist,
                    RoleClaim::Hitler,
                    RoleClaim::NotHitler,
                ]
                .choose(&mut self.0)?;
                SpeechBody::IdentityClaim { target, claim }
            }
            SpeechCategory::DeckEstimate => SpeechBody::DeckEstimate {
                liberal_remaining: self
                    .0
                    .random_range(opts.deck_estimate_range.0..=opts.deck_estimate_range.1),
            },
            SpeechCategory::Trust => {
                let target = *opts.all_targets.choose(&mut self.0)?;
                SpeechBody::Trust {
                    target,
                    score: self.0.random_range(opts.trust_range.0..=opts.trust_range.1),
                }
            }
            SpeechCategory::Challenge => {
                let target = *opts.all_targets.choose(&mut self.0)?;
                let max_id = opts.referenceable_public_id_max;
                let mut kinds = vec![ChallengeKind::Accuse, ChallengeKind::Defend];
                if max_id >= 1 {
                    kinds.push(ChallengeKind::QuestionClaim);
                }
                if max_id >= 2 {
                    kinds.push(ChallengeKind::Contradiction);
                }
                let kind = *kinds.choose(&mut self.0)?;
                let (reference, secondary_reference) = match kind {
                    ChallengeKind::Accuse | ChallengeKind::Defend => {
                        (self.optional_ref(max_id), self.optional_ref(max_id))
                    }
                    ChallengeKind::QuestionClaim => (Some(self.0.random_range(1..=max_id)), None),
                    ChallengeKind::Contradiction => {
                        let a = self.0.random_range(1..=max_id);
                        let mut b = self.0.random_range(1..max_id);
                        if b >= a {
                            b += 1;
                        }
                        (Some(a), Some(b))
                    }
                };
                SpeechBody::Challenge {
                    kind,
                    target,
                    reference,
                    secondary_reference,
                }
            }
            SpeechCategory::Stance => {
                let mut variants = Vec::with_capacity(3);
                if !opts.living_targets.is_empty() {
                    variants.push(StanceKind::Candidate);
                }
                if opts.living_targets.len() >= 2 {
                    variants.push(StanceKind::Government);
                }
                if matches!(phase, Phase::Voting(_)) {
                    variants.push(StanceKind::VoteIntent);
                }
                let stance = match *variants.choose(&mut self.0)? {
                    StanceKind::Candidate => StanceBody::Candidate {
                        target: *opts.living_targets.choose(&mut self.0)?,
                        support: self.0.random_bool(0.5),
                    },
                    StanceKind::Government => {
                        let (president, chancellor) = self.distinct_pair(&opts.living_targets);
                        StanceBody::Government {
                            president,
                            chancellor,
                            support: self.0.random_bool(0.5),
                        }
                    }
                    StanceKind::VoteIntent => StanceBody::VoteIntent {
                        ballot: self.random_ballot(),
                    },
                };
                SpeechBody::Stance(stance)
            }
            SpeechCategory::Proposal => {
                let kind = if !opts.living_targets.is_empty() && self.0.random_bool(0.5) {
                    ProposalKind::Suggest {
                        to: *opts.living_targets.choose(&mut self.0)?,
                    }
                } else {
                    ProposalKind::Commit
                };
                let mut action_kinds = vec![
                    ProposedActionKind::RequestVeto,
                    ProposedActionKind::AcceptVeto,
                    ProposedActionKind::RejectVeto,
                ];
                if !opts.living_targets.is_empty() {
                    action_kinds.extend([
                        ProposedActionKind::Nominate,
                        ProposedActionKind::Investigate,
                        ProposedActionKind::SpecialElection,
                        ProposedActionKind::Execute,
                    ]);
                }
                if opts.living_targets.len() >= 2 {
                    action_kinds.push(ProposedActionKind::Vote);
                }
                let target_action = match *action_kinds.choose(&mut self.0)? {
                    ProposedActionKind::RequestVeto => ProposedAction::RequestVeto,
                    ProposedActionKind::AcceptVeto => ProposedAction::AcceptVeto,
                    ProposedActionKind::RejectVeto => ProposedAction::RejectVeto,
                    ProposedActionKind::Nominate => {
                        ProposedAction::Nominate(*opts.living_targets.choose(&mut self.0)?)
                    }
                    ProposedActionKind::Investigate => {
                        ProposedAction::Investigate(*opts.living_targets.choose(&mut self.0)?)
                    }
                    ProposedActionKind::SpecialElection => {
                        ProposedAction::SpecialElection(*opts.living_targets.choose(&mut self.0)?)
                    }
                    ProposedActionKind::Execute => {
                        ProposedAction::Execute(*opts.living_targets.choose(&mut self.0)?)
                    }
                    ProposedActionKind::Vote => {
                        let (president, chancellor) = self.distinct_pair(&opts.living_targets);
                        ProposedAction::Vote {
                            president,
                            chancellor,
                            ballot: self.random_ballot(),
                        }
                    }
                };
                SpeechBody::Proposal {
                    kind,
                    target_action,
                }
            }
            SpeechCategory::Inquiry => SpeechBody::Inquiry {
                target: *opts.living_targets.choose(&mut self.0)?,
                topic: *[
                    InquiryTopic::PolicyClaim,
                    InquiryTopic::PowerClaim,
                    InquiryTopic::Identity,
                    InquiryTopic::VoteReason,
                    InquiryTopic::ActionPlan,
                ]
                .choose(&mut self.0)?,
            },
            SpeechCategory::Retract => SpeechBody::Retract {
                target_public_id: *opts.supersedes_ids.choose(&mut self.0)?,
            },
        };
        Some(body)
    }
}

/// Run one game, automatically obtaining missing seeds independently.
/// An exhausted budget yields a replayable anomaly unless the last action won.
pub fn run_random(
    mut config: Config,
    policy_seed: Option<u64>,
    max_steps: usize,
) -> Result<Run, Error> {
    let count = config.players;
    let rules = config.rules;
    let group = config.group;
    config.seed = Some(resolve_seed(config.seed)?);
    let mut game = new_game(config)?;
    let policy_seed = resolve_seed(policy_seed)?;
    let mut root = StdRng::seed_from_u64(policy_seed);
    let mut players: Vec<_> = (0..count)
        .map(|_| RandomPlayer(StdRng::from_rng(&mut root)))
        .collect();
    'play: while !game.is_terminal() && game.position() < max_steps {
        for (seat, player) in (0..count).map(Seat).zip(&mut players) {
            let legal = game.legal_actions(seat)?;
            if !legal.is_empty() {
                let action = player.choose(&legal).ok_or(Error::IllegalAction)?;
                game.step(seat, action)?;
                continue 'play;
            }
            if game
                .public()
                .discussion
                .as_ref()
                .is_some_and(|d| d.speaker == Some(seat))
            {
                let obs = game.observe(seat)?;
                if let Some(opts) = &obs.speech_options {
                    let action = player
                        .choose_speech(obs.public.phase, opts)
                        .ok_or(Error::IllegalAction)?;
                    game.step(seat, action)?;
                    continue 'play;
                }
            }
        }
        break;
    }
    let anomaly = if game.is_terminal() {
        None
    } else {
        let cause = if game.position() == max_steps {
            AnomalyCause::StepLimit
        } else {
            AnomalyCause::NoLegalAction
        };
        Some(Anomaly {
            rules,
            group,
            players: count,
            policy_seed,
            seed: game.seed(),
            position: game.position(),
            cause,
            expected: "Terminal".into(),
            actual: format!("{cause:?} ({:?})", game.public().phase),
            record: game.record().map_err(|_| Error::Record)?,
        })
    };
    Ok(Run {
        game,
        policy_seed,
        anomaly,
    })
}

/// Trusted diagnostic. Includes all private information through position.
#[derive(Debug, serde::Serialize)]
pub struct Anomaly {
    pub rules: u32,
    pub group: game_core::Group,
    pub players: u8,
    pub seed: u64,
    pub policy_seed: u64,
    pub position: usize,
    pub cause: AnomalyCause,
    pub expected: String,
    pub actual: String,
    pub record: String,
}
