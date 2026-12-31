//! The rooms a film take shows. The walk through the openings starts in the room of the lens. A film lens may stand in
//! a room that merely touches the one of the people, and then the walk never gets to them.

/// A room and the place of a head in it.
pub type SeenRoom = (usize, [f32; 3]);

/// The rooms of everyone whom the running take has shown so far, each with the place of a head in it.
#[derive(Clone, Debug, Default)]
pub struct Filmed {
    age: f32,
    rooms: Vec<SeenRoom>,
}

impl Filmed {
    /// `seen` is how long the running take has been on the screen, and the people in it now. None while no take runs.
    /// A room stays until the next cut: someone who passes behind a pillar does not take the room along.
    pub fn follow(&mut self, seen: Option<(f32, Vec<SeenRoom>)>) {
        let Some((age, seen)) = seen else {
            *self = Filmed::default();
            return;
        };
        if age < self.age {
            self.rooms.clear();
        }
        self.age = age;
        for (room, head) in seen {
            match self.rooms.iter_mut().find(|r| r.0 == room) {
                Some(r) => r.1 = head,
                None => self.rooms.push((room, head)),
            }
        }
    }

    pub fn rooms(&self) -> &[SeenRoom] {
        &self.rooms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_stays_in_the_picture_until_the_next_cut() {
        let rooms = |f: &Filmed| f.rooms().iter().map(|r| r.0).collect::<Vec<_>>();
        let mut film = Filmed::default();
        film.follow(Some((0., vec![(9, [0.; 3]), (43, [1.; 3])])));
        assert_eq!(rooms(&film), [9, 43]);
        // One of them passes behind a pillar, the other walks on.
        film.follow(Some((16., vec![(43, [2.; 3])])));
        assert_eq!(rooms(&film), [9, 43]);
        assert_eq!(film.rooms()[1].1, [2.; 3]);
        film.follow(Some((0., vec![(5, [0.; 3])])));
        assert_eq!(rooms(&film), [5]);
        film.follow(None);
        assert!(film.rooms().is_empty());
        film.follow(Some((40., vec![(7, [0.; 3])])));
        assert_eq!(rooms(&film), [7]);
    }
}
