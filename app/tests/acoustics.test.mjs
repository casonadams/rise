import { test } from "node:test";
import assert from "node:assert/strict";
import { fieldSounds } from "../acoustics.mjs";

class Connection {
  connect(node) {
    this.next = node;
    return node;
  }
}

class Listener {
  currentTime = 0;
  clips = [];
  starts = [];
  output = new Connection();

  createBuffer(channels, length, rate) {
    assert.equal(channels, 1);
    const data = new Float32Array(length);
    this.clips.push(data);
    return { duration: length / rate, getChannelData: () => data };
  }

  createGain() {
    const gain = { value: 1, setTargetAtTime(target) { this.value = target; } };
    return Object.assign(new Connection(), { gain });
  }

  createStereoPanner() {
    return Object.assign(new Connection(), { pan: { value: 0 } });
  }

  createBufferSource() {
    const starts = this.starts;
    return Object.assign(new Connection(), {
      playbackRate: { value: 1 },
      start(time) { starts.push({ time, source: this }); },
    });
  }
}

const still = { forest: 0, water: 0, work: null, impact: null };

test("the camera fades stereo landscapes and keeps a single pair per biome", () => {
  const context = new Listener();
  const play = fieldSounds(context, context.output);
  play(still);
  assert.equal(context.starts.length, 0);
  play({ ...still, water: 30 });
  const [left, right] = context.starts.map(voice => voice.source);
  assert.ok(left.next.pan.value < 0 && right.next.pan.value > 0);
  const shore = left.next.next;
  assert.ok(shore.gain.value > 0);
  play({ ...still, forest: 60 });
  assert.equal(shore.gain.value, 0);
  for (let i = 0; i < 50; i++) play({ ...still, water: i, forest: 50 - i });
  assert.equal(context.starts.length, 4);
  assert.equal(context.clips.length, 2);
  play(null);
  assert.equal(shore.next.gain.value, 0);
  play({ ...still, water: 45 });
  assert.equal(shore.next.gain.value, 1);
});

test("one hit sound per landing, even if the view updates, pauses or pans", () => {
  const context = new Listener();
  const play = fieldSounds(context, context.output);
  const impact = { sound: "clash", pan: -45, time: 45 };
  play({ ...still, impact });
  play(null);
  context.currentTime = 2;
  play({ ...still, impact: { ...impact, pan: 60 } });
  assert.equal(context.starts.length, 1);
  assert.equal(context.starts[0].source.next.pan.value, -0.45);
  play({ ...still, impact: { ...impact, time: 46 } });
  assert.equal(context.starts.length, 2);
  for (let t = 47; t < 80; t++) play({ ...still, impact: { ...impact, time: t } });
  assert.equal(context.starts.length, 2);
});

test("the procedural sound bank stays finite and within sample headroom", () => {
  const context = new Listener();
  const play = fieldSounds(context, context.output);
  const advance = (scene, time) => {
    context.currentTime = time;
    play({ ...still, ...scene });
  };
  advance({ water: 15 }, 0);
  advance({ water: 15, work: 0 }, 6);
  advance({ forest: 12 }, 25);
  for (const sound of ["clash", "thud", "crack", "crash", "collapse"]) {
    const time = context.currentTime + 1;
    advance({ impact: { sound, time, pan: 48 } }, time);
  }
  assert.equal(context.clips.length, 10);
  for (const clip of context.clips) {
    assert.equal(Math.abs(clip[0]), 0);
    assert.equal(Math.abs(clip.at(-1)), 0);
    let peak = 0;
    for (const sample of clip) peak = Math.max(peak, Math.abs(sample));
    assert.ok(peak > 0.08 && peak < 1, "Bad peak " + peak);
  }
});
