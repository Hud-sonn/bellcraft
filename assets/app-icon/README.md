# BellCraft app icon

The owner's black-and-white portrait, cropped square and shown as a rounded tile.

## Palette

Stable builds use the grayscale photograph directly. Nightly builds multiply every colour channel
by BellCraft's deep green (`#019668`) at 35% strength, leaving alpha unchanged: 65% of the original
channel plus 35% of the channel multiplied by the tint. This keeps the two builds distinguishable
at 16 px without a badge, crescent or letter.

| Colour | Hex | Used for |
|---|---|---|
| Ink | `#0b0b0c` | darkest portrait tones |
| Paper | `#efe9dc` | lightest portrait tones |
| Deep green (Nightly tint) | `#019668` | Nightly colour channels at 35% |

## Geometry

A 512-unit tile (`viewBox="0 0 512 512"`), rounded square with `rx=112`, no border. The macOS
renders pad the rounded tile onto Apple's 824/1024 icon grid; Windows and Linux use the rounded tile
edge to edge, like the other Crafting Apps.

## Provenance

The owner's original black-and-white photographic portrait, supplied for BellCraft. It was cropped
to the square `(135, 300, 575, 740)` of the `607x1080` source and resampled with Lanczos to
1024x1024. The uncropped source is not kept in this repo. License: see `LICENSE.txt`.

## Files

- `bellcraft-master.png`: the 1024x1024 full-bleed grayscale crop with square corners; canonical
  input for `cargo xtask icon`.
- `bellcraft.svg`: self-contained 512-unit wrapper around the 1024 px rounded render, canonical for
  packagers. It carries both `href` and `xlink:href` so older SVG renderers load it.
- `bellcraft-small.svg`: the same wrapper around the 512 px render.
- `bellcraft-<size>.png` (16–1024): rounded renders on the macOS grid; `packaging/macos/package.sh`
  builds the `.icns` from them.
- `bellcraft.ico`: Windows icon with PNG frames at 16, 20, 24, 32, 40, 48, 64, 128 and 256 px,
  embedded in the `.exe` by `apps/bellcraft/build.rs`.
- `hicolor/<size>/apps/ai.storyteller.bellcraft.png` (16–512) and `hicolor/scalable/...svg`:
  Linux icon theme; the 256 px one is also the runtime window icon off macOS. The scalable slot is
  a self-contained wrapper around the 512 px render.

## Regenerate

Replace `bellcraft-master.png` with a square full-bleed 1024x1024 image, then run `cargo xtask
icon`. The task uses the workspace `image` crate and needs no external renderer; it writes the SVG
wrappers, PNGs, `.ico` and hicolor tree.

## Nightly icons

The Nightly build ships the same portrait with the deep green tint above. Nothing is upscaled:
`bellcraft-1024.png` is the only input, each frame is a premultiplied area average of it, and only
the colour channels change; alpha is untouched.

- `bellcraft-nightly.png`: the 512 px frame the Linux packages use.
- `bellcraft-nightly-<size>.png` (16–1024): the frames; `packaging/macos/nightly.sh` copies the
  committed `bellcraft-nightly.icns` into the bundle instead of building one on the runner.
- `bellcraft-nightly.ico`: 32bpp DIB frames for 16, 32, 48, 64 and 128 px and a PNG frame for 256;
  embedded in the Nightly `.exe` by `apps/bellcraft/build.rs`.
- `bellcraft-nightly.icns`: PNG slots for 16–1024, including the @2x ones.
- `nightly-provenance.json`: the source commit, input and output hashes, the tint, the method and
  the generator's own hash.

Regenerate the stable icons first, then run `python3 packaging/nightly-icons.py` (no image tool
needed); `--check` reports whether the committed files still match. When the input, generator or
outputs change, refresh `nightly-provenance.json` too. `packaging/nightly-icon-tests.py` checks the
containers, PNG CRCs, hashes and provenance record.
