import "./base.css";
import { Effect, Layer } from "effect";
import { BrowserHost } from "effect/ui/html";
import { App } from "./App.ts";
import { BallpointCanvasController } from "./ballpointHost.ts";

const container = document.getElementById("app");
if (!container) {
  throw new Error("Missing #app mount container");
}

const canvasController = new BallpointCanvasController();

const syncLiveCanvas = () => {
  const canvas = container.querySelector<HTMLCanvasElement>("canvas[data-ballpoint-wasm]");
  const url = canvas?.dataset.ballpointWasm || null;
  canvasController.attach(canvas, url);
};

const observer = new MutationObserver(() => {
  syncLiveCanvas();
});
observer.observe(container, {
  childList: true,
  subtree: true,
  attributes: true,
  attributeFilter: ["data-ballpoint-wasm"],
});

Effect.runFork(
  Layer.launch(
    BrowserHost.mount(App, { initialPath: window.location.pathname }, container),
  ),
);

queueMicrotask(syncLiveCanvas);
