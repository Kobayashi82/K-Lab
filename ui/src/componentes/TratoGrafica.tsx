import * as api from "../api";
import type { Ficha, Trato } from "../api";
import { useKLab } from "../estado";
import { memoria } from "../formato";

const RATOS = [0, 5, 10, 30, 60, 120];
const rato = (m: number) => (m === 0 ? "Nunca" : m < 60 ? `${m} minutos` : m === 60 ? "1 hora" : `${m / 60} horas`);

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
      <div className="ajuste-fila campo">
        <span>
          Liberar sin uso
          <small>{soltar}</small>
        </span>
        <select value={trato.liberar_min} aria-label="Liberar sin uso" onChange={(e) => cambiar({ liberar_min: Number(e.target.value) || null })}>
          {[...new Set([...RATOS, trato.liberar_min])]
            .sort((a, b) => a - b)
            .map((m) => (
              <option key={m} value={m}>
                {rato(m)}
              </option>
            ))}
        </select>
      </div>
    </div>
  );
}
