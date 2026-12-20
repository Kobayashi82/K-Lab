import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Con K-Lab abierto, la web de desarrollo usa sus datos. KLAB_API: otro, como una copia de pruebas.
const programa = process.env.KLAB_API ?? "http://127.0.0.1:7120";
export default defineConfig({ plugins: [react()], clearScreen: false, server: { port: 1431, strictPort: true, proxy: { "/api": programa, "/sandbox": programa } } });
