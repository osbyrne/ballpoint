import "./base.css";
import { Effect, Layer } from "effect";
import { BrowserHost } from "effect/ui/html";
import { App } from "./App.ts";

const container = document.getElementById("app");
if (!container) {
  throw new Error("Missing #app mount container");
}

Effect.runFork(
  Layer.launch(
    BrowserHost.mount(App, { initialPath: window.location.pathname }, container),
  ),
);
