//! Image quality is a child transaction of Advanced. Sliders edit a local
//! draft so dragging through expensive render sizes doesn't rebuild the GPU.
use super::{PaneId, Ui, detail, host::UiHost, screens::set_text};
use vtm_formats::{config::ImageQuality, nui};

#[derive(Default, Clone, Copy)]
pub(super) struct Draft {
    quality: ImageQuality,
    aa: u32,
    dlss: u32,
    rt: u32,
}

struct Row {
    bar: &'static str,
    caption: &'static str,
    labels: &'static [&'static str],
    hint: &'static str,
}

const ROWS: &[Row] = &[
    Row {
        bar: "output",
        caption: "Output resolution",
        labels: &["Game", "Native"],
        hint: "Native uses the available window pixels.",
    },
    Row {
        bar: "aspect",
        caption: "Aspect ratio",
        labels: &["Game", "Classic 4:3"],
        hint: "Classic keeps the original proportions with black bars.",
    },
    Row {
        bar: "ssaa",
        caption: "Supersampling",
        labels: &["Off", "2x", "4x"],
        hint: "The Enhancements and DLSS keys compare settings in play.",
    },
    Row {
        bar: "aa",
        caption: "Multisampling",
        labels: &["Off", "2x", "4x", "8x"],
        hint: "Used when supersampling, DLSS and ray tracing are off.",
    },
    Row {
        bar: "af",
        caption: "Anisotropic filtering",
        labels: &["Auto", "Off", "2x", "4x", "8x", "16x"],
        hint: "Auto follows multisampling. Higher levels sharpen angled surfaces.",
    },
    Row {
        bar: "sharp",
        caption: "Adaptive sharpening",
        labels: &[
            "Off", "10%", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%",
        ],
        hint: "Adds local contrast to the world before the interface is drawn.",
    },
    Row {
        bar: "lightmaps",
        caption: "Baked lighting",
        labels: &["Original", "Deband", "Deband + 2x", "Deband + 4x"],
        hint: "Smooths lighting gradients. Larger maps use more memory.",
    },
    Row {
        bar: "hd",
        caption: "HD textures",
        labels: &["Off", "On"],
        hint: "Use replacement textures from the HD folder.",
    },
    Row {
        bar: "dlssmodes",
        caption: "DLSS modes",
        labels: &["Auto", "All sizes"],
        hint: "All sizes unlocks upscaling. Low resolutions may look soft.",
    },
    Row {
        bar: "dlss",
        caption: "NVIDIA DLSS",
        labels: &["Off", "DLAA", "Quality", "Balanced", "Performance"],
        hint: "The DLSS key toggles it in play. DLAA uses full resolution.",
    },
    Row {
        bar: "rt",
        caption: "Ray tracing",
        labels: &["Off", "Shadows", "Lights", "High", "Ultra"],
        hint: "Ultra adds softer shadows and mirror reflections.",
    },
];

pub(super) fn element(layout: &nui::Layout, name: &str) -> Option<nui::Element> {
    layout
        .elements
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name.as_bytes()))
        .cloned()
}

pub(super) fn label(
    template: &nui::Element,
    name: &str,
    x: i32,
    y: i32,
    width: i32,
) -> nui::Element {
    let mut e = template.clone();
    e.name = name.as_bytes().to_vec();
    e.pos = (x, y);
    e.size = (width, 20);
    e.flags = 2;
    e.keys.push(nui::KeyUse {
        key: b"tbtextcolor".to_vec(),
        ignored: false,
    });
    e.text_color = if name.ends_with("name") || name.ends_with("title") {
        [105, 203, 255]
    } else {
        [191, 224, 255]
    };
    e.key = 0;
    e.hint = None;
    e.font = Some(b"morpheus15.nfd".to_vec());
    e.textbox_flags = super::text::TB_CENTRE;
    e
}

pub(super) fn add_button(layout: &mut nui::Layout) {
    let adv = layout.clone();
    add_page_button(
        layout,
        &adv,
        "opdaOKButton",
        ["opdaquality", "opdaqualityarrow", "qualitytitle"],
    );
}

/// A button to a further page beside the page's own: its hit area, its arrow and its text box. `adv` is the advanced
/// page, whose art the arrow has, and `ok` the button of `layout` to make the hit area from.
pub(super) fn add_page_button(
    layout: &mut nui::Layout,
    adv: &nui::Layout,
    ok: &str,
    [name, arrow_name, title]: [&str; 3],
) {
    let (Some(t), Some(button), Some(mut arrow)) = (
        element(adv, "opdaDetailString"),
        element(layout, ok),
        element(adv, "opdaDetailMore"),
    ) else {
        return;
    };
    arrow.name = arrow_name.as_bytes().to_vec();
    arrow.pos = (572, 27);
    arrow.key = 0;
    arrow.hint = None;
    layout.elements.extend([
        hit_area(&button, name, (442, 23), (130, 30)),
        arrow,
        label(&t, title, 442, 26, 130),
    ]);
    layout.engine_elements += 3;
}

/// A button without art, under a text box that shows its caption.
pub(super) fn hit_area(
    template: &nui::Element,
    name: &str,
    pos: (i32, i32),
    size: (i32, i32),
) -> nui::Element {
    let mut button = template.clone();
    button.name = name.as_bytes().to_vec();
    button.pos = pos;
    button.size = size;
    button.flags = 0;
    button.key = 0;
    button.bitmap = None;
    button.rollover = None;
    button.depressed = None;
    button.greyed = None;
    button.hint = None;
    button
}

fn unavailable(host: &impl UiHost, bar: &str) -> Option<&'static str> {
    match bar {
        "hd" if !host.hd_available() => Some("No HD pack"),
        "dlss" | "dlssmodes" if !host.dlss_available() => Some("Unavailable"),
        "rt" if !host.rt_available() => Some("Unavailable"),
        _ => None,
    }
}

/// Tile the empty portion of the driver panel over the old page's painted controls.
pub(super) fn clear_panel(l: &mut nui::Layout) {
    for y in (80..430).step_by(35) {
        for x in [43, 320] {
            l.engine_patches.push(nui::BackgroundPatch {
                src: (72, 365, 277, 35),
                dst: (x, y),
                key: None,
            });
        }
    }
}

/// Leave of the old page's elements only its OK and Cancel buttons, before those added after the first `original`.
pub(super) fn keep_added(l: &mut nui::Layout, original: usize) {
    let controls = l.elements.split_off(original);
    l.elements
        .retain(|e| matches!(e.name.as_slice(), b"opdaokbutton" | b"opdacancelbutton"));
    l.elements.extend(controls);
    l.engine_elements = 0;
}

/// Keep the original frame, title, action buttons and sliders.
pub(super) fn layout(mut l: nui::Layout, host: &impl UiHost) -> Option<nui::Layout> {
    let t = element(&l, "opdaDetailString")?;
    let original = l.elements.len();
    clear_panel(&mut l);
    l.elements.push(label(&t, "title", 70, 400, 500));
    l.elements.push(label(&t, "hint", 48, 85, 544));
    let rows = ROWS
        .iter()
        .filter(|row| row.bar != "lightmaps" || host.lightmaps_available());
    // Keep the original bottom row clear of the help line at both row counts.
    let spacing = 252 / (rows.clone().count() as i32 - 1);
    for (i, row) in rows.enumerate() {
        let y = 370 - i as i32 * spacing;
        l.elements
            .push(label(&t, &format!("{}name", row.bar), 52, y, 219));
        l.elements
            .push(label(&t, &format!("{}value", row.bar), 424, y, 161));
        if unavailable(host, row.bar).is_none() {
            let rect = (276, y, 133, 17);
            let steps = if row.bar == "dlss" && !host.dlss_upscaling() {
                1
            } else {
                row.labels.len() as i32 - 1
            };
            detail::add_row(
                &mut l,
                (row.bar, &format!("{}slider", row.bar)),
                rect,
                steps,
                detail::track_patches(rect, steps),
            );
        }
    }
    keep_added(&mut l, original);
    Some(l)
}

pub(super) fn load<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    ui.screens.draft = Draft {
        quality: ui.host.image_quality(),
        aa: ui.host.anti_alias(),
        dlss: ui.host.dlss(),
        rt: ui.host.ray_tracing(),
    };
    set_text(ui, p, "title", &[b"Image Quality".to_vec()]);
    for row in ROWS {
        set_text(
            ui,
            p,
            &format!("{}name", row.bar),
            &[row.caption.as_bytes().to_vec()],
        );
    }
    refresh(
        ui,
        p,
        "OK returns to Advanced. Confirm there to save changes.",
    );
}

fn refresh<H: UiHost>(ui: &mut Ui<H>, p: PaneId, hint: &str) {
    let d = ui.screens.draft;
    let q = d.quality;
    let values = [
        q.native.into(),
        q.classic_aspect.into(),
        q.supersampling,
        d.aa,
        q.filtering,
        q.sharpening,
        q.lightmaps,
        (!q.disable_hd).into(),
        q.all_dlss_modes.into(),
        d.dlss,
        d.rt,
    ];
    let output = ui.host.quality_output(q);
    let upscaling = q.all_dlss_modes
        || output.map_or_else(
            || ui.host.dlss_upscaling(),
            vtm_formats::config::dlss_upscaling,
        );
    update_dlss(ui.pane_mut_id(p), "dlss", upscaling);
    for (row, v) in ROWS.iter().zip(values) {
        let text = if let Some(reason) = unavailable(&ui.host, row.bar) {
            reason.to_owned()
        } else {
            let pane = ui.pane_mut_id(p);
            let Some(b) = pane.find(row.bar) else {
                continue;
            };
            let max = pane.elems[b].def.quanta;
            let v = (v as i32).clamp(0, max);
            pane.set_bar_range(b, 0, max);
            pane.set_bar_value(b, v);
            let mut s = row.labels[v as usize].to_owned();
            if row.bar == "output"
                && let Some((w, h)) = output
            {
                s = format!("{s} {w}x{h}");
            }
            if row.bar == "aa"
                && v > 0
                && (q.supersampling > 0
                    || d.dlss > 0 && ui.host.dlss_available()
                    || d.rt > 0 && ui.host.rt_available())
            {
                s.push_str(" (inactive)");
            }
            s
        };
        set_text(ui, p, &format!("{}value", row.bar), &[text.into_bytes()]);
    }
    set_text(ui, p, "hint", &[hint.as_bytes().to_vec()]);
}

pub(super) fn change<H: UiHost>(ui: &mut Ui<H>, p: PaneId, name: &str, v: u32) {
    let Some(row) = ROWS.iter().find(|r| r.bar == name) else {
        return;
    };
    let d = &mut ui.screens.draft;
    match name {
        "output" => d.quality.native = v != 0,
        "aspect" => d.quality.classic_aspect = v != 0,
        "ssaa" => {
            d.quality.supersampling = v;
            if v > 0 && ui.host.dlss_available() {
                d.dlss = 0;
            }
        }
        "aa" => d.aa = v,
        "af" => d.quality.filtering = v,
        "sharp" => d.quality.sharpening = v,
        "lightmaps" => d.quality.lightmaps = v,
        "hd" => d.quality.disable_hd = v == 0,
        "dlssmodes" => d.quality.all_dlss_modes = v != 0,
        "dlss" => {
            d.dlss = v;
            if v > 0 {
                d.quality.supersampling = 0;
            }
        }
        "rt" => d.rt = v,
        _ => return,
    }
    refresh(ui, p, row.hint);
}

/// Rebuild just the track on either open page, preserving all other
/// unsaved controls and the parent's original Cancel snapshot.
fn update_dlss(pane: &mut super::Pane, name: &str, upscaling: bool) {
    let Some(i) = pane.find(name) else { return };
    let bar = &mut pane.elems[i].def;
    let max = detail::dlss_quanta(upscaling);
    if bar.quanta == max {
        return;
    }
    let patches = |full: bool| {
        if name == detail::DLSS_BAR {
            detail::dlss_patches(full)
        } else {
            detail::track_patches(
                (bar.pos.0, bar.pos.1, bar.size.0, bar.size.1),
                detail::dlss_quanta(full),
            )
        }
    };
    let old = patches(!upscaling);
    pane.patches.retain(|p| !old.contains(p));
    pane.patches.extend(patches(upscaling));
    bar.quanta = max;
    pane.set_bar_range(i, 0, max);
}

pub(super) fn accept<H: UiHost>(ui: &mut Ui<H>) {
    let d = ui.screens.draft;
    if d.quality != ui.host.image_quality() {
        ui.host.set_image_quality(d.quality);
    }
    if d.aa != ui.host.anti_alias() {
        ui.host.set_anti_alias(d.aa);
    }
    if ui.host.dlss_available() && d.dlss != ui.host.dlss() {
        ui.host.set_dlss(d.dlss);
    }
    if ui.host.rt_available() && d.rt != ui.host.ray_tracing() {
        ui.host.set_ray_tracing(d.rt);
    }
    if let Some(id) = ui.find_open("optionsdisplayadv") {
        let upscaling = ui.host.dlss_upscaling();
        let pane = ui.pane_mut_id(id);
        update_dlss(pane, detail::DLSS_BAR, upscaling);
        for (bar, value) in [
            (detail::AA_BAR, d.aa),
            (detail::DLSS_BAR, d.dlss),
            (detail::RT_BAR, d.rt),
        ] {
            if let Some(b) = pane.find(bar) {
                pane.set_bar_value(b, (value as i32).min(pane.elems[b].def.quanta));
            }
        }
    }
}
