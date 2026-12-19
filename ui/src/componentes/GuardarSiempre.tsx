import { useEffect } from "react";
import * as api from "../api";
import type { QuePartida } from "../api";
import { useKLab } from "../estado";
import { recordarPartida, usePartidas } from "../partidas";

/** La casilla de que lo añadido a un caso no se borre aunque deje de usarse. Con varias imágenes, vale para todas. */
export default function GuardarSiempre({ que, archivos }: { que: QuePartida; archivos: string[] }) {
  const { hacer } = useKLab();
  const lista = usePartidas(que);
  const suyas = archivos.map((a) => lista?.find((p) => p.archivo === a));
  // Una recién añadida aún no está en la lista.
  const falta = !!lista && suyas.some((p) => !p);
  useEffect(() => {
    if (falta) recordarPartida(que).catch(() => {});
  }, [falta, archivos.join(), que]);
  const todas = suyas.every((p) => p?.guardada);
  const cambiar = () =>
    hacer("No se pudo guardar", async () => {
      for (const p of suyas) if (p && p.guardada === todas) await api.sandboxPartida(que, { ...p, guardada: !todas });
      await recordarPartida(que);
    });
  return (
    <label className="sb-siempre" title="Se queda en «Ya usadas» aunque no la use ninguna prueba. Sin marcar, se borra un día después de que deje de usarse">
      <input type="checkbox" checked={todas} disabled={!lista || falta} onChange={cambiar} />
      Guardar siempre
    </label>
  );
}
