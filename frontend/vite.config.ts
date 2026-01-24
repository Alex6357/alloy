import { defineConfig } from "vite";
import solidPlugin from "vite-plugin-solid";

export default defineConfig({
  plugins: [
    solidPlugin({
      solid: {
        moduleName: "~/alloy/renderer",
        generate: "universal",
      },
    }),
  ],
  build: {
    target: "es2020",
    minify: false,
    lib: {
      entry: "src/app.tsx",
      name: "AlloyApp",
      formats: ["es", "iife"],
      fileName: (format) => `alloy-quickjs.${format === "es" ? "mjs" : "js"}`,
    },
  },
  resolve: {
    alias: {
      "~": new URL("./src", import.meta.url).pathname,
    },
  },
});
