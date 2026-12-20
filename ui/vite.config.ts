import react from "@vitejs/plugin-react";
import type { AtRule, Plugin } from "postcss";
import { defineConfig } from "vite";

// Con K-Lab abierto, la web de desarrollo usa sus datos. KLAB_API: otro, como una copia de pruebas.
const programa = process.env.KLAB_API ?? "http://127.0.0.1:7120";

const RATON = "(hover: hover)";
/** Los `:hover`, solo con ratón: en una pantalla táctil se quedan puestos después de pulsar, como si el botón siguiera elegido. */
const hoverConRaton: Plugin = {
  postcssPlugin: "hover-con-raton",
  Once(hoja, { atRule }) {
    hoja.walkRules(/:hover/, (r) => {
      // Los que ya van en su sitio: el recorrido también pasa por lo que se añade.
      if (r.parent?.type === "atrule" && (r.parent as AtRule).params === RATON) return;
      const con = r.selectors.filter((x) => x.includes(":hover"));
      const sin = r.selectors.filter((x) => !x.includes(":hover"));
      const media = atRule({ name: "media", params: RATON });
      media.append(r.clone({ selectors: con }));
      r.after(media);
      if (sin.length) r.selectors = sin;
      else r.remove();
    });
  },
};

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  css: { postcss: { plugins: [hoverConRaton] } },
  server: { port: 1431, strictPort: true, proxy: { "/api": programa, "/sandbox": programa } },
});
