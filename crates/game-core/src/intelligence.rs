use super::{Action, Event, Game, Party, Role, Seat};

impl Game {
    pub(super) fn peek(&mut self) {
        let top = self
            .policies
            .draw
            .first_chunk::<3>()
            .expect("deck replenished before peek");
        self.history[self.public.president.0 as usize].push(Event::Peeked(*top));
        self.rotate();
    }
    pub(super) fn investigation_targets(&self) -> Vec<Action> {
        (0..self.public.players)
            .map(Seat)
            .filter(|&s| {
                s != self.public.president
                    && !self.public.executed.contains(&s)
                    && !self.history[self.public.president.0 as usize]
                        .contains(&Event::Investigated(s))
            })
            .map(Action::Investigate)
            .collect()
    }
    pub(super) fn investigate(&mut self, target: Seat) {
        let party = match self.opening.roles[target.0 as usize] {
            Role::Liberal => Party::Liberal,
            Role::Hitler | Role::Fascist => Party::Fascist,
        };
        self.announce(Event::Investigated(target));
        self.history[self.public.president.0 as usize].push(Event::PartyRevealed(party));
        self.rotate();
    }
}
