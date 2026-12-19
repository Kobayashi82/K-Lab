// El logo de K-Lab: una K en dos piezas. Genera todo lo que lo usa: la ventana y la bandeja (app\icons), la web y la pestaña
// (ui\public) y, por el icon.ico, las carpetas de Windows (K-Lab lo pone al revisar el entorno).
//
//   node scripts\logo.mjs

import { createRequire } from "node:module";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { ico } from "./ico.mjs";

const { Resvg } = createRequire(new URL("../ui/package.json", import.meta.url))("@resvg/resvg-js");

/** En pequeño va sin margen, sin borde y con la K más grande, para que se lea. */
function svg(s) {
  const chico = s <= 24;
  const placa = chico ? `<rect width="128" height="128" rx="26" fill="url(#fondo)"/>` : `<rect x="5" y="5" width="118" height="118" rx="28" fill="url(#fondo)" stroke="#39435c" stroke-width="2"/>`;
  const escala = chico ? 1.28 : 1.06;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${s}" height="${s}" viewBox="0 0 128 128">
  <defs>
    <linearGradient id="fondo" x1="0" y1="0" x2="0.3" y2="1"><stop offset="0" stop-color="#232a3b"/><stop offset="1" stop-color="#0e1118"/></linearGradient>
    <linearGradient id="palo" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#a78bfa"/><stop offset="1" stop-color="#6d4ff0"/></linearGradient>
    <linearGradient id="brazos" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2dd4bf"/><stop offset="1" stop-color="#38bdf8"/></linearGradient>
  </defs>
  ${placa}
  <g transform="translate(64 64) scale(${escala}) translate(-68 -64)">
    <rect x="34" y="30" width="17" height="68" rx="6" fill="url(#palo)"/>
    <path d="M60 64 84.5 32.4A6 6 0 0 1 89.200 30H97a4.500 4.500 0 0 1 3.500 7.300L80 64l20.500 26.700A4.500 4.500 0 0 1 97 98h-7.800a6 6 0 0 1-4.700-2.400Z" fill="url(#brazos)"/>
  </g>
</svg>
`;
}

const png = (s) => new Resvg(svg(s)).render().asPng();
const poner = (ruta, datos) => writeFileSync(fileURLToPath(new URL(`../${ruta}`, import.meta.url)), datos);
poner("recursos/logo.svg", svg(128));
poner("app/icons/32x32.png", png(32));
poner("app/icons/128x128.png", png(128));
poner("app/icons/icon.png", png(512));
// Tauri coge el primero para la ventana y la bandeja.
poner("app/icons/icon.ico", ico([32, 16, 20, 24, 40, 48, 64, 256].map((s) => [s, png(s)])));
poner("ui/public/icono.png", png(128));
