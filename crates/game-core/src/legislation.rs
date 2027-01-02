use crate::{
    DiscussionSubphase, Error, Event, Game, Outcome, Party, Phase, Policy, Power, PublicState,
    Reason, Seat,
};
use rand::{SeedableRng, rngs::StdRng, seq::SliceRandom};

pub(crate) enum Enactment {
    Legislature,
    Chaos,
}

pub(crate) enum ShuffleSource<'a> {
    Seeded,
    Required(Option<Vec<Policy>>),
    RecordedStream(&'a mut std::vec::IntoIter<Vec<Policy>>),
    RecordedExact(Option<&'a [Policy]>),
}

impl Game {
    pub(crate) fn is_chancellor(&self, seat: Seat) -> bool {
        self.public
            .last_government
            .is_some_and(|g| g.chancellor == seat)
    }

    pub(crate) fn hand(&self, seat: Seat) -> &[Policy] {
        if self
            .public
            .discussion
            .as_ref()
            .is_some_and(|d| d.subphase == DiscussionSubphase::Claim)
        {
            return &[];
        }
        match self.public.phase {
            Phase::PresidentDiscard if seat == self.public.president => &self.policies.hand,
            Phase::ChancellorDiscard | Phase::VetoResponse | Phase::ForcedDiscard
                if self.is_chancellor(seat) =>
            {
                &self.policies.hand
            }
            _ => &[],
        }
    }

    pub(crate) fn discard(
        &mut self,
        seat: Seat,
        policy: Policy,
        shuffles: &mut ShuffleSource<'_>,
    ) -> Result<(), Error> {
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
            Ok(())
        } else {
            let enacted = cards.hand.pop().unwrap();
            self.enact(enacted, Enactment::Legislature, shuffles)
        }
    }

    pub(crate) fn enact(
        &mut self,
        policy: Policy,
        source: Enactment,
        shuffles: &mut ShuffleSource<'_>,
    ) -> Result<(), Error> {
        self.public.tracker = 0;
        self.announce(Event::Enacted(policy));
        match policy {
            Policy::Liberal => self.public.liberal += 1,
            Policy::Fascist => self.public.fascist += 1,
        }

        if self.public.liberal == 5 {
            self.end(Party::Liberal, Reason::FiveLiberal);
            return Ok(());
        }
        if self.public.fascist == 6 {
            self.end(Party::Fascist, Reason::SixFascist);
            return Ok(());
        }
        self.replenish(shuffles)?;
        let pending_power = if matches!(source, Enactment::Legislature) && policy == Policy::Fascist
        {
            self.public.power()
        } else {
            None
        };
        if matches!(source, Enactment::Legislature) && self.comm.is_some() {
            self.enter_claim_window(pending_power);
        } else if let Some(power) = pending_power {
            self.enter_executive_power(power);
        } else {
            self.rotate();
        }
        Ok(())
    }

    pub(crate) fn end(&mut self, winner: Party, reason: Reason) {
        let outcome = Outcome { winner, reason };
        self.public.outcome = Some(outcome);
        self.public.phase = Phase::Terminal;
        self.clear_discussion_turn();
        self.announce(Event::Ended(outcome));
    }

    pub(crate) fn replenish(&mut self, shuffles: &mut ShuffleSource<'_>) -> Result<(), Error> {
        let cards = &mut self.policies;
        if cards.draw.len() >= 3 {
            return Ok(());
        }
        cards.draw.append(&mut cards.discarded);
        let next = match shuffles {
            ShuffleSource::Seeded => {
                // Domain-separated from opening generation. A recorded shuffle also advances this index.
                let mut seed = [0; 32];
                seed[..8].copy_from_slice(&self.seed.to_le_bytes());
                seed[8..16].copy_from_slice(&(self.shuffles.len() as u64).to_le_bytes());
                seed[16..23].copy_from_slice(b"shuffle");
                cards.draw.shuffle(&mut StdRng::from_seed(seed));
                cards.draw.clone()
            }
            ShuffleSource::Required(order) => {
                let candidate = order.take().ok_or(Error::Shuffle)?;
                validate_shuffle(&cards.draw, &candidate)?;
                candidate
            }
            ShuffleSource::RecordedStream(orders) => {
                let candidate = orders.next().ok_or(Error::Shuffle)?;
                validate_shuffle(&cards.draw, &candidate)?;
                candidate
            }
            ShuffleSource::RecordedExact(order) => {
                let candidate = order.take().ok_or(Error::Shuffle)?;
                validate_shuffle(&cards.draw, candidate)?;
                candidate.to_vec()
            }
        };
        cards.draw = next.clone();
        self.shuffles.push(next);
        self.announce(Event::Shuffled);
        Ok(())
    }
}

fn validate_shuffle(existing: &[Policy], candidate: &[Policy]) -> Result<(), Error> {
    let blues = |deck: &[Policy]| deck.iter().filter(|&&p| p == Policy::Liberal).count();
    if candidate.len() != existing.len() || blues(candidate) != blues(existing) {
        return Err(Error::Shuffle);
    }
    Ok(())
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
