import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri attend un port fixe en développement ; `KEEGAN_API` (ex. http://127.0.0.1:7878)
// permet d'utiliser l'interface dans un navigateur avec `keegan-serve`.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: "es2022", chunkSizeWarningLimit: 1500 },
});
