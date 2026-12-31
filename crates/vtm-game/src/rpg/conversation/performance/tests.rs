use super::*;

const PINK: u32 = 48;
const CHRISTOF: u32 = 7;
const KEEPER: u32 = 51;
const LILY: u32 = 8;

const ORDER: &str = "Well, well, well. Hey! Barkeep! Get this antique bloodsucker a swig a' vitae, courtesy of Pink \
                     of Clan Brujah! And don't water it down, ya mortal worm!";

fn names() -> Vec<(String, u32)> {
    [
        ("christof", CHRISTOF),
        ("pink", PINK),
        ("barkeep", KEEPER),
        ("lily", LILY),
        ("big al", 60),
    ]
    .map(|(n, w)| (n.to_owned(), w))
    .into()
}

fn play(text: &str, ms: u32, seed: u32, check: impl Fn(&Plan)) {
    let reading = Reading::of(text);
    let names = names();
    check(&plan(&Scene {
        text,
        reading: &reading,
        ms,
        speaker: PINK,
        listener: Some(CHRISTOF),
        others: &[LILY],
        names: &names,
        friends: &[],
        next: Some(CHRISTOF),
        gestures: gestures::of("pink", 35),
        recent: &[],
        seed,
    }));
}

/// What `who` looks at after `at` milliseconds.
fn eyes(p: &Plan, who: u32, at: u32) -> Option<Look> {
    p.deeds
        .iter()
        .filter(|d| d.who == who && d.at <= at)
        .filter_map(|d| match d.act {
            Act::Look(l, _) => Some(l),
            _ => None,
        })
        .next_back()
}

#[test]
fn a_call_to_the_barkeeper_goes_to_the_barkeeper() {
    let reading = Reading::of(ORDER);
    let ms = 9000;
    let call = (reading.heard(ORDER, "barkeep").unwrap() * ms as f32) as u32;
    let guest = (reading.heard(ORDER, "this").unwrap() * ms as f32) as u32;
    for seed in 0..40 {
        play(ORDER, ms, seed, |p| {
            assert_eq!(eyes(p, PINK, 300), Some(Look::Person(CHRISTOF)));
            assert_eq!(eyes(p, PINK, call), Some(Look::Person(KEEPER)));
            // The guest gets a look with the word that means them.
            assert_eq!(eyes(p, PINK, guest + 100), Some(Look::Person(CHRISTOF)));
            assert!(
                p.deeds
                    .iter()
                    .any(|d| d.who == PINK && d.at < call && d.act == Act::Turn(KEEPER))
            );
            // The keeper answers with the body, and the picture may show it.
            assert!(
                p.deeds
                    .iter()
                    .any(|d| d.who == KEEPER && d.at > call && d.act == Act::Turn(PINK))
            );
            assert!(p.named.iter().any(|n| n.1 == KEEPER));
        });
    }
}

#[test]
fn a_name_in_a_sentence_is_talked_about_and_a_name_alone_is_called() {
    let called = |text: &str| {
        let reading = Reading::of(text);
        let names = names();
        let scene = Scene {
            text,
            reading: &reading,
            ms: 5000,
            speaker: PINK,
            listener: Some(CHRISTOF),
            others: &[],
            names: &names,
            friends: &[],
            next: None,
            gestures: gestures::of("pink", 35),
            recent: &[],
            seed: 1,
        };
        let (address, named) = addressed(&scene);
        (address.last().unwrap().to, named.len())
    };
    assert_eq!(called("Lily! Come here."), (Some(LILY), 1));
    assert_eq!(called("Come with us, Lily."), (Some(LILY), 1));
    assert_eq!(called("My dear Lily, you must rest."), (Some(LILY), 1));
    assert_eq!(called("Then Lily told me."), (Some(CHRISTOF), 1));
    assert_eq!(called("It was Lily's idea."), (Some(CHRISTOF), 1));
    assert_eq!(
        called("Lily, stay here. Christof, come with me."),
        (Some(CHRISTOF), 1)
    );
    assert_eq!(
        called("Lily, stay. Forgive me, milord."),
        (Some(CHRISTOF), 1)
    );
    assert_eq!(called("I met Lily, Big Al and Pink."), (Some(CHRISTOF), 2));
    // Nobody calls themselves.
    assert_eq!(called("Pink! That is my name."), (Some(CHRISTOF), 0));
}

#[test]
fn the_plan_stays_inside_the_line_and_looks_never_tear() {
    let lines = [
        ORDER,
        "No. I will not leave without her. She is lost, and I pray that heaven has mercy on my soul.",
        "Long ago the Tremere built this chantry beneath the city, because their own towers were known to all. \
         The prince told them to leave. They never did, and many of my clan were lost in the war that followed.",
        "You fool! You dare to threaten me in my own haven? I will destroy you!",
        "Where is she?",
        "Aye.",
    ];
    for text in lines {
        for seed in 0..60 {
            let ms = (text.len() as u32 * 58).max(1200);
            play(text, ms, seed, |p| {
                assert!(p.deeds.iter().all(|d| d.at <= ms + 400), "{text}");
                assert!(p.deeds.is_sorted_by_key(|d| d.at));
                for who in [PINK, CHRISTOF, LILY] {
                    let turns: Vec<_> = p
                        .deeds
                        .iter()
                        .filter(|d| d.who == who && matches!(d.act, Act::Look(..)))
                        .collect();
                    assert!(!turns.is_empty());
                    for w in turns.windows(2) {
                        // The last look before the next speaker may be short.
                        assert!(
                            w[1].at - w[0].at >= 120 || w[1].at + 400 >= ms || w[1].at < 900,
                            "{text} {who} {turns:?}"
                        );
                    }
                }
                // Every gesture ends.
                let mut open = false;
                for d in &p.deeds {
                    match d.act {
                        Act::Gesture(_) => open = true,
                        Act::Rest => open = false,
                        _ => {}
                    }
                }
                assert!(!open, "{text}");
            });
        }
    }
}

#[test]
fn yes_nods_and_no_shakes() {
    let has = |text: &str, step: HeadMove| {
        let mut found = false;
        let cell = std::cell::Cell::new(false);
        play(text, 3000, 3, |p| {
            cell.set(p.deeds.iter().any(
                |d| matches!(d.act, Act::Head(s, _) if s == step && d.who == PINK && d.at < 200),
            ));
        });
        found |= cell.get();
        found
    };
    assert!(has("Yes. It is done.", HeadMove::Nod));
    assert!(has("Very well, we shall go.", HeadMove::Nod));
    assert!(has("Nay, it cannot be.", HeadMove::Shake));
    assert!(!has("Nothing is certain here.", HeadMove::Nod));
}

#[test]
fn a_long_story_uses_different_gestures() {
    let text = "Long ago the Tremere built this chantry beneath the city, because their own towers were known to \
                all. The prince told them to leave the land. They never did, and many of my clan were lost since. \
                Then the society came to these streets. They called it a holy war. The old castle was built upon \
                the bones of those who were first to die there.";
    let mut most = 0;
    for seed in 0..20 {
        play(text, 21_000, seed, |p| {
            let clips: Vec<_> = p
                .deeds
                .iter()
                .filter_map(|d| match d.act {
                    Act::Gesture(c) => Some(c.name),
                    _ => None,
                })
                .collect();
            assert!(clips.windows(2).all(|w| w[0] != w[1]), "{clips:?}");
            assert!(!clips.is_empty());
        });
        most += 1;
    }
    assert_eq!(most, 20);
}

#[test]
fn the_same_line_is_played_the_same_way_again() {
    let first = std::cell::RefCell::new(Plan::default());
    play(ORDER, 9000, 5, |p| *first.borrow_mut() = p.clone());
    play(ORDER, 9000, 5, |p| assert_eq!(*first.borrow(), *p));
    play(ORDER, 9000, 6, |p| assert_ne!(*first.borrow(), *p));
}
