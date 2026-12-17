import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: "/portal/",
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 8192,
  },
});
