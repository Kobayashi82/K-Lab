import * as api from "../api";
import type { Ficha, Trato } from "../api";
import { useKLab } from "../estado";
import { memoria } from "../formato";
import Rato from "./Rato";

/** Qué hace K-Lab con este programa cuando la gráfica se llena. */
export default function TratoGrafica({ p, trato }: { p: Ficha; trato: Trato }) {
  const { hacer } = useKLab();
  const cambiar = (c: Parameters<typeof api.cambiar>[1]) => hacer("No se pudo cambiar", () => api.cambiar(p.id, c));
  const soltar = p.suelta ? "Descarga sus modelos, sin cerrarlo." : "Lo cierra.";
  return (
    <div className="ajustes-form">
      <div className="ajuste-fila campo">
        <span>
          Ocupa
          <small>Lo más de sus últimas cargas.</small>
        </span>
        <strong className="num">{trato.pico ? memoria(trato.pico) : "sin medir"}</strong>
      </div>
      <div className="ajuste-fila campo">
        <span>
          Prioridad
          <small>Si falta sitio, lo de menos prioridad que no se usa se libera solo; lo demás se pregunta.</small>
        </span>
        <select value={trato.prioridad} aria-label="Prioridad" onChange={(e) => cambiar({ prioridad: e.target.value === "normal" ? null : (e.target.value as Trato["prioridad"]) })}>
          <option value="alta">Alta</option>
          <option value="normal">Normal</option>
          <option value="baja">Baja</option>
        </select>
      </div>
      {/* Los que abre K-Lab lo tienen en «Sin usar». */}
      {!p.reposo && (
        <div className="ajuste-fila campo">
          <span>
            Liberar sin uso
            <small>{soltar}</small>
          </span>
          <Rato valor={trato.liberar_min} poner={(v) => cambiar({ liberar_min: v || null })} titulo="Liberar sin uso" />
        </div>
      )}
    </div>
  );
}
