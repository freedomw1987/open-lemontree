import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// 開發時把 API 請求代理到本機 Rust API（預設 localhost:8080；
// 若 8080 被佔用，可設 API_PROXY_TARGET=http://localhost:8090 npm run dev）。
const apiTarget = process.env.API_PROXY_TARGET ?? "http://localhost:8080";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    port: 5173,
    proxy: {
      "/health": apiTarget,
      "/api": apiTarget,
      "/api-docs": apiTarget,
      "/docs": apiTarget,
    },
  },
  build: {
    outDir: "dist",
    sourcemap: false,
  },
});
