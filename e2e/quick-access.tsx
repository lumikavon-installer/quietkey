/** Browser QA only; never included by the production Vite entrypoint. */
import { createRoot } from "react-dom/client";
import { QuickAccess } from "../src/QuickAccess";
import { FixtureBridge } from "../src/test/fixture";
import "../src/styles.css";

const bridge = new FixtureBridge();
const params = new URLSearchParams(location.search);
bridge.hooks.set("quick_status", async () => ({
  visible: true,
  authenticated: false,
  exists: true,
}));
bridge.hooks.set("gesture_status", async () => ({
  enabled: false,
  pinEnabled: params.has("pin"),
}));
bridge.hooks.set("quick_authenticate", async () => null);
bridge.hooks.set("quick_window", async () => null);
bridge.hooks.set("quick_copy", async () => null);
bridge.hooks.set("quick_entry_notes", async () => "Fictional entry notes");
bridge.hooks.set("quick_open_url", async () => null);
bridge.hooks.set("quick_search", async (request) => ({
  entries: (request as { query: string }).query
    ? Array.from({ length: 20 }, (_, index) => ({
        id: `fictional-${index}`,
        title: `Fictional mail ${index + 1}`,
        username: "qa@example.invalid",
        url: "https://example.invalid",
        group: "Fictional QA",
      }))
    : [],
  total: (request as { query: string }).query ? 20 : 0,
  theme: "light",
}));
createRoot(document.getElementById("root")!).render(
  <QuickAccess bridge={bridge} />,
);
