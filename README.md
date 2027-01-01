![Explode Studio](docs/images/cover.png)

# Explode Studio

A [SolidCraft](https://solidcraft.io) plugin that works out how your design goes together. It takes the design apart in build order, lets you step through it, and writes an interactive assembly guide as a single web page. Your design's own placements never change.

![A pump coming apart and going back together](docs/images/explode.gif)

## Use

Press **Explode Studio** in the Plugins group. Nothing moves until you say so, and every button acts on the parts you picked, in the model or in the list.

Only parts can move. If the design is loose bodies, the panel says so first: press **Bodies to parts** on the **More** tab.

**Explode**

With nothing picked, **Explode** moves every part clear of the others. With a part picked, only that one moves. Choose the direction and the spacing first or afterwards.

**Move**

- Press an arrow such as **+Z**. Press it again to go further, or another one to turn a corner. Each part keeps its whole path.
- Or turn **Place by hand** on, drag the part with SolidCraft's own **Move/Copy**, and turn it off again. The plugin works out the path, checking the real shapes for walls in the way, and puts the design's own part back. Turn it on before you drag: any other Move/Copy is a real change to the design, and stays.
- **Undo move** takes back the last leg. **Keep still** grounds a part.

**Reset**

Picked parts go home and forget their moves. With nothing picked, all of them do. Groups, joins and your text stay.

**Play**

What comes off first is at the top of the list, with its path. ● is out, ▶ is next, ○ is waiting. **◀** and **▶** step through it.

**Play in browser** plays it smoothly, with a timeline you can drag. Open `Explode Studio player.html` from your guides folder once and leave it open beside SolidCraft: each press plays your latest moves there. SolidCraft doesn't let a plugin play motion in its own view.

**Group**

**Group** makes the picked parts move as one. **Open / Back** opens the group, where it has its own order, direction and moves, and leaves it again.

Double-click a step to write its heading and instructions. The **Help** tab explains everything with examples.

![The panel beside a case taken apart by hand](docs/images/panel.png)

## The guide

![One step of the guide](docs/images/guide-step.png)

One HTML file, with the 3D model inside it. It needs no internet connection and no server.

- **Build it** goes through the steps one at a time. **Take it apart** plays the moves one at a time, with a timeline to drag, or all together.
- Parts follow the paths you gave them, corners included. A group gets its own steps before it goes on.
- Click a step or a part to see only that, or hide parts to see behind them.
- **Names** labels the parts.
- **Print or save PDF** makes a parts list and a picture of every step.
- It works on phones and follows light and dark mode.

![Taken apart, with names](docs/images/guide-apart.png)

To put a guide in a web page:

```html
<iframe src="my-design-guide.html?embed" style="width:100%;height:600px;border:0"></iframe>
```

| Add to the address | What it does |
|---|---|
| `?embed` | Leaves out the title |
| `?theme=light` or `?theme=dark` | Fixes the colors instead of following the reader's system |
| `#step=5` | Opens at step 5 |

## Videos

**Make video** on the More tab writes a page that [Help Video Studio](https://github.com/ubergeekseven/help-video-studio-releases/releases) 0.15.0 or later films step by step. Choose whether it shows the design being built or taken apart, then press **From a 3D guide…** there and pick the file. Each step's heading becomes its caption, and its instructions are what a voice can say.

Other programs can draw the guide's steps too, through `window.hvsScene` in the page.

## Assistants

SolidCraft's assistant, and any other that connects to SolidCraft, can do everything the buttons do. It starts with `open`, reads the steps with `describe`, and names parts as `{"parts": ["Lid"]}`. Ask it for something like "take the case apart lid first, write the instructions for each step, and make the video".

## Folder

SolidCraft asks which folder guides go in when you install the plugin. The plugin can write there and nowhere else, and can't read from it.

## Install

Download `explode-studio.zip` from the [latest release](https://github.com/ubergeekseven/explode-studio/releases/latest), then install it from **Preferences > Plugins** in SolidCraft 0.79 or later.

## How the order is found

- Parts are sorted by their center of mass, along the direction most of the hardware points.
- SolidCraft's own screws, nuts and bearings go beside the part their joint seats them on, on the side their head or outer face points.
- A small part sunk flush in a face, like a heat-set insert, comes out of that face.
- Parts that only brush past each other, like meshing gears, move together.
- Each step then moves just far enough to clear everything in line with it.

## Limits

- The automatic layout uses one direction at a time. Move a part yourself to send it another way.
- SolidCraft's saved exploded views keep only where each part ends up, so a path with corners is a straight line in drawings. The HTML guide keeps the corners.
- Turning a part is ignored: exploded views only slide parts.
- Groups can't hold other groups.
- The position in SolidCraft is set with buttons and a number, not a slider: SolidCraft 0.79 doesn't run a plugin panel that has one. The HTML guide has a slider.
- The Help tab's lines are wrapped for the panel's usual width, because SolidCraft scrolls tables but not wrapped text.
- Each move is an Undo step.
- About 200 different components at most, because SolidCraft limits a plugin to 256 calls a run.

## Build

`./build.sh` tests the ordering on a real pump with 54 parts, builds the component and writes `dist/explode-studio.zip`. It needs Rust with the `wasm32-unknown-unknown` target, and `wasm-tools` or `jco`.

| File | What it holds |
|---|---|
| `src/order.rs` | Finds the order and distances. No SolidCraft calls, so it runs in plain tests |
| `src/panel.rs` | The panel's buttons and everything that talks to SolidCraft |
| `src/guide.rs`, `src/viewer.html` | The HTML guide |
| `plugin.json` | The manifest and the panel's layout |
| `help.txt` | The Help tab's text |

To release, set the same version in `plugin.json`, `Cargo.toml` and `solidcraft-workshop.json`, then push a tag such as `v0.2.0`. GitHub builds the zip and publishes the release.

## License

[MIT](LICENSE). `wit/plugin.wit` comes from SolidCraft, under MIT or Apache 2.0.
