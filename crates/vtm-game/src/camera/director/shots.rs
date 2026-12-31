//! The words of a film crew: how much a shot shows, from which height it looks, and how it moves.

/// What the lens shows of its subject.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The place, with small people in it.
    Vista,
    /// The room with everyone in it.
    Wide,
    /// One person from head to foot.
    Full,
    /// Both people side by side.
    Two,
    /// The two face to face, seen exactly from the side.
    Profile,
    /// Over the listener's shoulder.
    Over,
    /// Waist up.
    Medium,
    /// Head and shoulders.
    Close,
    /// The face alone.
    Face,
    /// Brow to chin. For the one moment of a scene.
    Eyes,
    /// From above, for someone who lies down.
    Above,
    /// Walking beside someone.
    Along,
}

/// The height of the lens, and the horizon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Angle {
    #[default]
    Level,
    /// Looks up. The subject has the power.
    Low,
    /// Looks down. The subject is small or lost.
    High,
    /// A tilted horizon. Something is wrong.
    Dutch,
}

/// The way of the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    /// Almost still.
    Hold,
    /// Closer: a thought, a decision, a threat.
    Push,
    /// Away: loneliness, or the end of a scene.
    Pull,
    /// Around the subject: tension.
    Arc,
    /// Sideways past the people.
    Slide,
    /// Down from high above, or up from the floor.
    Crane,
    /// The lens climbs or sinks while it looks at the same face.
    Rise,
    /// Out from behind the listener.
    Reveal,
    /// The room grows behind a face that keeps its size.
    Vertigo,
    /// With someone who walks.
    Follow,
}

macro_rules! names {
    ($type:ty { $($name:literal => $value:ident),+ $(,)? }) => {
        impl $type {
            pub const ALL: &'static [Self] = &[$(Self::$value),+];
            pub fn name(self) -> &'static str {
                match self { $(Self::$value => $name),+ }
            }
            pub fn named(name: &str) -> Option<Self> {
                match name { $($name => Some(Self::$value),)+ _ => None }
            }
        }
    };
}
names!(Kind {
    "vista" => Vista, "wide" => Wide, "full" => Full, "two" => Two, "profile" => Profile, "shoulder" => Over,
    "medium" => Medium, "close" => Close, "face" => Face, "eyes" => Eyes, "above" => Above, "along" => Along,
});
names!(Angle { "level" => Level, "low" => Low, "high" => High, "dutch" => Dutch });
names!(Move {
    "hold" => Hold, "push" => Push, "pull" => Pull, "arc" => Arc, "slide" => Slide, "crane" => Crane,
    "rise" => Rise, "reveal" => Reveal, "vertigo" => Vertigo, "follow" => Follow,
});

impl Kind {
    /// Half the height of the picture at the subject, in world units. A person is about 170 high.
    pub(super) fn half(self) -> f32 {
        match self {
            Kind::Vista => 290.,
            Kind::Wide => 138.,
            Kind::Full => 100.,
            Kind::Two => 64.,
            Kind::Profile => 50.,
            Kind::Over => 44.,
            Kind::Medium => 47.,
            Kind::Close => 30.,
            Kind::Face => 22.,
            Kind::Eyes => 15.5,
            Kind::Above => 58.,
            Kind::Along => 92.,
        }
    }
    /// The preferred vertical field of view in degrees. Long lenses flatten faces less than short ones distort them.
    pub(super) fn lens(self) -> f32 {
        match self {
            Kind::Vista => 48.,
            Kind::Wide => 40.,
            Kind::Full => 34.,
            Kind::Two => 30.,
            Kind::Profile => 25.,
            Kind::Over => 24.,
            Kind::Medium => 25.,
            Kind::Close => 20.,
            Kind::Face => 17.,
            Kind::Eyes => 14.,
            Kind::Above | Kind::Along => 34.,
        }
    }
    /// How far the background and the shoulder in front fall out of focus, 0 to 1.
    pub fn softness(self) -> f32 {
        match self {
            Kind::Vista => 0.05,
            Kind::Wide => 0.12,
            Kind::Full => 0.3,
            Kind::Two => 0.34,
            Kind::Profile => 0.55,
            Kind::Over => 0.85,
            Kind::Medium => 0.72,
            Kind::Close => 1.,
            Kind::Face | Kind::Eyes => 1.15,
            Kind::Above => 0.5,
            Kind::Along => 0.3,
        }
    }
    /// The room matters more than a face.
    pub fn open(self) -> bool {
        matches!(self, Kind::Vista | Kind::Wide | Kind::Full | Kind::Two)
    }
    /// Both people belong to the picture.
    pub fn shared(self) -> bool {
        matches!(
            self,
            Kind::Vista | Kind::Wide | Kind::Two | Kind::Profile | Kind::Over
        )
    }
    pub fn near(self) -> bool {
        matches!(self, Kind::Close | Kind::Face | Kind::Eyes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_read_back() {
        for &k in Kind::ALL {
            assert_eq!(Kind::named(k.name()), Some(k));
            assert!((10.0..60.).contains(&k.lens()) && (0. ..1.3).contains(&k.softness()));
        }
        for &a in Angle::ALL {
            assert_eq!(Angle::named(a.name()), Some(a));
        }
        for &m in Move::ALL {
            assert_eq!(Move::named(m.name()), Some(m));
        }
        assert_eq!(Kind::named("Close"), None);
    }
}
