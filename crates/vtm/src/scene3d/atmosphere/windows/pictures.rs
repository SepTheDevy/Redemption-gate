//! Which pictures of the levels show windows onto a street, and where in them the glass is.
//! Church windows, windows that are seen from inside and shop windows with writing are left out.

/// The glass of one window in a picture.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hole {
    /// Left, top, right and bottom in shares of the picture.
    pub frame: [f32; 4],
    /// Height of its round top in the same way.
    pub arch: f32,
    /// What holds its glass, if that is not the same in all of the picture.
    held: Option<Held>,
}

/// What holds the glass in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Held {
    /// Black lead between small panes.
    Lead,
    /// Pale lines on dark glass.
    Pale,
    /// Panes across and up, and half the width of a bar as a share of the picture's width.
    Bars([u8; 2], f32),
    /// Round panes in lead: how many a row is wide, which begins and ends with half a one, how
    /// many rows there are, and half the width of the lead in the same way.
    Rounds([u8; 2], f32),
    /// Diamonds in lead across and up, and half the width of the lead.
    Diamonds([u8; 2], f32),
    /// It is an opening without glass.
    Nothing,
}

#[derive(Debug)]
pub(super) struct Picture {
    /// The pictures of the kind that are painted dark, and those painted with light behind them.
    dark: &'static [&'static str],
    lit: &'static [&'static str],
    /// A picture without holes is glass all over. As much of a wall as shows it is one window.
    pub holes: &'static [Hole],
    pub held: Held,
    /// How much of the painted colour stays in the glass.
    pub stain: f32,
    /// Its holes look into the same room.
    pub shared: bool,
}

impl Picture {
    const fn shared(self) -> Self {
        Self {
            shared: true,
            ..self
        }
    }

    /// What holds the glass of one of its holes, or of all of it if it has none.
    pub fn held(&self, hole: usize) -> Held {
        let own = self.holes.get(hole).and_then(|h| h.held);
        own.unwrap_or(self.held)
    }
}

/// The kind of a picture and whether it is painted lit, by the last part of its name.
pub(super) fn find(name: &str) -> Option<(usize, bool)> {
    PICTURES.iter().enumerate().find_map(|(kind, p)| {
        let lit = p.lit.contains(&name);
        (lit || p.dark.contains(&name)).then_some((kind, lit))
    })
}

const fn hole(left: f32, top: f32, right: f32, bottom: f32) -> Hole {
    round(left, top, right, bottom, 0.)
}
const fn round(left: f32, top: f32, right: f32, bottom: f32, arch: f32) -> Hole {
    Hole {
        frame: [left, top, right, bottom],
        arch,
        held: None,
    }
}
/// Round panes in lead, as many as in [`Held::Rounds`].
const fn rounds(left: f32, top: f32, right: f32, bottom: f32, panes: [u8; 2]) -> Hole {
    Hole {
        frame: [left, top, right, bottom],
        arch: 0.,
        held: Some(Held::Rounds(panes, 0.0035)),
    }
}
const fn picture(
    dark: &'static [&'static str],
    lit: &'static [&'static str],
    held: Held,
    stain: f32,
    holes: &'static [Hole],
) -> Picture {
    Picture {
        dark,
        lit,
        holes,
        held,
        stain,
        shared: false,
    }
}

pub(super) const PICTURES: &[Picture] = &[
    // Prague: walls with one window of round panes in lead.
    picture(
        &["brick2_win2_p", "brick3_win1_p", "brick4_win2_p"],
        &["brick2_win4_p", "brick3_win5_p", "brick4_win5_p"],
        Held::Lead,
        0.2,
        &[rounds(0.3424, 0.168, 0.6525, 0.6723, [5, 8])],
    ),
    // The same under a fan in a round arch.
    picture(
        &["brick2_win3_p", "brick3_win3_p", "brick4_win3_p"],
        &["brick2_win5_p", "brick3_win4_p", "brick4_win4_p"],
        Held::Lead,
        0.2,
        &[
            rounds(0.3424, 0.3079, 0.6525, 0.8138, [5, 8]),
            round(0.342, 0.165, 0.658, 0.278, 0.1),
        ],
    )
    .shared(),
    // The arms of an inn in coloured glass.
    picture(
        &["4swindow1_3_p", "4swindow1_4_p"],
        &["4swindow1_p", "4swindow1_2_p"],
        Held::Lead,
        1.,
        &[hole(0.32, 0.19, 0.68, 0.785)],
    ),
    picture(
        &[],
        &["pl2_window"],
        Held::Lead,
        0.2,
        &[rounds(0.3427, 0.243, 0.6555, 0.68, [5, 7])],
    ),
    picture(
        &["ctwall2_window"],
        &[],
        Held::Bars([4, 4], 0.0055),
        0.,
        &[hole(0.311, 0.186, 0.703, 0.814)],
    ),
    // Openings without glass.
    picture(
        &["brick1_win1_p"],
        &[],
        Held::Nothing,
        0.,
        &[hole(0.37, 0.153, 0.633, 0.811)],
    ),
    picture(
        &["brick_win2_p"],
        &[],
        Held::Nothing,
        0.,
        &[hole(0.244, 0.144, 0.744, 0.825)],
    ),
    picture(
        &["uwindow1_1_p"],
        &[],
        Held::Nothing,
        0.,
        &[hole(0.369, 0.186, 0.628, 0.811)],
    ),
    picture(
        &["pl1_win_p"],
        &[],
        Held::Nothing,
        0.,
        &[hole(0.306, 0.206, 0.689, 0.714)],
    ),
    // Diamonds in lead that fill whole windows.
    picture(
        &["win_lrg_p", "win_lrg_crk1_p", "win_lrg_crk2_p"],
        &["win2_lrg_p"],
        Held::Diamonds([4, 4], 0.011),
        0.2,
        &[],
    ),
    picture(
        &[
            "win_sml_p",
            "win_sml_crk1_p",
            "win_sml_crk2_p",
            "win_sml_crk3_p",
        ],
        &["win2_sml_p"],
        Held::Diamonds([4, 2], 0.011),
        0.2,
        &[],
    ),
    picture(&[], &["pmwindow2_p"], Held::Lead, 1., &[]),
    // The Golden Lane.
    picture(
        &["glwindow1_p", "glwindow2_p"],
        &[],
        Held::Pale,
        0.,
        &[hole(0.12, 0.11, 0.917, 0.894)],
    ),
    picture(
        &["glwindow3_p", "glwindow4_p"],
        &[],
        Held::Pale,
        0.,
        &[hole(0.172, 0.192, 0.828, 0.81)],
    ),
    picture(
        &["glwindow5_p"],
        &[],
        Held::Pale,
        0.,
        &[hole(0.167, 0.133, 0.828, 0.758)],
    ),
    picture(
        &[],
        &["glwindow6_p"],
        Held::Lead,
        1.,
        &[hole(0., 0., 0.411, 0.8), hole(0.525, 0.01, 0.915, 0.8)],
    ),
    picture(
        &[],
        &["glwindow7_p"],
        Held::Lead,
        1.,
        &[hole(0., 0., 0.328, 0.62), hole(0.403, 0.028, 0.694, 0.597)],
    ),
    picture(
        &[],
        &["win2_set_p"],
        Held::Lead,
        0.2,
        &[
            round(0., 0.01, 0.57, 0.283, 0.273),
            rounds(0.0195, 0.43, 0.357, 0.9275, [5, 8]),
            round(0.652, 0.295, 0.982, 0.4, 0.1),
            rounds(0.652, 0.4295, 0.982, 0.9335, [5, 8]),
        ],
    ),
    // Vienna: glass in lead that fills whole windows, some of it behind snow.
    picture(
        &[
            "erwindow1_1_v",
            "orwindow1_1_v",
            "orwindow2_1_v",
            "window1_1_v",
            "window2_1_v",
            "window3_1_v",
        ],
        &[
            "erwindow1_2_v",
            "orwindow1_2_v",
            "orwindow2_2_v",
            "window1_2_v",
            "window2_2_v",
            "window3_2_v",
            "window6_1_v",
            "window6_2_v",
            "window6_3_v",
        ],
        Held::Lead,
        0.35,
        &[],
    ),
    // Two lights under a round one in a stone arch.
    picture(
        &[
            "window4_1_v",
            "window4_2_v",
            "window4_3_v",
            "window4_4_v",
            "window4_5_v",
            "window5_1_v",
            "window5_2_v",
            "window5_3_v",
            "window5_4_v",
        ],
        &[],
        Held::Lead,
        0.2,
        &[
            hole(0.143, 0.317, 0.86, 0.86),
            round(0.15, 0.067, 0.857, 0.2, 0.133),
        ],
    )
    .shared(),
    // London: sashes with bars.
    picture(
        &["window1_1_l"],
        &["window1_2_l"],
        Held::Bars([3, 4], 0.03),
        0.,
        &[hole(0.013, 0.02, 0.987, 1.)],
    ),
    picture(
        &["window3_1_l"],
        &["window3_2_l"],
        Held::Bars([2, 4], 0.033),
        0.,
        &[hole(0.02, 0.022, 0.985, 1.)],
    ),
    picture(
        &["window2_1_l"],
        &["window2_2_l"],
        Held::Bars([1, 1], 0.),
        0.,
        &[
            hole(0.017, 0.033, 0.967, 0.44),
            hole(0.03, 0.517, 0.967, 0.873),
        ],
    )
    .shared(),
    picture(
        &["window4_1_l"],
        &[],
        Held::Bars([1, 1], 0.),
        0.,
        &[
            hole(0.027, 0.023, 0.473, 0.983),
            hole(0.527, 0.023, 0.977, 0.983),
        ],
    )
    .shared(),
    // New York: sashes of wood and steel, and a shop.
    picture(
        &["utwindow1_1_ny"],
        &["utwindow1_2_ny", "utwindow1_3_ny", "utwindow1_4_ny"],
        Held::Bars([1, 1], 0.),
        0.,
        &[
            hole(0.06, 0.1, 0.367, 0.717),
            hole(0.633, 0.1, 0.933, 0.717),
        ],
    ),
    picture(
        &["utwindow2_1_ny", "utwindow2_3_ny"],
        &["utwindow2_2_ny", "utwindow2_4_ny"],
        Held::Bars([1, 2], 0.016),
        0.,
        &[hole(0.14, 0.12, 0.455, 0.72), hole(0.54, 0.12, 0.85, 0.72)],
    ),
    picture(
        &["utwindow3_1_ny"],
        &["utwindow3_2_ny", "utwindow3_3_ny"],
        Held::Bars([1, 2], 0.015),
        0.,
        &[
            round(0.095, 0.12, 0.42, 0.82, 0.16),
            round(0.6, 0.12, 0.925, 0.82, 0.16),
        ],
    ),
    picture(
        &["utwindow4_1_ny"],
        &[],
        Held::Bars([2, 1], 0.012),
        0.,
        &[hole(0.083, 0.033, 0.917, 0.9)],
    ),
    picture(
        &["window1_2_ny", "window1_3_ny", "window1_6_ny"],
        &[
            "window1_1_ny",
            "window1_4_ny",
            "window1_5_ny",
            "window1_7_ny",
            "window1_8_ny",
        ],
        Held::Bars([1, 1], 0.),
        0.,
        &[
            hole(0.09, 0.05, 0.915, 0.465),
            hole(0.09, 0.545, 0.915, 0.94),
        ],
    )
    .shared(),
    picture(
        &["utshopwindow2_ny"],
        &[],
        Held::Bars([1, 1], 0.),
        0.,
        &[hole(0.057, 0.05, 0.967, 0.95)],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_lies_in_its_picture() {
        for p in PICTURES {
            for h in p.holes {
                let [left, top, right, bottom] = h.frame;
                assert!(0. <= left && left + 0.1 < right && right <= 1., "{p:?}");
                assert!(0. <= top && top + 0.1 < bottom && bottom <= 1., "{p:?}");
                assert!(h.arch <= bottom - top + 1e-4, "{p:?}");
            }
        }
    }

    #[test]
    fn no_picture_is_listed_twice() {
        let mut names: Vec<_> = PICTURES
            .iter()
            .flat_map(|p| p.dark.iter().chain(p.lit))
            .collect();
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all);
        assert!(find("window1_2_l").unwrap().1);
        assert!(!find("window1_1_l").unwrap().1);
        assert_eq!(find("win_lrg_day_p"), None);
    }
}
