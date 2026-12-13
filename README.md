# Rise

Build a coastal settlement into a modern nation in this real-time strategy game for the browser. Scout beyond the city walls, choose how to spend a limited treasury and decide when to defend a crossing or race for the next age.

[Play the published release](https://casonadams.github.io/rise/) · [Player guide](docs/guide.md) · [Controls](docs/guide.md#controls) · [Run this version locally](#run-this-version-locally)

![A Roman settlement, staffed farms and the opening orders in an Ancient Age skirmish](docs/screenshots/roma.webp)

## Your first game

Choose **Learn to play** to start **First Harvest**. Press **Space** to pause while you give orders. You start with three staffed Farms, a working Timber Camp and a Library.

1. Press **C** and train a **Citizen** so your farmers can stay on the job. Press **Q** to send out a scout.
2. Press **L** for your Library. Research **Science** and **Civic**. Science lowers research costs. Civic lets you found another city.
3. Press **.** for an idle citizen. Choose **Build → City** and use **Next site** to compare locations. Click the ground to build at least six tiles from your capital.
4. Advance to the **Classical Age** at the Library. Place a **Granary** near your capital where the preview shows three staffed Farms. If a job is empty, press **Tab** and click the gold **+** to call the nearest idle citizen.
5. Check **Goals** for the chapter objectives and medal times. Open **Menu → How to play** for help during play.

## Choose a game

| Mode | What to try |
| --- | --- |
| **Free Play** | Build through all eight ages without opponents or a time limit. Choose a landscape, starting age and map number. Track optional goals and review your progress as you go. |
| **The Amber Sea** | Eight campaign chapters take you from the first harvest through island trade, a contested bridge, a defensive stand and a six-nation final. |
| **Crown of Tides** | Govern 13 provinces across 12 seasons. Fortify a border, negotiate a truce or lead an expedition into a real-time battle. |
| **Solo skirmish** | Pick one of six nations. Set the landscape, map number, era, rivals, teams, difficulty and victory rules in **Match settings**. Choose a numbered capital and **Start here** to switch positions. |
| **Online** | Choose **Host Online** and share the six-character room code. Friends choose **Join Online**. Add AI seats and start when everyone is ready. All players need the same build. |

Select units with a click or a box. Right-click to work, move or attack. Use **WASD** or the arrows to pan, the wheel to zoom and **G** for the strategic map. On touchscreens, tap to select, hold to order and pinch to zoom.

![The territorial map and seasonal decisions in Crown of Tides](docs/screenshots/crown.webp)

A Standard match can end through conquest, land control, science or wonders. Choose **Goals → Track** for a suggested next step as you play. Each age brings different architecture, research choices and upgraded units. After the match, compare nations on the history graph and choose **View in replay** to inspect a recorded turn.

## Run this version locally

The published release may lag behind this checkout. Install [mise](https://mise.jdx.dev/), Rust with the `wasm32-unknown-unknown` target, a WebAssembly-capable Clang, LLVM and Python 3. From the repository root, run

```sh
rustup target add wasm32-unknown-unknown
mise install
mise run serve
```

Open [the local build](http://127.0.0.1:4173/rise/). Saves, preferences, medals and the last available replay live in this browser profile for this site. A different address or port uses separate storage. Earlier prototype save and replay formats are incompatible with this version.

### Play on another computer

Run `mise run portable` to create `dist/Rise-local.zip` with the browser game, local launcher and guide. Extract the whole archive. With Python 3 installed, open **Play Rise.command** on macOS, **Play Rise.cmd** on Windows or run `python3 play.py` in the extracted Rise folder. Keep the terminal open while playing. Solo play works offline. Saves stay in your browser profile.

## Development

- `mise run rust` checks formatting, Clippy, complexity and workspace tests.
- `mise run test-canvas` runs JavaScript control tests, Wasm lockstep checks and browser rendering tests. It needs Node.js and a browser with a matching ChromeDriver or GeckoDriver.
- `mise run web` packages the web build in `dist/Rise`. Run `mise run all` for the complete set.

The [simulation](crates/rise-core) uses deterministic fixed-point rules. [Networking](crates/rise-net) coordinates peers in lockstep. [Rendering](crates/rise-render) projects the world onto an isometric Canvas2D scene. The [app](app) owns input, menus and runtime state. See the [art catalog](assets/art/README.md) for original illustrations and generation briefs.
