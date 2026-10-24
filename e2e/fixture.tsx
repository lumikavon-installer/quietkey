/** Browser QA only. This entry is never included by the production Vite build. */
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "../src/App";
import { VaultSession } from "../src/session";
import { FixtureBridge } from "../src/test/fixture";
import "../src/styles.css";
const bridge = new FixtureBridge();
if (new URLSearchParams(location.search).get("welcome") === "1")
  bridge.exists = false;
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App session={new VaultSession(bridge)} />
  </StrictMode>,
);
