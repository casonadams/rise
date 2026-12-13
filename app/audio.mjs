import { fieldSounds } from "./acoustics.mjs";

// "Lanterns on the Sound" in D Dorian. Each measure has eight pulses.
const HARMONY = [
  [38, 45, 53, 64], [36, 43, 55, 64], [41, 48, 57, 60], [43, 50, 59, 62],
  [38, 45, 53, 62], [45, 52, 55, 60], [36, 43, 52, 62], [38, 45, 53, 57],
  [41, 48, 57, 64], [43, 50, 59, 65], [45, 52, 60, 67], [40, 47, 55, 62],
  [41, 48, 57, 60], [36, 43, 55, 64], [43, 50, 57, 62], [38, 45, 52, 62],
];
const MELODY = [
  [[3, 69, 2], [6, 72, 1], [7, 74, 1]],
  [[0, 76, 3], [4, 74, 2], [6, 72, 1]],
  [[0, 69, 4], [5, 67, 2]], [[0, 62, 5]],
  [[1, 65, 2], [4, 69, 1], [5, 67, 1], [6, 65, 2]],
  [[0, 64, 4], [5, 60, 1], [6, 64, 2]],
  [[0, 67, 3], [4, 64, 2], [7, 60, 1]], [[0, 62, 6]],
  [[0, 69, 2], [3, 72, 2], [5, 76, 3]],
  [[0, 77, 3], [3, 76, 1], [4, 74, 2], [6, 71, 2]],
  [[0, 72, 4], [5, 69, 3]],
  [[0, 67, 4], [5, 64, 2]],
  [[0, 65, 2], [2, 69, 3], [6, 72, 2]],
  [[0, 76, 3], [4, 72, 2], [6, 67, 2]],
  [[0, 69, 3], [4, 67, 1], [5, 64, 1], [6, 62, 2]],
  [],
];
const FIGURES = [
  [1, null, 2, 3, null, 2, null, null],
  [2, 1, null, 2, 3, null, null, 1],
  [1, null, null, 2, null, null, 3, null],
];
const THEMES = {
  opening: [50, 57, 64, 69],
  select: [74],
  order: [57, 64],
  build: [43, 50, 62],
  denied: [49, 45],
  alarm: [50, 57, 50],
  discovery: [69, 72, 76, 81],
  age: [50, 57, 62, 69, 74, 76, 81],
  arrival: [62, 69, 74],
  victory: [50, 57, 62, 66, 69, 74, 78, 81, 86],
  loss: [62, 57, 53, 52, 50, 38],
};

function room(context, output) {
  const echo = context.createConvolver();
  const length = Math.ceil(context.sampleRate * 1.8);
  const ir = context.createBuffer(2, length, context.sampleRate);
  let seed = 218;
  for (let channel = 0; channel < 2; channel++) {
    const data = ir.getChannelData(channel);
    let low = 0;
    for (let i = 0; i < length; i++) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      low = 0.72 * low + 0.28 * (seed / 2147483648 - 1);
      data[i] = low * Math.pow(1 - i / length, 3);
    }
  }
  echo.buffer = ir;
  const wet = context.createGain();
  wet.gain.value = 0.19;
  echo.connect(wet).connect(output);
  return echo;
}

function instruments(context) {
  const compressor = context.createDynamicsCompressor();
  compressor.threshold.value = -15;
  compressor.connect(context.destination);
  const echo = room(context, compressor);
  const channel = () => {
    const gain = context.createGain();
    gain.gain.value = 0;
    gain.connect(compressor);
    gain.connect(echo);
    return gain;
  };
  const music = channel();
  const effects = channel();
  const harmonic = (overtones) => context.createPeriodicWave(
    new Float32Array(overtones.length + 1), Float32Array.of(0, ...overtones)
  );
  const reed = harmonic([1, 0.19, 0.08, 0.12, 0.03]);
  const string = harmonic([1, 0.5, 0.32, 0.18, 0.08, 0.03]);
  const harp = harmonic([1, 0.6, 0.23, 0.16, 0.12, 0.06, 0.035, 0.023]);
  function voice(bus, wave, key, start, length, peak, attack, pan, cents = 0) {
    const oscillator = context.createOscillator();
    oscillator.setPeriodicWave(wave);
    oscillator.frequency.value = 440 * 2 ** ((key - 69) / 12);
    oscillator.detune.value = cents;
    const shape = context.createGain();
    const gain = shape.gain;
    gain.setValueAtTime(0, start);
    gain.linearRampToValueAtTime(peak, start + attack);
    gain.exponentialRampToValueAtTime(0.0001, start + length);
    const position = context.createStereoPanner();
    position.pan.value = pan;
    oscillator.connect(shape).connect(position).connect(bus);
    oscillator.start(start);
    oscillator.stop(start + length + 0.02);
  }
  const stroke = (bus, key, start, duration, level, pan) => {
    voice(bus, harp, key, start, duration, level, 0.006, pan);
    voice(bus, reed, key + 12, start, duration * 0.35, level * 0.26, 0.004, pan, 4);
  };
  function beat(index, now, pulse, alert) {
    const measure = Math.floor(index / 8);
    const bar = measure % HARMONY.length;
    const chord = HARMONY[bar];
    const count = index % 8;
    const verse = Math.floor(measure / HARMONY.length);
    if (count === 0) {
      for (const [part, note] of chord.entries()) {
        voice(music, string, note, now + part * 0.065, pulse * 15,
          part ? 0.04 : 0.095, 1.15, part % 2 ? -0.4 : 0.4, part * 2 - 4);
      }
    }
    const part = FIGURES[(verse + Math.floor(bar / 4)) % FIGURES.length][count];
    if (part && !alert) {
      stroke(music, chord[part] + (verse % 3 === 1 ? 12 : 0), now, 2.5, 0.055, -0.26);
    }
    melody({ alert, verse, bar, count, chord, pulse, now });
  }
  function melody({ alert, verse, bar, count, chord, pulse, now }) {
    if (alert || (bar >= 8 && verse % 2 === 1)) {
      if (count === 0 || count === 3 || count === 6) {
        stroke(music, chord[0] - 5, now, 1.1, 0.105, 0);
      }
    }
    if (alert || (verse % 4 === 2 && bar < 8)) return;
    for (const [offset, note, beats] of MELODY[bar]) {
      if (offset !== count) continue;
      if (verse % 3 === 1) {
        stroke(music, note, now, 2 + beats * pulse, 0.058, 0.19);
      } else {
        voice(music, reed, note, now, beats * pulse + 0.86, 0.047, 0.14, 0.22);
        voice(music, reed, note, now, beats * pulse + 0.76, 0.016, 0.28, 0.4, -6);
      }
    }
  }
  function chime(cue) {
    const theme = THEMES[cue];
    if (!theme) throw new Error("No instrumentation for " + cue);
    const urgent = cue === "alarm" || cue === "denied";
    const short = theme.length < 3 || cue === "build";
    const long = cue === "loss" || cue === "victory";
    const spacing = short ? 0.064 : long ? 0.24 : 0.156;
    const duration = short ? 0.38 : long ? 3.5 : 1.65;
    const amplitude = urgent ? 0.19 : short ? 0.081 : 0.112;
    const now = context.currentTime + 0.008;
    theme.forEach((note, i) => {
      stroke(effects, note, now + spacing * i, duration, amplitude, 0);
      if (urgent || long) {
        voice(effects, string, note - 12, now + spacing * i, duration, 0.095, 0.07, -0.1);
      }
    });
  }
  return { music, effects, beat, chime, field: fieldSounds(context, effects) };
}

export function soundtrack() {
  const Audio = window.AudioContext || window.webkitAudioContext;
  let context, ensemble, state, lastCue;
  let next = 0;
  let pulse = 0;
  let timer;
  let disabled = !Audio;
  let lastAlarm = -Infinity;

  function arrange() {
    if (context.state !== "running") return;
    const { music, effects, serial, cue, alert, finished, scene } = state;
    ensemble.field(scene);
    const time = context.currentTime;
    if (serial !== lastCue) {
      lastCue = serial;
      if (effects && (cue !== "alarm" || time - lastAlarm > 6)) {
        if (cue === "alarm") lastAlarm = time;
        ensemble.chime(cue);
      }
    }
    if (!music || finished) return;
    if (next < time) next = time + 0.03;
    while (next <= time + 0.18) {
      const interval = alert ? 0.29 : 0.39;
      ensemble.beat(pulse++, next, interval, alert);
      next += interval;
    }
  }

  function unavailable(error) {
    console.warn("Rise audio is unavailable", error);
    disabled = true;
    clearInterval(timer);
  }

  function mix() {
    const { music, effects, finished } = state;
    const now = context.currentTime;
    ensemble.music.gain.setTargetAtTime(music && !finished ? 0.5 : 0, now, 0.12);
    ensemble.effects.gain.setTargetAtTime(effects ? 0.8 : 0, now, 0.02);
  }

  function activate() {
    if (disabled || !state) return;
    if (document.hidden || !(state.music || state.effects)) {
      clearInterval(timer);
      timer = undefined;
      if (context?.state === "running") context.suspend().catch(unavailable);
      if (!state.effects) lastCue = state.serial;
      return;
    }
    try {
      if (!context) {
        context = new Audio();
        ensemble = instruments(context);
      }
      mix();
      if (context.state === "suspended" || context.state === "interrupted") {
        context.resume().catch(unavailable);
      }
      timer ??= setInterval(arrange, 80);
      arrange();
    } catch (error) {
      unavailable(error);
    }
  }

  const gesture = () => {
    if (context?.state !== "running") activate();
  };
  window.addEventListener("pointerdown", gesture);
  window.addEventListener("keydown", gesture);
  document.addEventListener("visibilitychange", activate);
  return {
    set(value) {
      state = value;
      activate();
    },
    destroy() {
      window.removeEventListener("pointerdown", gesture);
      window.removeEventListener("keydown", gesture);
      document.removeEventListener("visibilitychange", activate);
      clearInterval(timer);
      if (context) context.close().catch(unavailable);
    },
  };
}
