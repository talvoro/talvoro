import { defineConfig } from "vitest/config";

// Unit tests run in Node without the Start plugin; the browser behaviour is covered by Playwright.
export default defineConfig({
  resolve: { tsconfigPaths: true },
  test: {
    environment: "node",
    include: ["src/**/*.test.ts", "tests/**/*.test.ts"],
  },
});
