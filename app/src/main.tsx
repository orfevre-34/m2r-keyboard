import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { App } from "./App";
import { HudView } from "./views/HudView";
import { OsdView } from "./views/OsdView";
import { installRangeWheelSupport } from "./rangeWheel";
import { installStripWheelSupport } from "./stripWheel";

installRangeWheelSupport();
installStripWheelSupport();

const mode = new URLSearchParams(window.location.search).get("mode");
const rootView = mode === "hud" ? <HudView /> : mode === "osd" ? <OsdView /> : <App />;

createRoot(document.getElementById("root")!).render(<StrictMode>{rootView}</StrictMode>);
