// Genera los iconos de las carpetas de E:\K-Lab (recursos\carpetas\<nombre>.ico) con el estilo de la interfaz: el
// glifo de Lucide de la categoría, en su color, sobre un recuadro redondeado oscuro teñido de ese color.
//
//   node scripts\iconos.mjs
//
// Usa los paquetes de ui\node_modules (lucide-react, react-dom y @resvg/resvg-js). Los colores y glifos de las
// categorías son los de ui\src\categorias.ts: si cambian allí, cambiarlos aquí y volver a generarlos.

import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const require = createRequire(new URL("../ui/package.json", import.meta.url));
const { createElement } = require("react");
const { renderToStaticMarkup } = require("react-dom/server");
const lucide = require("lucide-react");
const { Resvg } = require("@resvg/resvg-js");

const ICONOS = {
  texto: ["MessageSquareText", "#8b7cf6"],
  audio: ["Music", "#ec6fa8"],
  imagen: ["Image", "#f59e5b"],
  voz: ["AudioLines", "#38bdf8"],
  motores: ["Cpu", "#a3b1c6"],
  modelos: ["Boxes", "#2dd4bf"],
  cache: ["Zap", "#facc15"],
  sandbox: ["FlaskConical", "#34d399"],
  candidatos: ["PackagePlus", "#34d399"],
  resultados: ["ChartColumn", "#34d399"],
};

const FONDO = "#141821"; // --superficie de la interfaz
const TAMANOS = [16, 20, 24, 32, 40, 48, 64, 256];

function mezcla(a, b, t) {
  const n = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const [x, y] = [n(a), n(b)];
  return "#" + x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, "0")).join("");
}

function svg(glifo, color, s) {
  // En tamaños pequeños, menos margen y trazo más grueso para que se lea.
  const margen = s <= 24 ? 0 : s * 0.04;
  const lado = s - margen * 2;
  const radio = lado * 0.22;
  const borde = Math.max(1, s / 64);
  const g = lado * (s <= 20 ? 0.7 : 0.6);
  const trazo = s <= 16 ? 2.7 : s <= 24 ? 2.4 : s <= 40 ? 2.2 : 2;
  const icono = renderToStaticMarkup(createElement(lucide[glifo], { size: g, color, strokeWidth: trazo, absoluteStrokeWidth: false }))
    .replace("<svg ", `<svg x="${(s - g) / 2}" y="${(s - g) / 2}" `);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${s}" height="${s}" viewBox="0 0 ${s} ${s}">
    <rect x="${margen + borde / 2}" y="${margen + borde / 2}" width="${lado - borde}" height="${lado - borde}" rx="${radio}"
      fill="${mezcla(FONDO, color, 0.16)}" stroke="${mezcla(FONDO, color, 0.4)}" stroke-width="${borde}"/>
    ${icono}
  </svg>`;
}

/** Un .ico con una imagen PNG por tamaño (Windows los admite así desde Vista). */
function ico(pngs) {
  const cab = Buffer.alloc(6 + 16 * pngs.length);
  cab.writeUInt16LE(0, 0);
  cab.writeUInt16LE(1, 2);
  cab.writeUInt16LE(pngs.length, 4);
  let pos = cab.length;
  pngs.forEach(([s, png], i) => {
    const o = 6 + 16 * i;
    cab.writeUInt8(s >= 256 ? 0 : s, o);
    cab.writeUInt8(s >= 256 ? 0 : s, o + 1);
    cab.writeUInt16LE(1, o + 4); // planos
    cab.writeUInt16LE(32, o + 6); // bits por píxel
    cab.writeUInt32LE(png.length, o + 8);
    cab.writeUInt32LE(pos, o + 12);
    pos += png.length;
  });
  return Buffer.concat([cab, ...pngs.map(([, p]) => p)]);
}

const destino = fileURLToPath(new URL("../recursos/carpetas/", import.meta.url));
mkdirSync(destino, { recursive: true });
for (const [nombre, [glifo, color]] of Object.entries(ICONOS)) {
  const pngs = TAMANOS.map((s) => [s, new Resvg(svg(glifo, color, s), { fitTo: { mode: "original" } }).render().asPng()]);
  writeFileSync(destino + nombre + ".ico", ico(pngs));
  if (process.argv[2]) for (const [s, p] of pngs) writeFileSync(`${process.argv[2]}/${nombre}-${s}.png`, p); // para revisarlos
  console.log(nombre);
}
