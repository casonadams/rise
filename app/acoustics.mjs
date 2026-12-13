const RATE = 22050;
const TURN = Math.PI * 2;

function noise(seed) {
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 2147483648 - 1;
  };
}

function sample(context, seconds, synth) {
  const buffer = context.createBuffer(1, Math.round(seconds * RATE), RATE);
  const data = buffer.getChannelData(0);
  for (let index = 0; index < data.length; index++) {
    const time = index / RATE;
    const edge = Math.min(1, time * 600, (data.length - 1 - index) / RATE * 35);
    data[index] = synth(time) * edge;
  }
  return buffer;
}

function landscape(context, type) {
  const surf = type === "water";
  const random = noise(surf ? 224 : 583);
  const seconds = surf ? 10.4 : 8.2;
  let wind = 0;
  let rush = 0;
  let air = 0;
  return sample(context, seconds, time => {
    const input = random();
    wind += 0.034 * (input - wind);
    rush += 0.17 * (input - rush);
    air += 0.71 * (input - air);
    const at = time / seconds * TURN;
    const gust = 0.5 + 0.31 * Math.sin(2 * at) + 0.19 * Math.cos(3 * at);
    if (surf) {
      const foam = gust ** 2;
      return 0.64 * wind + 0.52 * gust * (rush - wind) + 0.26 * foam * (air - rush);
    }
    return (0.48 + 0.45 * gust) * wind + 0.09 * gust * (air - rush);
  });
}

const RESONANCE = {
  timber: [0.28, 248, 567, 0.24, 0.08],
  clash: [0.68, 1078, 1710, 0.22, 0.2],
  thud: [0.32, 166, 315, 0.21, 0.1],
  crack: [0.42, 125, 388, 0.38, 0.06],
  crash: [0.92, 92, 138, 0.43, 0.15],
  collapse: [1.38, 61, 119, 0.53, 0.21],
};

function strike(context, kind) {
  const [seconds, low, high, attack, resonance] = RESONANCE[kind];
  const random = noise(low);
  const ringing = kind === "clash";
  let deep = 0;
  return sample(context, seconds, time => {
    const input = random();
    deep += 0.11 * (input - deep);
    const phase = TURN * time;
    const decay = time / seconds;
    const transient = attack * input * Math.exp(-time * 80);
    const body = (deep + 0.21 * Math.sin(phase * low * (1.04 - decay))) * Math.exp(-decay * 8);
    const ring = Math.sin(phase * high) + 0.42 * Math.sin(phase * low * 1.37);
    const tail = (ring * resonance + deep * 0.47) * Math.exp(-decay * (ringing ? 5 : 10));
    return Math.tanh(transient + body + tail);
  });
}

function birds(context, kind) {
  const gull = kind === "gull";
  const seconds = gull ? 0.72 : 0.24;
  let phase = 0;
  return sample(context, seconds, time => {
    const t = time / seconds;
    const frequency = gull
      ? 925 + 255 * Math.sin(4.5 * t) + 42 * Math.sin(51 * t)
      : 2640 + 310 * Math.sin(9 * t) + 460 * t;
    phase += frequency * TURN / RATE;
    const trill = Math.sin(phase) + (gull ? 0.45 : 0.11) * Math.sin(2 * phase);
    return 0.32 * trill * Math.sin(t * Math.PI) ** 2;
  });
}

function library(context) {
  const bank = new Map();
  return kind => {
    if (bank.has(kind)) return bank.get(kind);
    let clip;
    if (kind === "water" || kind === "forest") clip = landscape(context, kind);
    else if (kind === "gull" || kind === "bird") clip = birds(context, kind);
    else clip = strike(context, kind);
    bank.set(kind, clip);
    return clip;
  };
}

function layer(context, output, buffer, side, speed) {
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.loop = true;
  source.playbackRate.value = speed;
  const pan = context.createStereoPanner();
  pan.pan.value = side;
  const bus = context.createGain();
  bus.gain.value = 0;
  source.connect(pan).connect(bus).connect(output);
  source.start(context.currentTime, side < 0 ? 0 : buffer.duration * 0.47);
  let level = 0;
  return target => {
    if (target === level) return;
    level = target;
    bus.gain.setTargetAtTime(level, context.currentTime, level === 0 ? 0.08 : 0.65);
  };
}

function breeze(context, output, collect, kind) {
  let channels;
  return level => {
    if (level > 0 && !channels) {
      const sample = collect(kind);
      channels = [layer(context, output, sample, -0.61, 0.95), layer(context, output, sample, 0.61, 1.04)];
    }
    channels?.forEach(channel => channel(level));
  };
}

function spot(context, output, collect) {
  return (name, position, when, gain, speed) => {
    const source = context.createBufferSource();
    source.buffer = collect(name);
    source.playbackRate.value = speed;
    const pan = context.createStereoPanner();
    pan.pan.value = position;
    const volume = context.createGain();
    volume.gain.value = gain;
    source.connect(pan).connect(volume).connect(output);
    source.start(when);
  };
}

export function fieldSounds(context, output) {
  const collect = library(context);
  const field = context.createGain();
  field.connect(output);
  const water = breeze(context, field, collect, "water");
  const forest = breeze(context, field, collect, "forest");
  const play = spot(context, field, collect);
  const random = noise(5801);
  let active = false;
  let previous;
  let quiet = 0;
  let hammer = 0;
  let song = 0;

  function impact(event, now) {
    if (!event || event.time === previous) return;
    previous = event.time;
    if (now < quiet) return;
    play(event.sound, event.pan / 100, now, 0.48, 1 + 0.11 * random());
    quiet = now + 0.092;
    song = Math.max(song, now + 3);
  }

  function wildlife(scene, now) {
    if (now < song) return;
    song = now + 12 + 5 * random();
    const position = 0.71 * random();
    if (scene.forest >= 5 && scene.forest >= scene.water) {
      play("bird", position, now, 0.028, 0.92 + random() * 0.11);
      play("bird", position, now + 0.31, 0.019, 1.04);
    } else if (scene.water >= 12) {
      play("gull", position, now, 0.029, 0.9 + random() * 0.12);
    }
  }

  return scene => {
    const now = context.currentTime;
    if (active !== Boolean(scene)) {
      active = Boolean(scene);
      field.gain.setTargetAtTime(active ? 1 : 0, now, 0.042);
      hammer = now + 1.3;
      song = now + 4.7;
    }
    if (!active) return;
    water(Math.min(0.31, scene.water * 0.006));
    forest(Math.min(0.17, scene.forest * 0.0055));
    impact(scene.impact, now);
    if (now < quiet) return;
    if (scene.work !== null && now >= hammer) {
      const pan = scene.work / 100;
      play("timber", pan, now, 0.182, 1 + 0.14 * random());
      play("timber", pan, now + 0.36, 0.132, 0.86);
      hammer = now + 5 + 2.4 * random();
    }
    wildlife(scene, now);
  };
}
