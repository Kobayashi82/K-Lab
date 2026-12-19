import { Play, Search } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import type { ModeloSandbox } from "../api";
import { useKLab } from "../estado";
import { bytes, plural } from "../formato";
import CajaTexto from "./CajaTexto";
import { Boton } from "./comunes";

/** Qué modelos pasan la prueba, y los que carga el Sandbox, si en la gráfica o en la CPU. */
export default function ElegirModelos({ id, hechos, onCerrar, onEmpezada }: { id: string; hechos: string[]; onCerrar: () => void; onEmpezada: () => void }) {
  const { hacer } = useKLab();
  const [lista, setLista] = useState<ModeloSandbox[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [buscar, setBuscar] = useState("");
  const [elegidos, setElegidos] = useState<Record<string, "grafica" | "cpu">>({});
  const [enviando, setEnviando] = useState(false);
  useEffect(() => {
    api.sandboxModelos().then(setLista, (e) => setError(String((e as Error).message ?? e)));
  }, []);
  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && onCerrar();
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [onCerrar]);

  const n = Object.keys(elegidos).length;
  const alternar = (c: string) =>
    setElegidos((x) => {
      const { [c]: ya, ...resto } = x;
      return ya ? resto : { ...x, [c]: "grafica" };
    });
  const empezar = async () => {
    setEnviando(true);
    const bien = await hacer("No se pudo empezar", () => api.sandboxPasar(id, Object.entries(elegidos).map(([clave, donde]) => ({ clave, donde }))));
    setEnviando(false);
    if (bien) onEmpezada();
  };
  const grupo = (titulo: string, ayuda: string, l: ModeloSandbox[]) =>
    l.length > 0 && (
      <>
        <h4>
          {titulo} <small>{ayuda}</small>
        </h4>
        <ul className="desc-lista">
          {l.map((m) => {
            const donde = elegidos[m.clave];
            return (
              <li key={m.clave} className="sb-elegir">
                <label title={m.clave.replace(/^\w+:/, "")}>
                  <input type="checkbox" checked={!!donde} onChange={() => alternar(m.clave)} />
                  <span className="desc-nombre">{m.nombre}</span>
                  {hechos.some((h) => h.startsWith(`${m.clave}|`)) && <span className="chip chip-verde">ya probado</span>}
                  {m.bytes != null && <span className="num">{bytes(m.bytes)}</span>}
                </label>
                {m.clave.startsWith("gguf:") && donde && (
                  <span className="segmentos">
                    {(["grafica", "cpu"] as const).map((d) => (
                      <button key={d} type="button" className={donde === d ? "activo" : undefined} onClick={() => setElegidos((x) => ({ ...x, [m.clave]: d }))}>
                        {d === "cpu" ? "CPU" : "Gráfica"}
                      </button>
                    ))}
                  </span>
                )}
              </li>
            );
          })}
        </ul>
      </>
    );
  const t = buscar.trim().toLowerCase();
  const vistos = (lista ?? []).filter((m) => !t || m.nombre.toLowerCase().includes(t));
  const conGrafica = Object.entries(elegidos).some(([c, d]) => d === "grafica" || c.startsWith("swap:"));

  return (
    <div className="velo" onMouseDown={onCerrar}>
      <div className="dialogo ancho desc" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-modal aria-label="Probar modelos">
        <h3>Probar modelos</h3>
        <CajaTexto icono={Search} valor={buscar} onValor={setBuscar} placeholder="Buscar" autoFocus />
        {error && <p className="rojo">{error}</p>}
        <div className="sb-modelos">
          {grupo("Archivos", "los carga el Sandbox con llama.cpp", vistos.filter((m) => m.clave.startsWith("gguf:")))}
          {grupo("Llama-Swap", "con la configuración que usan los programas", vistos.filter((m) => m.clave.startsWith("swap:")))}
        </div>
        {conGrafica && <p className="tenue act-nota">Espera su turno y ocupa la gráfica entera: se descarga lo que haya cargado. Si otro programa la necesita, se la deja y luego repite ese modelo.</p>}
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cancelar
          </Boton>
          <Boton icono={Play} tipo="primario" disabled={!n || enviando} onClick={empezar}>
            {n ? `Probar ${plural(n, "modelo", "modelos")}` : "Elige alguno"}
          </Boton>
        </div>
      </div>
    </div>
  );
}
