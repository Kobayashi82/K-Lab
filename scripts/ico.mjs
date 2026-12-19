/** Un .ico con una imagen PNG por tamaño (Windows los admite así desde Vista). */
export function ico(pngs) {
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
