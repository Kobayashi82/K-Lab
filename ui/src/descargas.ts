import type { EstadoModelos, Trabajo } from "./api";

export type TrabajoModelo = Trabajo & { nombre: string; url: string };

/** Las bajadas de modelos nuevos, aparte de las actualizaciones de los que ya hay. */
export const esDescarga = (t: Trabajo) => t.que.startsWith("Descargar ");

/** Cuánto va, de 0 a 100, entre todas las que se sabe lo que ocupan. Nada, si no hay ninguna en marcha que lo diga. */
export function cuantoVa(m: EstadoModelos): number | null {
  const l = Object.values(m.trabajos).flatMap((t) => (t.fin === null && t.progreso ? [t.progreso] : []));
  const total = l.reduce((s, p) => s + p.total, 0);
  return total ? Math.min(100, (100 * l.reduce((s, p) => s + p.hecho, 0)) / total) : null;
}
