import { useEffect, useSyncExternalStore } from "react";
import { sandboxPartidas, type Partida, type QuePartida } from "./api";

// Las voces y las imágenes ya usadas, una sola lista para todo el que las enseña: la casilla de un caso y la ventana de elegir.
const listas: Partial<Record<QuePartida, Partida[]>> = {};
const oyentes = new Set<() => void>();
const oir = (f: () => void) => {
  oyentes.add(f);
  return () => void oyentes.delete(f);
};
const enCurso: Partial<Record<QuePartida, Promise<void>>> = {};

/** Vuelve a pedir la lista. */
export async function recordarPartida(que: QuePartida) {
  listas[que] = await sandboxPartidas(que);
  oyentes.forEach((f) => f());
}

/** La lista; nada hasta que llega. Se pide al empezar a enseñarla, una vez aunque la pidan varios a la vez. */
export function usePartidas(que: QuePartida): Partida[] | null {
  const l = useSyncExternalStore(oir, () => listas[que]);
  useEffect(() => {
    enCurso[que] ??= recordarPartida(que)
      .catch(() => {})
      .finally(() => delete enCurso[que]);
  }, [que]);
  return l ?? null;
}
