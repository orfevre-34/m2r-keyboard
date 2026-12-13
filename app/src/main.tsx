import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { App } from "./App";
import { HudView } from "./views/HudView";
import { installRangeWheelSupport } from "./rangeWheel";

installRangeWheelSupport();

const isHudMode = new URLSearchParams(window.location.search).get("mode") === "hud";

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isHudMode ? <HudView /> : <App />}</StrictMode>
);
