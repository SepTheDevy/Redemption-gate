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

After the repository is public, select **Settings → Pages → Source → GitHub Actions**. Run **Deploy GitHub Pages** on `main`. Later changes to `site/` deploy automatically. The job skips private repositories.

Verify https://vampire-the-masquerade.github.io/VTM-Redemption/ before adding it to **About → Website** and the README. Upload `site/media/vtm-redemption.png` under **Settings → Social preview**. Update the README status when the first release ships.
