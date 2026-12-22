import stylex from "@stylexjs/unplugin";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    stylex.vite({
      useCSSLayers: true,
    }),
  ],
  build: {
    outDir: "dist",
    emptyOutDir: true,
  },
});
