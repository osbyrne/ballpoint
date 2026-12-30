import stylex from "@stylexjs/unplugin";
import { defineConfig } from "vite";

export default defineConfig({
  base: "/ballpoint/",
  plugins: [
    stylex.vite({
      useCSSLayers: true,
    }),
  ],
  build: {
    outDir: "dist/ballpoint",
    emptyOutDir: true,
  },
});
