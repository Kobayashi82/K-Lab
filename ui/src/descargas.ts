import type { EstadoModelos, Trabajo } from "./api";
import { bytes, duracion } from "./formato";

export type TrabajoModelo = Trabajo & { nombre: string; url: string };

/** Las bajadas de modelos nuevos, aparte de las actualizaciones de los que ya hay. */
export const esDescarga = (t: Trabajo) => t.que.startsWith("Descargar ");

/** Cuánto va, de 0 a 100, entre todas las que se sabe lo que ocupan. Nada, si no hay ninguna en marcha que lo diga. */
export function cuantoVa(m: EstadoModelos): number | null {
  const l = Object.values(m.trabajos).flatMap((t) => (t.fin === null && t.progreso ? [t.progreso] : []));
  const total = l.reduce((s, p) => s + p.total, 0);
  return total ? Math.min(100, (100 * l.reduce((s, p) => s + p.hecho, 0)) / total) : null;
}

/** «120 MB de 596 MB · 8 MB/s · faltan 59 s». */
export function comoVa(t: Trabajo): string {
  const p = t.progreso;
  if (!p) return t.paso;
  const falta = p.velocidad > 0 ? ` · ${bytes(p.velocidad)}/s · faltan ${duracion((p.total - p.hecho) / p.velocidad)}` : "";
  return `${bytes(p.hecho)} de ${bytes(p.total)}${falta}`;
}
