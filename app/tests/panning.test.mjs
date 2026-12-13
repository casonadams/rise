import { test } from "node:test";
import assert from "node:assert/strict";
import { mapPan, panKey } from "../panning.mjs";

function harness() {
  const calls = [];
  let now = 0;
  let next;
  const input = mapPan({
    emit(name, data) {
      assert.equal(name, "pan");
      calls.push(data);
    },
  }, {
    innerWidth: 1280,
    innerHeight: 800,
    performance: { now: () => now },
    requestAnimationFrame(fn) {
      assert.equal(next, undefined);
      next = fn;
      return 0;
    },
    cancelAnimationFrame() { next = undefined; },
  });
  function tick(elapsed) {
    now += elapsed;
    const render = next;
    next = undefined;
    render?.(now);
  }
  return { calls, input, tick, running: () => next !== undefined };
}

function edge(pointerType = "mouse", buttons = 0) {
  return { pointerType, buttons, clientX: 1279, clientY: 400 };
}

test("hover waits for intent and stops on leave, opening the chart, or losing focus", () => {
  const { input, tick, calls, running } = harness();
  input.pointer(edge());
  assert.equal(running(), false);
  for (const interrupt of [input.leave, () => input.configure([580, false]), input.stop]) {
    input.configure([580, true]);
    calls.length = 0;
    input.pointer(edge());
    tick(80);
    assert.deepEqual(calls, []);
    tick(50);
    assert.deepEqual(calls, [{ dx: -29, dy: 0 }]);
    interrupt();
    assert.equal(running(), false);
    tick(100);
    assert.equal(calls.length, 1);
  }
});

test("a touch, pen or held button cannot start edge motion", () => {
  const { input, running } = harness();
  input.configure([350, true]);
  for (const ignored of [edge("touch"), edge("pen"), edge("mouse", 1), edge("mouse", 2)]) {
    input.pointer(ignored);
    assert.equal(running(), false);
  }
});

test("keyboard movement has priority, normalized diagonal speed and no stuck keys", () => {
  const { input, tick, calls, running } = harness();
  assert.equal(panKey("KeyD"), true);
  assert.equal(panKey("KeyQ"), false);
  input.configure([900, true]);
  input.pointer(edge());
  input.press("KeyA");
  input.press("ArrowUp");
  input.press("ArrowUp");
  assert.equal(calls.length, 2);
  tick(500);
  const { dx, dy } = calls.at(-1);
  assert.ok(dx > 0 && dy === dx);
  assert.ok(Math.abs(Math.hypot(dx, dy) - 45) < 0.001);
  input.release("ArrowUp");
  tick(20);
  assert.deepEqual(calls.at(-1), { dx: 18, dy: 0 });
  input.leave();
  input.release("KeyA");
  assert.equal(running(), false);
  input.press("KeyW");
  input.stop();
  assert.equal(running(), false);
});
