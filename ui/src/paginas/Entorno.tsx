import { CheckCircle2, CircleAlert, RefreshCcw, RotateCw, Wrench, XCircle } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { Resultado } from "../api";
import { Boton, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";

const ICONO: Record<Resultado, React.ComponentType<{ size?: number }>> = { Bien: CheckCircle2, Arreglado: RotateCw, Mal: XCircle, Aviso: CircleAlert };
const TEXTO: Record<Resultado, string> = { Bien: "En orden", Arreglado: "Rehecho", Mal: "No cuadra", Aviso: "Aviso" };

export default function Entorno() {
  const { foto, hacer } = useKLab();
  const [ocupado, setOcupado] = useState(false);
  if (!foto) return null;
  const lista = foto.entorno;
  const grupos = [...new Set(lista.map((c) => c.grupo))];
  const cuenta = (r: Resultado) => lista.filter((c) => c.resultado === r).length;
  const correr = async (arreglar: boolean) => {
    setOcupado(true);
    await hacer(arreglar ? "No se pudo arreglar" : "No se pudo revisar", () => api.entorno(arreglar), arreglar ? "Entorno revisado y arreglado" : "Entorno revisado");
    setOcupado(false);
  };

  return (
    <div className="pagina">
      <p className="pagina-texto">
        Lo que K-Lab necesita fuera de los programas, apuntado en <code>entorno.json</code>: junctions, variables de entorno y ajustes de otros programas. Se revisa al arrancar y se rehace lo
        que falte; una carpeta de verdad nunca se toca.
      </p>
      <div className="barra-acciones">
        <div className="resumen-chips">
          <span className="chip chip-verde">{cuenta("Bien") + cuenta("Arreglado")} en orden</span>
          {cuenta("Mal") > 0 && <span className="chip chip-rojo">{cuenta("Mal")} sin cuadrar</span>}
          {cuenta("Aviso") > 0 && <span className="chip chip-ambar">{cuenta("Aviso")} avisos</span>}
        </div>
        <Boton icono={RefreshCcw} disabled={ocupado} onClick={() => correr(false)}>
          Revisar
        </Boton>
        <Boton icono={Wrench} tipo="primario" disabled={ocupado} onClick={() => correr(true)}>
          Revisar y arreglar
        </Boton>
      </div>
      {lista.length === 0 && <Vacio icono={RefreshCcw} titulo="Revisando…" />}
      {grupos.map((g) => (
        <Panel key={g} titulo={g}>
          <div className="comprobaciones">
            {lista
              .filter((c) => c.grupo === g)
              .map((c) => {
                const Icono = ICONO[c.resultado];
                return (
                  <div key={c.que} className={`comprobacion ${c.resultado.toLowerCase()}`}>
                    <span className="comp-icono" title={TEXTO[c.resultado]}>
                      <Icono size={16} />
                    </span>
                    <div className="comp-cuerpo">
                      <code>{c.que}</code>
                      <span className="comp-detalle">{c.detalle}</span>
                      {c.motivo && <small>{c.motivo}</small>}
                    </div>
                  </div>
                );
              })}
          </div>
        </Panel>
      ))}
    </div>
  );
}
