import { tanstackStart } from "@tanstack/react-start/plugin/vite";

import tailwindcss from "@tailwindcss/vite";
import viteReact from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// TanStack Start in SPA/static mode (docs/adr/0001-frontend-spa-static-rendering.md):
// `vite build` prerenders one HTML shell and emits static files only. Any static
// server or CDN that falls back to `index.html` can serve `dist/client`.
export default defineConfig({
  // Brand assets are served exactly as shipped in `assets/brand/`, never copied or redrawn.
  publicDir: "../assets/brand",
  resolve: { tsconfigPaths: true },
  server: { strictPort: true },
  preview: { strictPort: true },
  environments: {
    client: {
      build: {
        rolldownOptions: {
          output: {
            // React lives in its own long-lived chunk: it caches across releases and keeps every chunk small.
            codeSplitting: {
              groups: [
                { name: "react", test: /[\\/]node_modules[\\/](?:\.pnpm[\\/])?(?:react|react-dom|scheduler)[@\\/]/ },
              ],
            },
          },
        },
      },
    },
  },
  plugins: [
    tailwindcss(),
    tanstackStart({
      spa: {
        enabled: true,
        prerender: { outputPath: "/index.html", crawlLinks: false },
      },
    }),
    viteReact(),
  ],
});
