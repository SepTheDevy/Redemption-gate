//! How the window of the saves looks.
use super::*;

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let now = SystemTime::now();
    let loads = only_loads(g);
    let s = &g.desk.slots;
    let damaged = s.saves.iter().filter(|x| x.damaged.is_some()).count();
    let right = match (s.saves.len(), damaged) {
        (0, _) => String::new(),
        (1, 0) => "1 save".into(),
        (n, 0) => format!("{n} saves, newest first"),
        (n, d) => format!("{n} saves, {d} damaged"),
    };
    let quick = [Bind::QuickSave, Bind::QuickLoad].map(|b| g.keys.name(b));
    // Keys only for what there is.
    let some = !s.saves.is_empty();
    let mut keys: Vec<(&str, &str)> = Vec::new();
    if some {
        keys.push(("Double-click", "Load"));
    }
    if !loads {
        for (key, what) in quick.iter().zip(["Quicksave", "Load the quicksave"]) {
            let there = what == "Quicksave" || s.get(1).is_some();
            if !key.is_empty() && there {
                keys.push((key, what));
            }
        }
    }
    let head = Head {
        title: if loads { "Load game" } else { "Save and load" },
        foot: Foot {
            keys: &keys,
            right: &right,
        },
        ..Head::default()
    };
    p.window(WIN, &head, |p, [x, y, w, h]| {
        let pad = if w < 900. { 10. } else { 16. };
        let [x, y, w, h] = [x + pad, y + pad, w - 2. * pad, h - 2. * pad];
        let top = 36.;
        bar(g, p, [x, y, w, top]);
        let (y, h) = (y + top + 10., h - top - 10.);
        // The list takes less than half, and the large view keeps its room.
        let mine = &p.ui.screen.windows.saves;
        let empty = g.desk.slots.known
            && mine.edit != Some(Edit::New)
            && match mine.filter {
                Filter::Deleted => g.desk.slots.deleted.is_empty(),
                f => listed(g, f).next().is_none(),
            };
        // With nothing to show the list is the whole page.
        let wide = if empty {
            w
        } else {
            (w * 0.45).clamp(340., 564.).min(w - 280.).max(240.)
        };
        list(g, p, [x, y, wide, h], now);
        let gap = if w < 900. { 12. } else { 20. };
        let at = [x + wide + gap, y, w - wide - gap, h];
        if at[2] > 120. {
            detail(g, p, at, now);
        }
    });
}

/// New save and the filters, and what was said last.
fn bar(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let mine = &p.ui.screen.windows.saves;
    let (filter, said) = (mine.filter, mine.said.clone());
    let loading = mine.loading.map(|(n, _)| n);
    let narrow = w < 900.;
    let mut at = x;
    if only_loads(g) {
        if g.hud.playtest.is_some() {
            let preview = g.hud.browsing_playtest;
            for (n, text, on) in [(MINE, "My saves", !preview), (PREVIEW, "Preview", preview)] {
                let b = Knob::new(Id::Button(Button::Other(n)), text).on(on);
                at = p.button([at, y], b) + 6.;
            }
            at += 12.;
        }
    } else {
        let mut b = Knob::new(Id::Button(Button::Other(NEW)), "New save")
            .sign(Sign::Plus)
            .off(no_new(g));
        if !narrow {
            b = b.key("N");
        }
        at = p.button([at, y], b) + 18.;
    }
    let count = |f: Filter| match f {
        Filter::Deleted => g.desk.slots.deleted.len(),
        _ => listed(g, f).count(),
    };
    for f in filters(g) {
        let text = if narrow {
            count(f).to_string()
        } else {
            format!("{} {}", f.word(), count(f))
        };
        let text = if narrow && f == Filter::All {
            format!("All {text}")
        } else {
            text
        };
        let mut b = Knob::new(Id::Button(Button::Other(FILTERS + f as u16)), &text).on(f == filter);
        if let Some(sign) = f.sign() {
            b = b.sign(sign);
        }
        if at + p.button_wide(&b) > x + w {
            break;
        }
        at = p.button([at, y], b) + 6.;
    }
    // What went wrong, or what the writer of the saves did last.
    let (line, sign, tint) = if let Some(n) = loading {
        let title = g.desk.slots.get(n).map_or_else(|| label(n), Save::title);
        (format!("Loading {title}…"), Sign::Clock, AMBER)
    } else if let Some(line) = said {
        (line, Sign::Warn, RED)
    } else {
        let line = g.desk.slots.notice.clone();
        if line.starts_with("Could not") || line.starts_with("Cannot") {
            (line, Sign::Warn, RED)
        } else if line == "Saving." {
            (line, Sign::Clock, AMBER)
        } else {
            (line, Sign::Check, MINT)
        }
    };
    let room = x + w - at - 12.;
    if !line.is_empty() && room > 60. {
        let ink = strong(16., tint);
        let long = p.wide(&line, ink).min(room - 24.);
        let left = x + w - long - 24.;
        p.c.sign(sign, [left, y + h / 2. - 9., 18., 18.], tint);
        p.say([left + 24., y, long + 1., h], &line, ink);
    }
}

const ROW: f32 = 78.;
const STEP: f32 = 82.;

fn list(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, now: SystemTime) {
    let mine = &p.ui.screen.windows.saves;
    let (filter, edit) = (mine.filter, mine.edit);
    let gone = filter == Filter::Deleted;
    let picked = if gone {
        chosen_gone(g, mine)
    } else {
        chosen(g, mine).map(|s| s.slot)
    };
    let picked = if edit == Some(Edit::New) {
        None
    } else {
        picked
    };
    let rows: Vec<&Save> = listed(g, filter).collect();
    let extra = usize::from(edit == Some(Edit::New));
    let many = if gone {
        g.desk.slots.deleted.len()
    } else {
        rows.len() + extra
    };
    if many == 0 {
        let quick = g.keys.name(Bind::QuickSave);
        let text = if !g.desk.slots.known {
            "Reading the saves…".to_owned()
        } else {
            match filter {
                Filter::All => "No saved games yet.".into(),
                Filter::Own => "You have saved no game yet.".into(),
                Filter::Quick if !only_loads(g) && !quick.is_empty() => {
                    format!("No quicksave yet. {quick} makes one.")
                }
                Filter::Quick => "No quicksave yet.".into(),
                Filter::Automatic => "No automatic save yet.".into(),
                Filter::Deleted => "Nothing is deleted.".into(),
            }
        };
        p.well(r);
        p.nothing(r, &text);
        return;
    }
    // The chosen row comes into sight after the keys moved it.
    let track = Track::List(List::Saves);
    let at = if gone {
        picked
    } else {
        picked.and_then(|n| rows.iter().position(|s| s.slot == n).map(|i| i + extra))
    };
    let at = if edit == Some(Edit::New) { Some(0) } else { at };
    if std::mem::take(&mut p.ui.screen.windows.saves.follow)
        && let Some(i) = at
    {
        p.ui.scrolls.measure(track, r[3], many as f32 * STEP - 4.);
        p.ui.scrolls.show(track, i as f32 * STEP, ROW, p.now);
    }
    let full = many as f32 * STEP - 4.;
    p.scroll(track, r, full, |p, [x, y, w, _], [from, to]| {
        for i in 0..many {
            let at = [x, y + i as f32 * STEP, w, ROW];
            if at[1] > to || at[1] + ROW < from {
                continue;
            }
            if gone {
                let d = &g.desk.slots.deleted[i];
                let id = Id::Row(List::Saves, GONE + i as u32);
                p.row(at, id, Traits::TIP | Traits::MENU, picked == Some(i), None);
                thumb(p, at, None, None, Some(Sign::Trash));
                let date = d.date(now);
                words(p, at, &d.title, "Deleted save", [date.as_str(), ""], IVORY);
                continue;
            }
            if extra == 1 && i == 0 {
                name_row(g, p, at, None);
                continue;
            }
            let save = rows[i - extra];
            if edit == Some(Edit::Rename(save.slot)) {
                name_row(g, p, at, Some(save));
                continue;
            }
            let id = Id::Row(List::Saves, save.slot as u32);
            p.row(
                at,
                id,
                Traits::TIP | Traits::MENU,
                picked == Some(save.slot),
                None,
            );
            let sign = match save.kind {
                Origin::Own => Sign::Quill,
                Origin::Quick => Sign::Quick,
                Origin::Automatic => Sign::Auto,
            };
            thumb(p, at, Some(save), None, Some(sign));
            let (second, tint) = if save.damaged.is_some() {
                ("Damaged. Cannot be loaded.", RED)
            } else {
                (save.place.as_str(), IVORY)
            };
            let time = save.playing_time().unwrap_or_default();
            let date = save.date(now);
            words(p, at, &save.title(), second, [&date, &time], tint);
            if save.damaged.is_some() {
                dashes(p, at);
            }
        }
    });
}
/// Where the words of a row start. A narrow row has a smaller picture, so
/// that the name keeps its room.
fn lead(w: f32) -> f32 {
    if w < 400. { 80. } else { 123. }
}
/// The picture of a row, with the sign of the kind on it.
fn thumb(
    p: &mut Paint<'_, '_>,
    [x, y, w, h]: Rect,
    save: Option<&Save>,
    new: Option<&Gate>,
    sign: Option<Sign>,
) {
    let wide = lead(w) - 19.;
    let high = (wide * 0.625).round();
    let r = [x + 7., y + (h - high) / 2., wide, high];
    picture(p, r, save, new);
    if let Some(sign) = sign {
        let badge = [r[0], r[1] + r[3] - 22., 22., 22.];
        p.fill(badge, 0xe0100c16);
        p.border(badge, RIM);
        p.c.sign(sign, [badge[0] + 3., badge[1] + 3., 16., 16.], IVORY);
    }
}
/// The stored picture, or a plain sign where there is none. A new save shows
/// the world as it is now.
fn picture(p: &mut Paint<'_, '_>, r: Rect, save: Option<&Save>, new: Option<&Gate>) {
    p.fill(r, 0xff0b0a10);
    let side = (r[3] * 0.46).round().min(96.);
    let middle = [
        r[0] + (r[2] - side) / 2.,
        r[1] + (r[3] - side) / 2.,
        side,
        side,
    ];
    let shot = match (save, new) {
        (None, Some(g)) => g.desk.slots.view(),
        (save, _) => save.and_then(|s| s.picture.as_ref()),
    };
    match shot {
        _ if save.is_some_and(|s| s.damaged.is_some()) => p.c.sign(Sign::No, middle, RED),
        Some(shot) => {
            if !p.c.photo(r, shot) {
                p.c.sign(Sign::Clock, middle, 0xff55536a);
            }
        }
        None => p.c.sign(Sign::Ankh, middle, 0xff55536a),
    }
    p.border(r, 0xff3a3845);
}
/// The words of a row: name over place at the left, date over time at the right.
fn words(
    p: &mut Paint<'_, '_>,
    [x, y, w, h]: Rect,
    name: &str,
    second: &str,
    [date, time]: [&str; 2],
    tint: u32,
) {
    let at = x + lead(w);
    let side = p
        .wide(date, strong(16., IVORY))
        .max(p.wide(time, plain(15., LABEL)))
        .min((w - lead(w)) * 0.4);
    let room = (x + w - 12. - side - 8. - at).max(20.);
    let (up, down) = (y + h / 2. - 24., y + h / 2. + 1.);
    let strange = tint == RED;
    let name_tint = if strange { LABEL } else { IVORY };
    p.say([at, up, room, 24.], name, strong(18., name_tint));
    let under = if strange {
        strong(15., RED)
    } else {
        plain(15., LABEL)
    };
    p.say([at, down, room, 22.], second, under);
    let right = x + w - 12. - side;
    p.say([right, up, side, 24.], date, strong(16., name_tint).right());
    p.say([right, down, side, 22.], time, plain(15., LABEL).right());
}
/// A red broken line around a save that cannot be read.
fn dashes(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let one = p.one();
    let mut at = 0.;
    while at < w {
        let long = 8_f32.min(w - at);
        p.fill([x + at, y, long, one], RED);
        p.fill([x + at, y + h - one, long, one], RED);
        at += 14.;
    }
    let mut at = 0.;
    while at < h {
        let long = 8_f32.min(h - at);
        p.fill([x, y + at, one, long], RED);
        p.fill([x + w - one, y + at, one, long], RED);
        at += 14.;
    }
}

/// The field with the name, in the row of the save it names.
fn name_row(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, save: Option<&Save>) {
    let [x, y, w, h] = r;
    p.fill(r, 0xff2a0c18);
    p.border(r, SILVER);
    thumb(p, r, save, Some(g), Some(Sign::Quill));
    let entry = p.ui.search(WIN).clone();
    let focus = p.ui.focus == Some(Field::Search(WIN));
    let at = x + lead(w);
    let slot = match p.ui.screen.windows.saves.edit {
        Some(Edit::Rename(n)) => n,
        _ => g.desk.slots.free().unwrap_or(2),
    };
    let taken = g.name_problem(slot, &entry.text());
    let id = Id::Field(Field::Search(WIN));
    p.field(
        [at, y + 8., x + w - 10. - at, 32.],
        id,
        &entry,
        "Name",
        focus,
        None,
    );
    let below = y + h - 34.;
    let save_word = if save.is_some() { "Rename" } else { "Save" };
    // A narrow list has no room for the keys on the two buttons.
    let short = w < 400.;
    let keep = Knob::new(Id::Button(Button::Other(KEEP)), save_word)
        .size(Size::Small)
        .main()
        .off(taken.as_deref());
    let keep = if short { keep } else { keep.key("Enter") };
    let mut end = p.button([at, below], keep) + 8.;
    let drop = Knob::new(Id::Button(Button::Other(DROP)), "Cancel").size(Size::Small);
    let drop = if short { drop } else { drop.key("Esc") };
    end = p.button([end, below], drop) + 10.;
    if let Some(line) = &taken
        && x + w - end > 40.
    {
        p.say([end, below, x + w - 8. - end, 30.], line, plain(15., RED));
    }
}

/// The chosen save large: picture, name, company, goal and what can be done.
fn detail(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, now: SystemTime) {
    let mine = &p.ui.screen.windows.saves;
    let gone = mine.filter == Filter::Deleted;
    let new = mine.edit == Some(Edit::New);
    let save = if gone { None } else { chosen(g, mine) };
    let deleted = if gone { chosen_gone(g, mine) } else { None };
    if save.is_none() && deleted.is_none() && !new {
        return;
    }
    let loads = only_loads(g);
    let buttons = if new {
        vec![]
    } else if deleted.is_some() {
        vec![
            Knob::new(Id::Button(Button::Other(BACK)), "Bring back")
                .key("Enter")
                .main(),
        ]
    } else {
        let Some(save) = save else { return };
        let mut all = vec![
            Knob::new(Id::Button(Button::Other(LOAD)), "Load")
                .key("Enter")
                .main()
                .off(no_load(save)),
        ];
        if !loads {
            all.push(
                Knob::new(Id::Button(Button::Other(OVER)), "Save over it")
                    .key("O")
                    .off(no_over(g, save)),
            );
            all.push(
                Knob::new(Id::Button(Button::Other(RENAME)), "Rename")
                    .sign(Sign::Quill)
                    .key("F2")
                    .off(no_rename(save)),
            );
            all.push(
                Knob::new(Id::Button(Button::Other(DELETE)), "Delete")
                    .sign(Sign::Trash)
                    .key("Del")
                    .off(no_delete(save)),
            );
        }
        all
    };
    // Low windows get low buttons.
    let size = if h < 460. { Size::Small } else { Size::Middle };
    let buttons: Vec<_> = buttons.into_iter().map(|b| b.size(size)).collect();
    let mut lines = 1;
    let mut end = 0.;
    for b in &buttons {
        let long = p.button_wide(b);
        if end > 0. && end + long > w {
            (lines, end) = (lines + 1, 0.);
        }
        end += long + 8.;
    }
    let low = size.high();
    let under = if buttons.is_empty() {
        0.
    } else {
        lines as f32 * (low + 8.)
    };
    let foot = y + h - under + 8.;
    // Words below the picture: name, place, goal.
    let words = if new || save.is_some_and(|s| s.damaged.is_none()) {
        140.
    } else {
        110.
    };
    let shot = (w * 0.625).min(h - under - words);
    let mut at = y;
    if shot >= 60. {
        // The whole width where it can, cut at top and bottom a little.
        let wide = (shot * 2.).min(w);
        let r = [x, at, wide, shot];
        p.around(r, 0., 1., NIGHT);
        p.around(r, 1., 1., RIM);
        picture(p, r, save.filter(|_| !new), new.then_some(g));
        at += shot + 10.;
    }
    let room = foot - 8. - at;
    if new {
        let c = &g.campaign;
        p.say([x, at, w, 36.], "New save", title(30., IVORY));
        p.say([x, at + 38., w, 24.], c.title(), plain(18., LABEL));
    } else if let Some(n) = deleted {
        let d = &g.desk.slots.deleted[n];
        p.say([x, at, w, 36.], &d.title, title(30., IVORY));
        let line = format!("Deleted {}", d.date(now));
        p.say([x, at + 38., w, 24.], &line, plain(18., LABEL));
    } else if let Some(save) = save {
        facts(p, [x, at, w, room], save, now);
    }
    let (mut bx, mut by) = (x, foot);
    for b in buttons {
        let long = p.button_wide(&b);
        if bx > x && bx + long > x + w {
            (bx, by) = (x, by + low + 8.);
        }
        bx = p.button([bx, by], b) + 8.;
    }
}
/// Name with the faces, place and date, and the goal of that time.
fn facts(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, s: &Save, now: SystemTime) {
    // Very large letters leave a line or two: the name, then place and date.
    if h < 70. {
        p.say([x, y, w, 22.], &s.title(), strong(18., IVORY));
        if h >= 42. {
            let (line, ink) = match s.damaged {
                Some(_) => ("Damaged. Cannot be loaded.".to_owned(), strong(16., RED)),
                None => (when(s, now).join(", "), plain(16., LABEL)),
            };
            p.say([x, y + 22., w, 20.], &line, ink);
        }
        return;
    }
    let faces = s.facts.party.len().min(6);
    let face = 40.;
    let beside = faces as f32 * (face + 6.);
    let room = if w - beside > 220. { w - beside } else { w };
    let name = s.title();
    p.say([x, y, room, 40.], &name, title(30., IVORY));
    let mut at = y + 44.;
    if faces > 0 && (room < w || at + face <= y + h) {
        let (mut fx, fy) = if room < w {
            (x + w - beside + 6. + face / 2., y + face / 2.)
        } else {
            (x + face / 2., at + face / 2.)
        };
        for (i, &who) in s.facts.party.iter().take(faces).enumerate() {
            let id = Id::Row(List::Saves, FACE + (s.slot * 10 + i) as u32);
            p.face([fx, fy], face, id, who, false, None);
            fx += face + 6.;
        }
        if room >= w {
            at += face + 6.;
        }
    }
    if at + 24. > y + h {
        return;
    }
    let mut end = x;
    for (i, part) in when(s, now).iter().enumerate() {
        if i > 0 {
            p.c.stud(Stud::Hollow, [end + 9., at + 8., 8., 8.]);
            end += 26.;
        }
        if x + w - end > 1. {
            end = p.say([end, at, x + w - end, 24.], part, plain(18., LABEL));
        }
    }
    at += 28.;
    if let Some(why) = &s.damaged {
        p.say(
            [x, at, w, 24.],
            "Damaged. Cannot be loaded.",
            strong(18., RED),
        );
        let most = ((y + h - at - 28.) / 21.) as usize;
        p.lines([x, at + 28., w], why, most.min(3), lean(16., LABEL));
        return;
    }
    // Who saved it shows in the list. A save made in a fight says where in it.
    if let Some(t) = turn(s)
        && at + 22. <= y + h
    {
        let turn = format!("{t}.");
        p.say([x, at, w, 22.], &turn, plain(16., LABEL));
        at += 28.;
    }
    if at + 24. > y + h {
        return;
    }
    p.hair_line(x, at - 3., w);
    at += 4.;
    let money = format!("{} {}", s.facts.wealth, s.facts.currency);
    let long = p.wide(&money, strong(16., IVORY));
    p.say(
        [x + w - long, at, long + 1., 22.],
        &money,
        strong(16., IVORY),
    );
    if s.facts.goal.is_empty() {
        return;
    }
    let end = p.say([x, at, 56., 22.], "Goal", strong(16., LABEL));
    let left = end.max(x + 44.) + 6.;
    let width = x + w - long - 16. - left;
    let most = (((y + h - at) / 21.) as usize).clamp(1, 3);
    p.lines([left, at, width], s.facts.goal, most, plain(16., IVORY));
}
