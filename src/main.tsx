import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { HudApp } from "@/windows/hud/HudApp";
import { MainApp } from "@/windows/main/MainApp";

const params = new URLSearchParams(window.location.search);
const isHudWindow = params.get("window") === "hud";

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isHudWindow ? <HudApp /> : <MainApp />}</StrictMode>,
);
