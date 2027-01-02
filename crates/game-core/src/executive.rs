use crate::{Action, Event, Game, Party, Phase, Reason, Role, Seat};

impl Game {
    pub(crate) fn peek(&mut self) {
        let top = self
            .policies
            .draw
            .first_chunk::<3>()
            .expect("deck replenished before peek");
        self.history[self.public.president.0 as usize].push(Event::Peeked(*top));
        self.record_peek(self.public.president);
        self.rotate();
    }

    pub(crate) fn investigation_targets(&self) -> Vec<Action> {
        self.living_others(self.public.president)
            .filter(|&s| {
                !self.history[self.public.president.0 as usize].contains(&Event::Investigated(s))
            })
            .map(Action::Investigate)
            .collect()
    }

    pub(crate) fn investigate(&mut self, target: Seat) {
        let party = match self.opening.roles[target.0 as usize] {
            Role::Liberal => Party::Liberal,
            Role::Hitler | Role::Fascist => Party::Fascist,
        };
        self.announce(Event::Investigated(target));
        self.record_investigate(self.public.president, target);
        self.history[self.public.president.0 as usize].push(Event::PartyRevealed(party));
        self.rotate();
    }

    pub(crate) fn special_election(&mut self, seat: Seat, target: Seat) {
        self.announce(Event::SpecialElectionCalled {
            president: seat,
            target,
        });
        self.special_election_caller = Some(seat);
        self.public.president = target;
        self.public.phase = Phase::Nomination;
        self.enter_nomination_window();
    }

    pub(crate) fn execute(&mut self, target: Seat) {
        self.public.executed.push(target);
        self.announce(Event::Executed(target));
        if self.opening.roles[target.0 as usize] == Role::Hitler {
            self.end(Party::Liberal, Reason::HitlerExecuted);
        } else {
            self.rotate();
        }
    }
}
