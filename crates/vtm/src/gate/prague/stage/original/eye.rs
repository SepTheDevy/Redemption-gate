//! What the original game wanted to see. Its scripts name the people of a view and choose one of the old cameras for
//! nearly every line. The film camera takes that as a wish, and whoever speaks turns to the one the original showed.
use super::*;
use vtm_game::camera::director::Wish;

/// Farther apart than this nobody talks to each other.
const APART: f32 = 900.;

/// The camera orders of the running conversation.
#[derive(Default)]
pub(super) struct Eye {
    /// The people of the view. They stay until the script names others.
    pair: Option<[i32; 2]>,
    /// The view of this line: which camera, how high and how far away.
    shot: Option<[i32; 3]>,
    /// The script has changed the picture in this line.
    cut: bool,
    /// It lets the picture go dark in this line.
    dims: bool,
}

impl Eye {
    /// A line begins. Its people may be those of the line before.
    pub fn blink(&mut self) {
        self.shot = None;
        (self.cut, self.dims) = (false, false);
    }
    pub fn pair(&mut self, first: i32, second: i32) {
        self.pair = Some([first, second]);
        self.cut = true;
    }
    pub fn shot(&mut self, view: i32, rise: i32, step: i32) {
        self.shot = Some([view, rise, step]);
        self.cut = true;
    }
    pub fn cut(&mut self) {
        self.cut = true;
    }
    pub fn dim(&mut self) {
        self.dims = true;
    }
    /// The picture of before goes dark, and whoever speaks is only heard. Their own scene opens with the next line.
    fn closes(&self) -> bool {
        self.dims && !self.cut
    }
    /// The other one of the two in the picture.
    fn partner(&self, of: i32) -> Option<i32> {
        match self.pair? {
            [a, b] if a == of => Some(b),
            [a, b] if b == of => Some(a),
            _ => None,
        }
        .filter(|id| *id != 0 && *id != of)
    }
}

/// Whether a camera could film this one.
fn on_stage(r: &crate::game::Running, id: i32) -> Option<usize> {
    let k = r.index_of(id).filter(|_| id != 0)?;
    let thing = &r.world.things[k];
    let seen = r.scene.looks.get(k).is_none_or(|l| l.alpha > 0.2);
    (matches!(thing.thing_type, 0 | 7) && thing.model.is_some() && seen).then_some(k)
}

impl Gate {
    /// Whether the picture of the line before goes on, because the script has not asked for another.
    pub(in crate::gate::prague::stage) fn eye_rests(&self) -> bool {
        let own = &self.story.originals;
        own.current.is_some() && !own.eye.cut
    }

    /// Whether this line is a voice over the picture of before, which goes dark.
    pub(in crate::gate::prague::stage) fn eye_closes(&self) -> bool {
        let own = &self.story.originals;
        own.current.is_some() && own.eye.closes()
    }

    /// To whom the original turns the one who speaks.
    pub(in crate::gate::prague::stage) fn turned_to(
        &self,
        h: &Handle,
        actor: usize,
    ) -> Option<usize> {
        let eye = &self.story.originals.eye;
        h.run(|r, _| {
            let other = on_stage(r, eye.partner(r.guid(actor))?)?;
            let [a, b] = [actor, other].map(|k| r.world.things[k].position);
            (other != actor && distance(a, b) < APART).then_some(other)
        })
        .flatten()
    }

    /// The view that the original had for this line.
    pub(in crate::gate::prague::stage) fn wish(&self, h: &Handle) -> Option<Wish> {
        let eye = &self.story.originals.eye;
        let ([a, b], shot) = (eye.pair?, eye.shot?);
        let wish = h.run(|r, _| {
            let id = |guid| on_stage(r, guid).map(|k| ThingId(k as u32));
            let second = id(b);
            // A view of someone who is not there would show nothing.
            if b != 0 && second.is_none() && matches!(shot[0], 1 | 5 | 7 | 9) {
                return None;
            }
            Some(Wish::of(id(a)?, second, shot))
        });
        wish.flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_people_of_a_view_stay_and_the_view_does_not() {
        let mut eye = Eye::default();
        assert_eq!(eye.partner(7), None);
        eye.pair(7, 9);
        eye.shot(6, 2, 2);
        assert!(eye.cut);
        eye.blink();
        assert!(!eye.cut && eye.shot.is_none());
        assert_eq!((eye.partner(7), eye.partner(9)), (Some(9), Some(7)));
        assert_eq!(eye.partner(8), None);
    }

    #[test]
    fn a_voice_is_heard_over_a_picture_that_goes_dark() {
        let mut eye = Eye::default();
        assert!(!eye.closes());
        eye.dim();
        assert!(eye.closes());
        // The next line is seen again.
        eye.blink();
        assert!(!eye.closes());
        // A picture of its own goes dark over the one it shows.
        eye.dim();
        eye.shot(6, 2, 2);
        assert!(!eye.closes());
    }

    #[test]
    fn a_view_of_one_person_names_nobody_else() {
        let mut eye = Eye::default();
        eye.pair(7, 0);
        assert_eq!((eye.partner(7), eye.partner(0)), (None, Some(7)));
        eye.pair(7, 7);
        assert_eq!(eye.partner(7), None);
    }
}
