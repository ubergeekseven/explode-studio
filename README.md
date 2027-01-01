![Explode Studio](docs/images/cover.png)

# Explode Studio

A [SolidCraft](https://solidcraft.io) plugin that works out how your design goes together. It takes the design apart in build order, lets you step through it, and writes an interactive assembly guide as a single web page. Your design's own placements never change.

![A pump coming apart and going back together](docs/images/explode.gif)

## Use

1. Press **Explode Studio** on the Assemble tab. The panel opens with the whole design taken apart.
2. To take one assembly apart, pick it and press **Use selection** on the **Setup** tab.
3. Move it with **Together**, **◀**, **▶** and **Apart**, or type a number in **Apart %**. With **One step at a time** on, each press of ◀ puts on the next part, and ▶ takes the last one off.
4. Fix the order if you need to. Click steps in the table to pick them, and click again to let go. Then press **Earlier**, **Later**, **Join** or **Split**.
5. Double-click a step to write its heading and instructions.
6. On the **Save** tab, press **Save exploded view** to keep the arrangement for drawings and animations, or **Make HTML guide** to write the web page.

The **Help** tab explains every button, with an example for each.

![The panel beside a pump taken apart](docs/images/panel.png)

After changing the design, press **Auto order** to measure it again. It also resets the order. The text you wrote stays with its parts.

**Bodies to parts** is for a component that is several loose bodies. An exploded view can only move parts, so this makes each body a part of its own. One Undo puts them back.

## The guide

![One step of the guide](docs/images/guide-step.png)

One HTML file, with the 3D model inside it. It needs no internet connection and no server.

- **Build it** goes through the steps one at a time. **Take it apart** has a slider from together to apart.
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

- It moves along one direction at a time. A screw from the side moves with the others along that direction.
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
