# Rise

[Play Rise in your browser](https://casonadams.github.io/rise/)

Rise is a real-time strategy game. Start with a town, send your scout into the fog, and build an army to capture rival cities.

- **Solo:** Choose a nation and select **Play Solo Skirmish**. Scout the map, select your Library to research Civic and one other technology, then research the Classical Age. To establish a second city and extend your borders, select a Citizen and choose **Build → City**.
- **Multiplayer:** Select **Host Online** and share the six-character room code. Friends can enter it under **Join Room Code** and select **Join**.
- **Controls:** Click to select, or drag to select a group. Right-click to move, work, or attack. Pan with WASD and zoom with the mouse wheel.
- **Command deck:** Select a Citizen to build, a Library to research, or a production building to train units. Press **C** for a city, **L** for a Library, **'** for a Scout, **,** for the next military unit, or **.** for the next idle Citizen. Drag-selecting a mix of units selects only military units if any are in the box.
- **Commerce Cap:** The resource strip shows your stockpile and how much you earned over the last 30 game seconds. Each resource except Knowledge has its own income limit; excess production does not add to your stockpile. Research **Commerce** at the Library to raise the limits, or reassign workers to a resource with room to grow.
- **Classical military:** Research **Military 1** and reach the **Classical Age** to build a **Stable** for cavalry. At **Military 2**, a **Siege Factory** trains siege engines and Supply Wagons. The Barracks still trains scouts and infantry.
- **Control groups:** Select units and press **Ctrl+0–9** (or **Cmd+0–9** on Mac) to save them. Press the number to recall, and again to center the camera. If your browser reserves those shortcuts, use **Set Group** and the group buttons.
- **Combat:** Select military units and choose **Attack** (or **Shift+A**). Click an enemy to focus fire, or click terrain or the minimap to advance in formation and fight enemies along the way. Right-click terrain for ordinary movement.
- **Garrisons:** Select Citizens, choose **Garrison**, then click one of your intact City Centers. Workers stop gathering while inside but still count toward population. Select the city and choose **Ungarrison** to send them back to their previous work. A breached city ejects its workers.
- **City sieges:** Reduce a City Center to zero health, then bring infantry and outnumber nearby defenders to occupy it. An occupied city supplies neither side and doesn't project borders. Hold it for two minutes to assimilate it. Hold a rival capital for three minutes to defeat that rival and annex their remaining cities; retaking the capital stops the countdown.
- **AI counterattacks:** A rival that loses its capital recalls its army and prioritizes infantry reinforcements. If the capital has already assimilated, the rival must breach it again before retaking it.
- **Border defense:** Select a Citizen and choose **Build → Watchtower** inside your territory. Completed towers fire on nearby enemy troops.
- **Allegiance:** Select a completed Watchtower to permanently enable attrition in your borders. Until research completes, borders deal no attrition damage. Once active, exposed invaders lose 6 HP every two seconds; nearby friendly Supply Wagons prevent it. Red rings show exposure, and teal rings show supply protection.

To run locally with [mise](https://mise.jdx.dev/), Rust, and a WebAssembly-capable Clang, run `mise install` and `mise run serve`, then open <http://127.0.0.1:4173/rise/>.
