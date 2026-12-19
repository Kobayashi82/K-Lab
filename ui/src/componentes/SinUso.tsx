import * as api from "../api";
import type { Ficha, Reposo } from "../api";
import { useKLab } from "../estado";
import Rato, { rato } from "./Rato";

/** Cuándo suelta su modelo y cuándo se cierra un motor: lo general, o lo suyo. */
export default function SinUso({ p, reposo }: { p: Ficha; reposo: Reposo }) {
  const { foto, hacer, refrescar } = useKLab();
  if (!foto) return null;
  const cambiar = (c: Parameters<typeof api.cambiar>[1]) => hacer("No se pudo cambiar", () => api.cambiar(p.id, c)).then(refrescar);
  return (
    <div className="ajustes-form">
      {p.pasarela ? (
        <div className="ajuste-fila campo">
          <span>
            Descargar el modelo<small>Cada modelo tiene el suyo, en «Modelos que sirve».</small>
          </span>
        </div>
      ) : (
        <div className="ajuste-fila campo">
          <span>
            Descargar el modelo<small>{p.voz && !p.voz.recurso ? "Deja libre su RAM, sin cerrarlo." : "Deja libre la gráfica, sin cerrarlo."}</small>
          </span>
          <Rato valor={reposo.descargar_min} general={foto.sin_uso.descargar_min} poner={(v) => cambiar({ liberar_min: v })} titulo="Descargar el modelo" />
        </div>
      )}
      <div className="ajuste-fila campo">
        <span>
          Cerrarlo<small>{!p.ahora.encendido ? "Solo si lo abre K-Lab porque lo pide un programa." : reposo.de_klab ? (reposo.esta_vez ? `Esta vez, tras ${rato(reposo.esta_vez)} sin uso: se pidió al abrirlo.` : "Se cerrará solo.") : "Lo has abierto tú: no se cerrará solo."}</small>
        </span>
        <Rato valor={reposo.cerrar_min} general={foto.sin_uso.cerrar_min} poner={(v) => cambiar({ cerrar_min: v })} titulo="Cerrarlo" />
      </div>
    </div>
  );
}
