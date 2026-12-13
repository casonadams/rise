import { test } from "node:test";
import assert from "node:assert/strict";
import { mapControls, touchHint } from "../controls.mjs";
import { fullscreenButton } from "../fullscreen.mjs";

class Element extends EventTarget {
  children = [];
  style = {};
  append(...children) { this.children.push(...children); }
  setAttribute(name, value) { this[name] = value; }
  setPointerCapture() {}
  getBoundingClientRect() { return { left: 10, top: 50 }; }
  animate() {}
}

function harness(t) {
  globalThis.document = Object.assign(new Element(), { createElement: () => new Element() });
  globalThis.window = new Element();
  globalThis.matchMedia = () => ({ matches: true });
  const surface = new Element();
  const canvas = new Element();
  const calls = [];
  const card = { move(pos) { this.pos = pos; } };
  const ctx = { emit(type, data) { calls.push({ type, ...data }); } };
  const controls = mapControls(ctx, surface, canvas, card);
  t.after(() => {
    controls.destroy();
    delete globalThis.window;
    delete globalThis.document;
    delete globalThis.matchMedia;
  });
  const button = (label) => {
    const item = surface.children.find((b) => b.textContent === label);
    assert.ok(item, `Missing ${label} button`);
    return item;
  };
  function touch(type, x, y, id = 1) {
    const event = Object.assign(new Event("pointer" + type, { cancelable: true }), {
      pointerId: id, button: 0, pointerType: "touch", clientX: x + 10, clientY: y + 50,
    });
    canvas.dispatchEvent(event);
  }
  return { button, touch, calls, card, controls };
}

test("touch inspection follows a finger, stays after release and never gives an order", (t) => {
  const { button, touch, calls, card } = harness(t);
  button("Inspect").onclick();
  touch("down", 90, 190);
  touch("move", 160, 203);
  assert.deepEqual(card.pos, { x: 160, y: 203 });
  touch("up", 162, 202);
  touch("leave", 162, 202);
  assert.deepEqual(card.pos, { x: 162, y: 202 });
  assert.deepEqual(calls.at(-1), { type: "hover", x: 162, y: 202 });
  assert.ok(calls.every((call) => call.type === "hover"));
  assert.equal(button("Inspect")["aria-pressed"], "false");
  touch("down", 120, 217);
  assert.equal(card.pos, null);
  touch("up", 120, 217);
  assert.deepEqual(calls.filter((c) => c.type === "click"), [
    { type: "click", kind: "select", x: 120, y: 217 },
  ]);
});

test("inspection, box selection and placement cannot steal one another's gestures", (t) => {
  const { button, touch, calls, controls, card } = harness(t);
  button("Inspect").onclick();
  button("Select area").onclick();
  touch("down", 50, 55);
  touch("move", 90, 90);
  touch("up", 90, 90);
  assert.ok(calls.some((event) => event.type === "box_select"));
  button("Inspect").onclick();
  controls.target(true);
  assert.equal(button("Inspect").style.display, "none");
  touch("down", 110, 125);
  touch("move", 151, 152);
  assert.deepEqual(card.pos, { x: 151, y: 152 });
  touch("up", 151, 152);
  assert.deepEqual(calls.filter((c) => c.type === "click"), [
    { type: "click", kind: "select", x: 151, y: 152 },
  ]);
  assert.equal(card.pos, null);
  controls.target(false);
  assert.equal(button("Inspect").style.display, "block");
});

test("a pinch or background interruption leaves no lingering inspection or selection", (t) => {
  const { button, touch, calls, card, controls } = harness(t);
  button("Inspect").onclick();
  touch("down", 20, 44);
  touch("down", 145, 55, 2);
  touch("move", 168, 55, 2);
  touch("up", 20, 44);
  touch("up", 168, 55, 2);
  assert.ok(calls.some((c) => c.type === "pinch"));
  assert.equal(card.pos, null);
  assert.equal(button("Inspect")["aria-pressed"], "false");
  button("Inspect").onclick();
  touch("down", 90, 190);
  controls.activate(false);
  touch("up", 90, 190);
  assert.equal(card.pos, null);
  assert.equal(button("Inspect")["aria-pressed"], "false");
  assert.ok(!calls.some((c) => c.type === "click"));
});

test("touch tips describe orders and the release that places a building", () => {
  assert.equal(touchHint("Right-click to gather", "inspect"), "Hold to gather");
  assert.equal(touchHint("Click to select", "inspect"), "Tap to select");
  assert.equal(touchHint("Roma  ·  Click to build", "aim"), "Roma  ·  Lift to build");
});

function screenKey(keys = {}) {
  const event = Object.assign(new Event("keydown", { cancelable: true }), {
    key: "Enter", code: "Enter", altKey: true, ...keys,
  });
  window.dispatchEvent(event);
  return event.defaultPrevented;
}

function fullscreenPage() {
  const update = (element) => {
    document.fullscreenElement = element;
    document.dispatchEvent(new Event("fullscreenchange"));
  };
  document.fullscreenEnabled = true;
  document.documentElement = { async requestFullscreen() { update(this); } };
  document.exitFullscreen = async () => update(null);
}

test("full screen controls track the actual browser state even while paused", async (t) => {
  const { controls, calls } = harness(t);
  fullscreenPage();
  const button = fullscreenButton();
  controls.activate(false);
  const label = () => button.element.textContent;
  assert.match(label(), /Enter full screen/);
  assert.ok(screenKey());
  assert.equal(document.fullscreenElement, document.documentElement);
  assert.match(label(), /Exit full screen/);
  assert.ok(screenKey({ repeat: true }));
  assert.equal(document.fullscreenElement, document.documentElement);
  await document.exitFullscreen();
  assert.match(label(), /Enter full screen/);
  await button.element.onclick();
  assert.match(label(), /Exit full screen/);
  assert.ok(screenKey({ code: "NumpadEnter" }));
  assert.equal(document.fullscreenElement, null);
  assert.equal(screenKey({ ctrlKey: true }), false);
  assert.equal(screenKey({ metaKey: true }), false);
  assert.equal(screenKey({ isComposing: true }), false);
  assert.deepEqual(calls, []);
  button.destroy();
  assert.equal(button.element.onclick, null);
  await document.documentElement.requestFullscreen();
  assert.match(label(), /Enter full screen/);
});

test("disabled and rejected full screen requests leave map input available", async (t) => {
  const { touch, calls } = harness(t);
  const disabled = fullscreenButton();
  assert.equal(disabled.element.disabled, true);
  assert.equal(screenKey(), false);
  disabled.destroy();
  fullscreenPage();
  document.documentElement.requestFullscreen = async () => { throw new Error("denied"); };
  const button = fullscreenButton();
  await button.element.onclick();
  assert.match(button.element.textContent, /blocked/);
  assert.ok(screenKey());
  await Promise.resolve();
  assert.deepEqual(calls, [{ type: "fullscreen_blocked" }]);
  touch("down", 120, 90);
  touch("up", 120, 90);
  assert.deepEqual(calls.slice(1), [
    { type: "hover" },
    { type: "click", kind: "select", x: 120, y: 90 },
    { type: "hover" },
  ]);
  button.destroy();
});
