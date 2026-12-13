const KEYS = {
  KeyW: [0, 1], ArrowUp: [0, 1],
  KeyS: [0, -1], ArrowDown: [0, -1],
  KeyA: [1, 0], ArrowLeft: [1, 0],
  KeyD: [-1, 0], ArrowRight: [-1, 0],
};

const NUDGE_MS = 24;
const EDGE_PX = 12;
const EDGE_DELAY_MS = 120;

export function panKey(code) {
  return Object.hasOwn(KEYS, code);
}

function edge(at, extent) {
  if (at < 0 || at >= extent) return 0;
  if (at < EDGE_PX) return 1;
  return at >= extent - EDGE_PX ? -1 : 0;
}

export function mapPan(ctx, screen = window) {
  const held = new Set();
  let speed = 580;
  let edges = false;
  let start = 0;
  let side = [0, 0];
  let previous = 0;
  let frame = null;

  function update() {
    if (held.size || side[0] || side[1]) {
      if (frame === null) {
        previous = screen.performance.now();
        frame = screen.requestAnimationFrame(tick);
      }
    } else if (frame !== null) {
      screen.cancelAnimationFrame(frame);
      frame = null;
    }
  }

  function pan(x, y, elapsed) {
    const length = Math.hypot(x, y);
    if (length === 0 || elapsed <= 0) return;
    const distance = elapsed * speed / (1000 * length);
    ctx.emit("pan", { dx: x * distance, dy: y * distance });
  }

  function tick(time) {
    let x = 0, y = 0;
    if (held.size) {
      for (const code of held) {
        x += KEYS[code][0];
        y += KEYS[code][1];
      }
    } else if (time >= start) {
      [x, y] = side;
    }
    pan(x, y, Math.min(50, time - previous));
    previous = time;
    frame = screen.requestAnimationFrame(tick);
  }

  function leave() {
    side = [0, 0];
    update();
  }

  return {
    configure([rate, enabled]) {
      speed = rate;
      edges = enabled;
      if (!edges) leave();
    },
    pointer(event) {
      if (!edges || event.pointerType !== "mouse" || event.buttons !== 0) return leave();
      const x = edge(event.clientX, screen.innerWidth);
      const y = edge(event.clientY, screen.innerHeight);
      if (x === side[0] && y === side[1]) return;
      start = screen.performance.now() + EDGE_DELAY_MS;
      side = [x, y];
      update();
    },
    leave,
    press(code) {
      if (held.has(code)) return;
      held.add(code);
      pan(...KEYS[code], NUDGE_MS);
      update();
    },
    release(code) {
      held.delete(code);
      update();
    },
    stop() {
      held.clear();
      leave();
    },
  };
}
