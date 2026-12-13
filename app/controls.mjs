import { mapPan, panKey } from "./panning.mjs";
import { fullscreenShortcut } from "./fullscreen.mjs";

const DRAG_THRESHOLD = 6;

function ignoreGameKey(e) {
  return (
    e.defaultPrevented ||
    e.isComposing ||
    e.target?.isContentEditable ||
    e.target?.matches?.("input, textarea, select")
  );
}

function handleKey(ctx, e, keyboard) {
  if (ignoreGameKey(e)) return;
  if (e.altKey) return fullscreenShortcut(e, ctx);
  if (handleControlGroup(ctx, e) || e.ctrlKey || e.metaKey) {
    return;
  }
  const shortcut = e.shiftKey && e.code === "KeyA" ? "start_attack" : {
    Tab: e.shiftKey || e.target?.closest?.("button, a, [role=button]") ? null : "labels",
    Space: "pause",
    KeyX: "speed",
    KeyF: "alert",
    Escape: "cancel",
  }[e.code];
  if (shortcut) {
    e.preventDefault();
    if (!e.repeat) ctx.emit(shortcut, {});
    return;
  }
  handleFieldKey(ctx, e, keyboard);
}

function handleFieldKey(ctx, e, keyboard) {
  const shifted = e.shiftKey && { KeyL: "L", KeyR: "Shift+R", KeyT: "Shift+T", KeyP: "Shift+P" }[e.code];
  const key = shifted || e.key.toLowerCase();
  if (panKey(e.code)) {
    e.preventDefault();
    if (!e.repeat) keyboard.press(e.code);
  } else if (!e.repeat && (shifted || key.length === 1)) {
    e.preventDefault();
    ctx.emit("order_key", { key });
  }
}

function handleControlGroup(ctx, e) {
  if (e.shiftKey || !/^[0-9]$/.test(e.key)) return false;
  e.preventDefault();
  if (!e.repeat) {
    ctx.emit(e.ctrlKey || e.metaKey ? "assign_group" : "recall_group", {
      slot: Number(e.key),
    });
  }
  return true;
}

const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
const midpoint = (a, b) => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });

export function touchHint(hint, mode) {
  return hint.replaceAll("Right-click", "Hold").replaceAll("Click", mode === "aim" ? "Lift" : "Tap");
}

function modeButton(surface, offset) {
  const button = document.createElement("button");
  surface.append(button);
  button.type = "button";
  Object.assign(button.style, {
    position: "absolute", right: "12px", bottom: offset + "px", border: "1px solid #bfaa73",
    borderRadius: "4px", padding: "10px 12px", font: "bold 13px system-ui", touchAction: "manipulation",
  });
  return button;
}

function styleButton(button, label, active) {
  button.setAttribute("aria-pressed", String(active));
  button.textContent = active ? "Cancel" : label;
  button.style.color = active ? "#102627" : "#fff3cc";
  button.style.background = active ? "#edce8e" : "#102627ea";
}

function touchControls(surface) {
  const select = modeButton(surface, 12);
  const inspect = modeButton(surface, 60);
  const ring = document.createElement("div");
  surface.append(ring);
  Object.assign(ring.style, {
    position: "absolute", borderRadius: "100%", width: "52px", height: "52px", display: "none",
    border: "3px solid #ffdf91", boxShadow: "0 0 4px #152b2c", pointerEvents: "none",
  });
  let mode = "pan";
  let visible = matchMedia("(pointer: coarse)").matches;
  let aiming = false;
  function render() {
    const display = visible && !aiming ? "block" : "none";
    select.style.display = display;
    inspect.style.display = display;
    styleButton(select, "Select area", mode === "box");
    styleButton(inspect, "Inspect", mode === "inspect");
  }
  function choose(value) {
    mode = value;
    render();
  }
  select.onclick = () => choose(mode === "box" ? "pan" : "box");
  inspect.onclick = () => choose(mode === "inspect" ? "pan" : "inspect");
  render();
  return {
    get gesture() { return aiming ? "aim" : mode; },
    target(value) { aiming = value; if (value) choose("pan"); else render(); },
    show() { if (!visible) { visible = true; render(); } },
    reset() { if (mode !== "pan") choose("pan"); },
    hold(p) {
      Object.assign(ring.style, { left: p.x - 29 + "px", top: p.y - 29 + "px", display: "block" });
      ring.animate([{ opacity: 0, transform: "scale(.6)" }, { opacity: 1, transform: "scale(1.2)" }],
        { duration: 400, fill: "both" });
    },
    hide() { ring.style.display = "none"; },
  };
}

export function mapControls(ctx, surface, canvas, card) {
  const keyboard = mapPan(ctx);
  const touch = touchControls(surface);
  const pointers = new Map();
  const controller = new AbortController();
  const listen = (target, event, handler) => target.addEventListener(event, handler,
    { passive: false, signal: controller.signal });
  const local = (event) => {
    const r = canvas.getBoundingClientRect();
    return { x: event.clientX - r.left, y: event.clientY - r.top };
  };
  let gesture, hold, last;
  let active = true, targeting = false;
  Object.assign(canvas.style, {
    touchAction: "none", userSelect: "none", webkitTouchCallout: "none",
  });

  function hover(pos, mode = null) {
    card.move(pos, mode);
    ctx.emit("hover", pos || {});
  }
  function clearHold() {
    clearTimeout(hold);
    touch.hide();
  }
  function cancel() {
    keyboard.stop();
    pointers.clear();
    if (gesture?.dragging) ctx.emit("clear_drag", {});
    gesture = null;
    last = null;
    clearHold();
    card.move(null);
    touch.reset();
  }
  function down(event) {
    if (!active) return;
    event.preventDefault();
    const p = local(event);
    const finger = event.pointerType === "touch";
    if (finger) touch.show();
    if (![0,1,2].includes(event.button)) return;
    canvas.setPointerCapture(event.pointerId);
    pointers.set(event.pointerId, p);
    hover(null);
    if (pointers.size > 1) {
      if (gesture?.dragging) ctx.emit("clear_drag", {});
      clearHold();
      gesture = { type: "pinch" };
      return;
    }
    if (event.button === 2 || event.ctrlKey && event.button === 0) {
      gesture = { type: "formation", start: p, prev: p, dragging: false, append: event.shiftKey };
    } else {
      startDrag(event, p, finger);
    }
  }
  function startDrag(event, p, finger) {
    const pan = event.button === 1 || event.shiftKey;
    const type = finger ? touch.gesture : pan ? "pan" : "box";
    gesture = { type, start: p, prev: p, dragging: false, finger };
    if (type === "aim" || type === "inspect") hover(p, type);
    if (finger && type === "pan") {
      touch.hold(p);
      hold = setTimeout(() => {
        gesture.type = "ordered";
        ctx.emit("click", { ...p, kind: "order" });
        clearHold();
      }, 430);
    }
  }
  function pinch(id, p) {
    if (pointers.size === 2) {
      const [first, second] = pointers.keys();
      const other = pointers.get(id === first ? second : first);
      const prev = pointers.get(id);
      const old = midpoint(prev, other);
      const center = midpoint(p, other);
      ctx.emit("pan", { dx: center.x - old.x, dy: center.y - old.y });
      ctx.emit("pinch", { ...center, factor: distance(p, other) / Math.max(1, distance(prev, other)) });
    }
    pointers.set(id, p);
  }
  // Some browsers send just the primary pointer for simultaneous contacts.
  function pair(event) {
    if (!active || event.touches.length !== 2 || pointers.size > 1) return;
    event.preventDefault();
    clearHold();
    if (gesture?.dragging) ctx.emit("clear_drag", {});
    const [left, right] = Array.from(event.touches, local);
    const center = midpoint(left, right);
    const span = distance(left, right);
    if (gesture?.type === "pair") {
      const { origin, previous } = gesture;
      ctx.emit("pan", { dx: center.x - origin.x, dy: center.y - origin.y });
      ctx.emit("pinch", { ...center, factor: span / Math.max(1, previous) });
    }
    if (gesture?.type !== "pair") hover(null);
    gesture = { type: "pair", origin: center, previous: span };
  }
  function move(event) {
    const p = local(event);
    if (!gesture) {
      if (event.pointerType !== "touch") hover(p);
      return;
    }
    if (gesture.type === 'pair' || !pointers.has(event.pointerId)) return;
    if (gesture.type === "pinch") return pinch(event.pointerId, p);
    pointers.set(event.pointerId, p);
    const { start, prev, type } = gesture;
    if (type === "aim" || type === "inspect") return hover(p, type);
    if (type === "ordered") return;
    if (!gesture.dragging && distance(start, p) < DRAG_THRESHOLD) return;
    clearHold();
    gesture.dragging = true;
    gesture.prev = p;
    const rect = { x0: start.x, y0: start.y, x1: p.x, y1: p.y };
    if (type === "formation") {
      ctx.emit("face", { ...rect, append: gesture.append });
    } else if (type === "pan") {
      ctx.emit("drag", { ...rect, dx: p.x - prev.x, dy: p.y - prev.y });
    } else {
      ctx.emit("box_preview", rect);
    }
  }
  function up(event) {
    if (!gesture || !pointers.delete(event.pointerId)) return;
    clearHold();
    if (pointers.size) return;
    const released = gesture;
    gesture = null;
    touch.reset();
    const p = local(event);
    if (released.type === "inspect") {
      last = null;
      return hover(p, "inspect");
    }
    if (released.type === "formation") {
      return releaseMarch(released.start, p, released.dragging, released.append);
    }
    if (released.type === "pair" || released.type === "pinch") return;
    releaseSelection(event, p, released);
  }
  function releaseSelection(event, p, { start, type, dragging, finger }) {
    if (type === "box" && dragging) {
      ctx.emit("box_select", { x0: start.x, y0: start.y, x1: p.x, y1: p.y });
    } else if (!dragging && type !== "ordered" && event.button === 0) {
      tap(event, p);
    }
    hover(finger || dragging ? null : p);
  }
  function releaseMarch(start, end, dragging, append) {
    if (dragging) {
      ctx.emit("deploy", { x0: start.x, y0: start.y, x1: end.x, y1: end.y, append });
    } else {
      ctx.emit("click", { ...end, kind: append ? "waypoint" : "order" });
    }
  }
  function tap(event, p) {
    const now = performance.now();
    const same = last && now - last.time < 340 && distance(p, last) < 10;
    const kind = event.shiftKey ? "toggle" : same && !targeting ? "similar" : "select";
    last = same || targeting ? null : { ...p, time: now };
    ctx.emit("click", { ...p, kind });
  }
  listen(canvas, "contextmenu", (e) => e.preventDefault());
  listen(canvas, "pointerdown", down);
  listen(canvas, "pointermove", move);
  listen(canvas, "pointerup", up);
  listen(canvas, "pointercancel", cancel);
  listen(canvas, "touchstart", pair);
  listen(canvas, "touchmove", pair);
  listen(canvas, "pointerleave", (e) => { if (!gesture && e.pointerType !== "touch") hover(null); });
  listen(canvas, "wheel", (e) => {
    e.preventDefault();
    ctx.emit("zoom", { ...local(e), delta: e.deltaY * (e.deltaMode === 1 ? 32 : 1) });
  });
  listen(window, "pointermove", (event) => {
    if (active && !gesture) keyboard.pointer(event);
  });
  listen(window, "pointerdown", keyboard.leave);
  listen(window, "pointerout", (event) => {
    if (!event.relatedTarget) keyboard.leave();
  });
  listen(window, "blur", cancel);
  listen(document, "visibilitychange", () => { if (document.hidden) cancel(); });
  listen(window, "keydown", (e) => {
    if (active || e.code === "Escape" || e.altKey) handleKey(ctx, e, keyboard);
  });
  listen(window, "keyup", (e) => keyboard.release(e.code));
  return {
    activate(value) {
      active = value;
      surface.style.pointerEvents = value ? "auto" : "none";
      if (!active) cancel();
    },
    pan: keyboard.configure,
    target(value) { targeting = value; touch.target(value); },
    destroy() {
      controller.abort();
      keyboard.stop();
      clearHold();
    },
  };
}
