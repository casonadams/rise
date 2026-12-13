function toggleFullscreen(page) {
  return page.fullscreenElement
    ? page.exitFullscreen()
    : page.documentElement.requestFullscreen();
}

export async function fullscreenShortcut(event, ctx) {
  if (event.key !== "Enter" || event.ctrlKey || event.metaKey || !document.fullscreenEnabled) return;
  event.preventDefault();
  if (event.repeat) return;
  try {
    await toggleFullscreen(document);
  } catch {
    ctx.emit("fullscreen_blocked", {});
  }
}

export function fullscreenButton() {
  const button = document.createElement("button");
  button.type = "button";
  Object.assign(button.style, {
    width: "100%", height: "100%", borderRadius: "4px", border: "1px solid #467073",
    background: "#173a3d", color: "#fff5dd", cursor: "pointer", font: "600 14px system-ui",
  });
  function update() {
    button.disabled = !document.fullscreenEnabled;
    if (button.disabled) {
      button.style.cursor = "default";
      button.textContent = "Full screen unavailable in this browser";
      return;
    }
    const label = document.fullscreenElement ? "Exit full screen" : "Enter full screen";
    button.textContent = matchMedia("(pointer: fine)").matches ? label + "    ·    Alt+Enter" : label;
  }
  button.onclick = async () => {
    try {
      await toggleFullscreen(document);
    } catch {
      button.textContent = "Full screen blocked. Try the browser menu.";
    }
  };
  update();
  document.addEventListener("fullscreenchange", update);
  return {
    element: button,
    setProp() {},
    destroy() {
      document.removeEventListener("fullscreenchange", update);
      button.onclick = null;
    },
  };
}
