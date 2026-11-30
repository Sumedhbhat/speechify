import "./bar.css";
import { api, events } from "./shared/api";
import { createBar } from "./features/bar";

const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
createBar(document.getElementById("bar")!, {
  api,
  events,
  frame: (callback) => requestAnimationFrame(callback),
  cancelFrame: (id) => cancelAnimationFrame(id),
  reducedMotion: () => motion.matches,
});
