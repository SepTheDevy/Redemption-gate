# Working on vtm

- Keep game files, saves, generated textures, local paths and downloaded SDKs out of Git. Test with a separate copy of the game.
- The launcher lives in `crates/vtm`, simulation and UI in `vtm-game`, graphics in `vtm-render` and the texture tool in `vtm-hd`.
- Run `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` and `cargo test --locked --workspace --lib --bins`. These checks need no game data.
- Keep the **Highlights** and **Install** headings in README.md. They supply the GitHub draft. Keep local packaging and CI on the same `tools/package.py` command.

## Before publishing

1. Check the draft points to the intended commit. Download all twelve files. Verify each checksum, start each build, load a level, check sound and video, and save and reload a new slot.
2. Review the dependency notices. Check that each `-source.tar.gz` holds the repository, `vendor/` and the OpenAL Soft, FFmpeg and Temurin source archives in `third-party/`. Check NVIDIA attribution and redistribution terms and the Microsoft runtime terms.
3. Test the downloaded Mac archive on Apple Silicon. The workflow has no Developer ID signing or notarization step.
4. Leave the release in draft until a maintainer approves publication.

## Launch the project site

Preview with `python3 -m http.server 8000 --bind 127.0.0.1 --directory site` and open http://127.0.0.1:8000/.

The **Deploy GitHub Pages** workflow publishes `site/` from `redemption-gate` to https://septhedevy.github.io/Redemption-gate/. A push has not started it by itself on this fork, so run it from the **Actions** tab after changing `site/`. Upload `site/media/social.jpg` under **Settings → Social preview**.

The website is one page, `site/index.html`, with a section for each entry of the bar. There is no build step, but run `python tools/site_version.py` after changing a script or `app.css`, so that browsers fetch the new file. Scripts are in `site/js/`, styles in `site/css/app.css`, films and stills of the game in `site/scenes/` and `site/fight/`, and the stone, silver and roses in `site/art/`. `roadmap.html`, `vision.html` and `bugs.html` only send old links to the new places.

The roadmap is drawn from `site/roadmap.js`. When work starts, ships or is dropped, move its entry, add an update line and set `updated`. On a release, set `version` too, because the download and the bug report form read it. Describe only what is true of the released build, and keep private names and local paths out.

The fight in **Play a turn** follows the mod's dice rules, in `site/js/rules.js`. Change it when those rules change.

The forms under **Report** open the issue forms in `.github/ISSUE_TEMPLATE/`. Each form field's `name` must match a field `id` there. The headings in `site/art/h/` are artwork traced from the game's lettering and are listed in `site/js/words.js`. A roadmap title without artwork shows as plain text.

Check a change at 1280×640, 1920×950 and 390×844, with reduced motion, and with WebGL switched off. On a desktop the page itself never scrolls.
