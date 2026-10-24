import { defineConfig } from "@playwright/test";
const port = Number(process.env.QUIETKEY_E2E_PORT ?? "1420");
if (!Number.isInteger(port) || port < 1024 || port > 65535) {
  throw new Error(
    "QUIETKEY_E2E_PORT must be an integer between 1024 and 65535.",
  );
}
const baseURL = `http://127.0.0.1:${port}`;
export default defineConfig({
  testDir: "e2e",
  use: {
    baseURL,
    launchOptions: {
      chromiumSandbox: true,
      ...(process.env.CHROMIUM_PATH
        ? { executablePath: process.env.CHROMIUM_PATH }
        : {}),
    },
  },
  webServer: {
    command: `npm run dev -- --port ${port}`,
    url: baseURL,
    reuseExistingServer: !process.env.CI,
  },
});
