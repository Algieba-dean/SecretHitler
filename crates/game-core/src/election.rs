use crate::{
    Ballot, Error, Event, Game, Government, Party, Phase, PublicState, Reason, Role, Seat,
    legislation::{Enactment, ShuffleSource},
};

impl Game {
    pub(crate) fn reveal(&mut self, shuffles: &mut ShuffleSource<'_>) -> Result<(), Error> {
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
                    return Ok(());
                }
                self.announce(Event::NotHitler(chancellor));
            }
            self.public.phase = Phase::PresidentDiscard;
            if let Some(d) = &mut self.public.discussion {
                d.legislation_id += 1;
            }
            self.policies.hand = self.policies.draw.drain(..3).collect();
            self.history[self.public.president.0 as usize]
                .push(Event::Hand(self.policies.hand.clone()));
            Ok(())
        } else {
            self.advance_tracker(shuffles)
        }
    }

    pub(crate) fn advance_tracker(
        &mut self,
        shuffles: &mut ShuffleSource<'_>,
    ) -> Result<(), Error> {
        self.public.tracker += 1;
        if self.public.tracker == 3 {
            self.public.last_government = None;
            // Chaos takes the original top card, even when only one or two remain.
            if self.policies.draw.is_empty() {
                self.replenish(shuffles)?;
            }
            let policy = self.policies.draw.remove(0);
            self.enact(policy, Enactment::Chaos, shuffles)
        } else {
            self.replenish(shuffles)?;
            self.rotate();
            Ok(())
        }
    }

    pub(crate) fn rotate(&mut self) {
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
        self.enter_nomination_window();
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
