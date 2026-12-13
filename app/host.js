import { soundtrack } from "./audio.mjs";
import { mapControls, touchHint } from "./controls.mjs";
import { fullscreenButton } from "./fullscreen.mjs";

export function createHost(player) {
  player.registerComponent("rise.viewport", makeViewport);
  player.registerComponent("rise.fullscreen", fullscreenButton);
  player.registerComponent("rise.harbor", harbor);
  player.registerComponent("rise.crown", campaignChart);
  player.registerComponent("rise.realm", realm);
  player.registerComponent("rise.epilogue", epilogue);
  player.registerComponent("rise.sun", sunrise);
  player.registerComponent("rise.panel", panel);
  player.registerComponent("rise.portrait", portrait);
  player.registerComponent("rise.sprite", sprite);
  return {
    call(name) {
      throw new Error(`unknown host call: ${name}`);
    },
  };
}

function illustration(element, setProp = () => {}) {
  Object.assign(element.style, { width: "100%", height: "100%", pointerEvents: "none" });
  element.setAttribute("aria-hidden", "true");
  return { element, setProp, destroy() {} };
}

function campaignChart() {
  const chart = document.createElement("div");
  const art = new URL("art/crown.webp", import.meta.url).href;
  chart.style.background = `linear-gradient(#031b2330, #031b2314, #031b2330), url("${art}") center / 100% 100%`;
  return illustration(chart);
}

function epilogue() {
  const frame = document.createElement("div");
  const art = new URL("art/epilogue.webp", import.meta.url).href;
  Object.assign(frame.style, { overflow: "hidden", position: "relative", containerType: "size" });
  const picture = document.createElement("div");
  Object.assign(picture.style, {
    position: "absolute", top: "50%", right: 0, width: "max(100cqw, 410cqh)",
    aspectRatio: "1", background: `url("${art}") center / cover`,
  });
  const shade = document.createElement("div");
  Object.assign(shade.style, {
    position: "absolute", inset: 0,
    background: "linear-gradient(90deg, #04171ef7, #061b23c8 33%, #061b2300 80%), linear-gradient(0deg, #03132090, transparent 70%)",
  });
  frame.append(picture, shade);
  return illustration(frame, (name, row) => {
    if (name === "row") picture.style.transform = `translateY(-${(row + 0.5) * 25}%)`;
  });
}

function realm() {
  const frame = document.createElement("div");
  Object.assign(frame.style, { overflow: "hidden", containerType: "size", position: "relative" });
  const scene = document.createElement("img");
  scene.alt = "";
  scene.src = new URL("art/realms.webp", import.meta.url).href;
  Object.assign(scene.style, {
    position: "absolute", left: "50%", top: "50%",
    width: "max(203cqw, 305cqh)", maxWidth: "none", height: "auto",
  });
  frame.appendChild(scene);
  return illustration(frame, (name, cell) => {
    if (name !== "cell") return;
    const x = (cell % 2 + 0.5) / 2;
    const focal = [0.37, 0.12, 0.14, 0.25, 0.23, 0.19][cell];
    const y = (Math.floor(cell / 2) + focal) / 3;
    scene.style.top = `${100 * focal}%`;
    scene.style.transform = `translate(${-100 * x}%, ${-100 * y}%)`;
  });
}

function harbor() {
  const coast = document.createElement("div");
  const image = new URL("art/harbor.webp", import.meta.url).href;
  coast.style.background = [
    "linear-gradient(90deg, #06191ff5 0%, #071d22e8 min(33vw, 460px), #0b232674 max(49vw, 520px), transparent max(65vw, 675px))",
    "linear-gradient(0deg, #0415198c 0%, transparent 36%, transparent 80%, #10242c3b 100%)",
    `url("${image}") 65% 50% / cover`,
  ].join(",");
  return illustration(coast);
}

function panel() {
  const stone = document.createElement("div");
  stone.style.background = [
    "linear-gradient(93deg, #44928a12, transparent 20%, #487d8510 60%, transparent)",
    "repeating-linear-gradient(45deg, #a8e4e404, #a8e4e404 1px, transparent 1px, transparent 3px)",
    "linear-gradient(#16343a, #0a242a 26px, #071b20 85%)",
  ].join(",");
  stone.style.boxShadow = "inset 0 1px #ffdd9933, inset 0 -1px #ffdd9928";
  return illustration(stone);
}

function portrait() {
  const seal = document.createElement("div");
  seal.style.borderRadius = "48% 48% 6% 6% / 41% 41% 6% 6%";
  seal.style.background = [
    "radial-gradient(ellipse at center 92%, #f4d69b35, transparent 60%)",
    "repeating-conic-gradient(from -4deg at center 88%, #efce9507, #f0c78312 3deg, transparent 3deg, transparent 8deg)",
    "linear-gradient(#091e23, #224349)",
  ].join(",");
  seal.style.boxShadow = "inset 0 0 0 1px #e0bd73ab, inset 0 0 0 4px #051c20, inset 0 0 0 5px #e0bd7352";
  return illustration(seal);
}

function sunrise() {
  const ns = "http://www.w3.org/2000/svg";
  const emblem = document.createElementNS(ns, "svg");
  emblem.setAttribute("viewBox", "-180 -32 360 64");
  const stroke = (d, fill = "none", width = "1") => {
    const path = document.createElementNS(ns, "path");
    path.setAttribute("d", d);
    path.setAttribute("fill", fill);
    path.setAttribute("stroke", "#e9c580");
    path.setAttribute("stroke-width", width);
    emblem.appendChild(path);
    return path;
  };
  for (let index = 0; index < 24; index++) {
    const point = index % 2 ? "M-1 -15L0 -22L1 -15Z" : "M-1.5 -15L0 -30L1.5 -15Z";
    stroke(point, "#e9c580", ".45").setAttribute("transform", `rotate(${15 * index})`);
  }
  stroke("M-13 0a13 13 0 1 0 26 0a13 13 0 1 0 -26 0");
  stroke("M-9 0a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", "#efcf88");
  stroke("M-172 0H-47 M47 0H172 M-117 4H-63 M63 4H117", "none", ".6");
  stroke("M-47 0l4 -3l4 3l-4 3Z M39 0l4 -3l4 3l-4 3Z", "#e9c580");
  return illustration(emblem);
}

function sprite() {
  const icon = document.createElement("div");
  icon.style.backgroundSize = "400% 400%";
  icon.style.backgroundRepeat = "no-repeat";
  return illustration(icon, (name, value) => {
    if (name === "source") {
      const [sheet, cell] = value.split("#");
      icon.style.backgroundImage = `url("${new URL(sheet, import.meta.url).href}")`;
      icon.style.backgroundPosition = `${(+cell % 4) * 100 / 3}% ${Math.floor(+cell / 4) * 100 / 3}%`;
    }
  });
}

function inspector(surface, canvas) {
  const box = document.createElement("div");
  const title = document.createElement("strong");
  const detail = document.createElement("div");
  const action = document.createElement("div");
  box.append(title, detail, action);
  surface.appendChild(box);
  box.setAttribute("role", "tooltip");
  Object.assign(box.style, {
    position: "absolute", top: "0", left: "0", display: "none", pointerEvents: "none",
    maxWidth: "min(260px, 70%)", padding: "9px 13px", borderRadius: "4px",
    background: "#051c20ef", color: "#e5f2ed", border: "1px solid #709594",
    boxShadow: "0 5px 20px #00182166", font: "500 13px/1.45 system-ui,sans-serif",
  });
  title.style.cssText = "font: bold 16px/1.45 Georgia,serif; color: #ffe1a0";
  detail.style.whiteSpace = "pre-line";
  action.style.cssText = "font-weight: 600; color: #96dcb9; margin-top: 3px";
  let cursor = null;
  let touchMode = null;
  let annotation = null;
  function refresh() {
    const show = cursor && annotation;
    box.style.display = show ? "block" : "none";
    canvas.style.cursor = show ? annotation[0] : "default";
    if (!show) return;
    const hint = touchMode ? touchHint(annotation[3], touchMode) : annotation[3];
    if (action.textContent !== hint) action.textContent = hint;
    const w = box.offsetWidth;
    const h = box.offsetHeight;
    const x = cursor.x + w + 30 > surface.clientWidth ? cursor.x - w - 18 : cursor.x + 18;
    const y = cursor.y + h + 32 > surface.clientHeight ? cursor.y - h - 12 : cursor.y + 20;
    box.style.transform = `translate(${Math.max(4,x)}px, ${Math.max(4,y)}px)`;
  }
  return {
    move(pos, mode) {
      touchMode = mode;
      cursor = pos;
      refresh();
    },
    set(value) {
      annotation = value;
      if (value) {
        title.textContent = value[1];
        detail.textContent = value[2];
        action.style.color = value[0] === "not-allowed" ? "#ffad92" : "#96dcb9";
      }
      refresh();
    },
  };
}

function makeViewport(ctx) {
  const canvas = document.createElement("canvas");
  canvas.id = "rise-viewport";
  canvas.style.width = "100%";
  canvas.style.height = "100%";
  canvas.style.display = "block";
  const surface = document.createElement("div");
  Object.assign(surface.style, { width: "100%", height: "100%", position: "relative", overflow: "hidden" });
  surface.appendChild(canvas);
  const card = inspector(surface, canvas);
  const audio = soundtrack();

  const controls = mapControls(ctx, surface, canvas, card);

  return {
    element: surface,
    setProp(name, value) {
      if (name === "inspection") card.set(value);
      if (name === "audio") audio.set(value);
      if (name === "active") controls.activate(value);
      if (name === "targeting") controls.target(value);
      if (name === "panning") controls.pan(value);
    },
    destroy() {
      controls.destroy();
      audio.destroy();
    },
  };
}
