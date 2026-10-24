import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { QuickAccess } from "./QuickAccess";
import "./styles.css";
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {new URLSearchParams(window.location.search).get("window") ===
    "quick-search" ? (
      <QuickAccess />
    ) : (
      <App />
    )}
  </StrictMode>,
);
