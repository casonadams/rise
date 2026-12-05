export function createHost(player) {
  player.registerComponent("rise.viewport", (ctx) => {
    const canvas = document.createElement("canvas");
    canvas.id = "rise-viewport";
    canvas.style.width = "100%";
    canvas.style.height = "100%";
    canvas.style.display = "block";
    canvas.style.cursor = "crosshair";

    let dragging = false;
    let lastX = 0;
    let lastY = 0;

    const localPos = (e) => {
      const r = canvas.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top };
    };

    canvas.addEventListener("contextmenu", (e) => e.preventDefault());

    canvas.addEventListener("mousedown", (e) => {
      const pos = localPos(e);
      if (e.button === 1 || (e.button === 0 && e.shiftKey)) {
        dragging = true;
        lastX = pos.x;
        lastY = pos.y;
        return;
      }
      ctx.emit("click", { x: pos.x, y: pos.y, button: e.button });
    });

    canvas.addEventListener("mousemove", (e) => {
      if (!dragging) return;
      const pos = localPos(e);
      ctx.emit("pan", { dx: pos.x - lastX, dy: pos.y - lastY });
      lastX = pos.x;
      lastY = pos.y;
    });

    const stopDrag = () => {
      dragging = false;
    };
    window.addEventListener("mouseup", stopDrag);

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
        window.removeEventListener("mouseup", stopDrag);
      },
    };
  });

  return {
    call(name) {
      throw new Error(`unknown host call: ${name}`);
    },
  };
}
