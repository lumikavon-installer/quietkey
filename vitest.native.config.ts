import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
// Deliberately do not merge the normal suite's include array.
export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    setupFiles: ["src/test/setup.ts"],
    include: ["src/test/native-ui.verify.tsx"],
    maxWorkers: 1,
    testTimeout: 120000,
    hookTimeout: 20000,
  },
});
