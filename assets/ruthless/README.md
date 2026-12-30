# Ruthless.com artwork

The theme includes 50 PNGs decoded from Ruthless.com, two packed interface sheets and five enlarged illustrations. The repository contains everything needed to build the theme. See [Third-party material](../../THIRD_PARTY.md) for licensing information.

| Directory | Original art | Use |
| --- | --- | --- |
| `ui/` | `Shell bkgd` | Console texture |
| [`ui/Shell main logo.png`](ui/Shell%20main%20logo.png) | Original 731 × 196 title artwork | Shared Ruthless.com logo in the full window |
| `ui/Controls.png` | Dialogue keys, checkboxes, corner pieces and the submit orders icon | Console, settings and pinned timer |
| `ui/Shell controls.png` | Scenario slot, executive setup arrows and corporation medallions | Menu and corporation picker |
| `ui/` | `end of game illustration`, illustrations `13&14&30`, 37 and 40 | Clockwork, Techno, Fire and Organic mastheads |
| `ui/` | Illustrations 41, 38, 7 and 8 | Medieval, Industry, Evil and Start-up mastheads |
| `ui/` | Eight `mfd` images and eight `por` images | Corporation banners and portraits |
| `city/` | Eight `blg` sheets and eight `sq line 100%` tiles | Headquarters, satellite offices and single-colour parcels |
| `city/` | Three `Anim Build Depart` sheets | Scaffolding and welding sparks around the office being upgraded |
| `news/ai-6x/` | Illustrations 39, 33 and 22 | Break ready, on break and break over |
| `news/ai-6x/` | Illustrations 27 and 15 | Interrupted work and interrupted break |
| `audio/` | 17 stings, a button click and three clock sounds | [Cue mapping and optional conversion](audio/README.md) |

The [eight mastheads](../../docs/ruthless-mastheads.png) share one cached title texture. At the default window size the 731 × 196 original draws at about 480 × 129 pixels on a 2× Retina screen. It needs no enlargement. The [theme renderer](../../src/ruthless/mod.rs) keeps the aspect ratio, uses mipmaps to smooth the small lettering and fades the circuit board into each corporation’s illustration. Below 160 points of available masthead width, the illustration fills the space on its own.

The five 229 × 182 originals in `news/` are kept for reference. The [news panel](../../src/ruthless/display.rs) embeds only the 1374 × 1092 AI enlargements. Each keeps the original framing and transparency mask. The full and pinned timers share the active texture and release the previous one when its transition finishes. All other artwork uses its native resolution.

## Controls

The recessed **Pin HUD** and **Settings** slots follow the [scenario menu](https://www.myabandonware.com/media/screenshots/t/tom-clancy-s-ruthless-com-lat/tom-clancy-s-ruthless-com_5.jpg). The arrow buttons and portraits draw on [Executive Setup](https://www.myabandonware.com/media/screenshots/t/tom-clancy-s-ruthless-com-lat/tom-clancy-s-ruthless-com_6.jpg). The corner circuits, circular emblems and striped buttons appear together in [Corporation Setup](https://www.myabandonware.com/media/screenshots/t/tom-clancy-s-ruthless-com-lat/tom-clancy-s-ruthless-com_7.jpg).

![Previous and updated Start, break, Interrupt and Stop controls in the full and pinned windows](../../docs/ruthless-controls.png)

The [button renderer](../../src/ruthless/controls.rs) uses the four rows of `Btn dialog inside (1,4)` for resting, highlighted, pressed and disabled keys. Each key keeps its end caps and repeats the middle rows vertically so the stripes stay evenly spaced on taller buttons. Light and dark versions of the texture preserve the timer's label contrast. Text stays live for zoom and custom durations. The condensed face uses DIN Condensed Bold when available, with a system font fallback.

The [offline packer](../../examples/prepare_ruthless_ui.rs) also takes the four blue `Dialog` corners, `Check boxes(1,2)` and `icon lay submit orders (1,5)`. The second sheet holds `Shell scenario sm slot`, `Shell exec setup arrow (1,4)` and the `Btn head` medallions in corporation order. Start-up uses `Dialog Face Brown`.

The application loads the sheets through the existing artwork cache. The 256 × 256 control sheet uses 256 KiB of RGBA pixels. The 256 × 170 shell sheet adds 170 KiB when the full window opens. A button state change selects another part of the same texture and schedules no animation. To regenerate both files from the decoded PNGs, run this from the project root.

```sh
cargo run --locked --example prepare_ruthless_ui -- /path/to/decoded-pngs
```

## Board geometry

The Windows game shows both [solid parcels](https://www.myabandonware.com/media/screenshots/t/tom-clancy-s-ruthless-com-lat/tom-clancy-s-ruthless-com_3.jpg) and [patterned parcels](https://www.myabandonware.com/media/screenshots/t/tom-clancy-s-ruthless-com-lat/tom-clancy-s-ruthless-com_10.jpg). Comparing the decoded sprites with the screenshots gave a 30-pixel horizontal step for every 22-pixel rise. The top left of each 62 × 90 building frame sits 30 pixels left and 66 pixels above the centre of its 60 × 44 tile. The sprite and tile scale together. The headquarters is intentionally larger than the two satellite offices.

The renderer uses nearest-neighbour magnification. [The city renderer](../../src/ruthless/city.rs) draws the skyline, water, lights, platforms and bridges. The portrait pairings and selection of news scenes are specific to this theme.

The city plays the 10 opening frames, 15 welding frames and 10 closing frames once on the existing 100 ms tick. The office changes at 1.75 seconds, halfway through welding. Each 62 × 92 construction frame extends one pixel above and below the building frame. Only the active sheet is loaded.

No redistribution licence is included with the game materials.
