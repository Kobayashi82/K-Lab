import type { PointerEvent } from "react";

/** Dónde mira la lupa, de 0 a 1 en cada lado, y cuántas veces amplía. El mismo sitio para todas las imágenes de un caso. */
export interface Lupa {
  x: number;
  y: number;
  veces: number;
}

export const estiloLupa = (l: Lupa | null): React.CSSProperties | undefined => (l && l.veces > 1 ? { transform: `scale(${l.veces})`, transformOrigin: `${l.x * 100}% ${l.y * 100}%` } : undefined);

/** El punto de un recuadro al que se apunta. */
export function aDonde(e: PointerEvent<HTMLElement>): { x: number; y: number } {
  const r = e.currentTarget.getBoundingClientRect();
  const entre = (v: number) => Math.min(1, Math.max(0, v));
  return { x: entre((e.clientX - r.left) / r.width), y: entre((e.clientY - r.top) / r.height) };
}

/** Una imagen con la lupa del caso encima: al moverse por una, todas enseñan el mismo trozo. */
export default function ImagenLupa({ src, alt, lupa, onMover }: { src: string; alt: string; lupa: Lupa | null; onMover: (donde: { x: number; y: number }) => void }) {
  const mover = (e: PointerEvent<HTMLElement>) => lupa && onMover(aDonde(e));
  return (
    <div className={lupa ? "sb-imagen con-lupa" : "sb-imagen"} onPointerMove={mover} onPointerDown={mover}>
      <img src={src} alt={alt} loading="lazy" draggable={false} style={estiloLupa(lupa)} />
    </div>
  );
}
