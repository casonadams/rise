const DRAG_THRESHOLD = 6;
const PAN_STEP = 36;

export function createHost(player) {
  player.registerComponent("rise.viewport", (ctx) => makeViewport(ctx));
  return {
    call(name) {
      throw new Error(`unknown host call: ${name}`);
    },
  };
}

function makeViewport(ctx) {
  const canvas = document.createElement("canvas");
  canvas.id = "rise-viewport";
  canvas.style.width = "100%";
  canvas.style.height = "100%";
  canvas.style.display = "block";
  canvas.style.cursor = "crosshair";

  let panDrag = null;
  let boxDrag = null;

  const localPos = (e) => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  canvas.addEventListener("contextmenu", (e) => e.preventDefault());

  canvas.addEventListener("mousedown", (e) => {
    const pos = localPos(e);
    if (e.button === 1 || (e.button === 0 && e.shiftKey)) {
      panDrag = pos;
      return;
    }
    if (e.button === 0) {
      boxDrag = { x0: pos.x, y0: pos.y, x1: pos.x, y1: pos.y };
      return;
    }
    ctx.emit("click", { x: pos.x, y: pos.y, button: e.button });
  });

  canvas.addEventListener("mousemove", (e) => {
    const pos = localPos(e);
    if (panDrag) {
      ctx.emit("pan", { dx: pos.x - panDrag.x, dy: pos.y - panDrag.y });
      panDrag = pos;
      return;
    }
    if (boxDrag) {
      boxDrag.x1 = pos.x;
      boxDrag.y1 = pos.y;
      if (dragDistance(boxDrag) >= DRAG_THRESHOLD) {
        ctx.emit("box_preview", boxDrag);
      }
      return;
    }
    ctx.emit("hover", pos);
  });

  const onMouseUp = () => {
    panDrag = null;
    if (!boxDrag) return;
    const rect = boxDrag;
    boxDrag = null;
    if (dragDistance(rect) >= DRAG_THRESHOLD) {
      ctx.emit("box_select", rect);
    } else {
      ctx.emit("click", { x: rect.x1, y: rect.y1, button: 0 });
    }
  };

  const onKeyDown = (e) => handleKey(ctx, e);

  window.addEventListener("mouseup", onMouseUp);
  window.addEventListener("keydown", onKeyDown);

  canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      ctx.emit("zoom", { delta: e.deltaY });
    },
    { passive: false }
  );

  return {
    element: canvas,
    setProp() {},
    destroy() {
      window.removeEventListener("mouseup", onMouseUp);
      window.removeEventListener("keydown", onKeyDown);
    },
  };
}

function dragDistance(rect) {
  return Math.hypot(rect.x1 - rect.x0, rect.y1 - rect.y0);
}

function handleKey(ctx, e) {
  if (e.target && (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA")) {
    return;
  }
  const pans = {
    KeyW: [0, PAN_STEP],
    ArrowUp: [0, PAN_STEP],
    KeyS: [0, -PAN_STEP],
    ArrowDown: [0, -PAN_STEP],
    KeyA: [PAN_STEP, 0],
    ArrowLeft: [PAN_STEP, 0],
    KeyD: [-PAN_STEP, 0],
    ArrowRight: [-PAN_STEP, 0],
  };
  const delta = pans[e.code];
  if (delta) {
    ctx.emit("pan", { dx: delta[0], dy: delta[1] });
  } else if (e.code === "Escape") {
    ctx.emit("cancel", {});
  }
}
