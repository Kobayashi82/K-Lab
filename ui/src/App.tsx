import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import type { Comprobacion, Ficha, Foto } from "./api";

type Pestana = "programas" | "entorno";

function hace(segundos: number | null): string {
  if (!segundos) return "";
  const s = Math.max(0, Date.now() / 1000 - segundos);
  if (s < 60) return "hace un momento";
  if (s < 3600) return `hace ${Math.round(s / 60)} min`;
  if (s < 86400) return `hace ${(s / 3600).toFixed(s < 36000 ? 1 : 0).replace(".", ",")} h`;
  return `hace ${Math.round(s / 86400)} días`;
}

function memoria(mb: number): string {
  return mb >= 1024 ? `${(mb / 1024).toFixed(1).replace(".", ",")} GB` : `${mb} MB`;
}

export default function App() {
  const [foto, setFoto] = useState<Foto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [pestana, setPestana] = useState<Pestana>("programas");
  const [ocupado, setOcupado] = useState<Record<string, boolean>>({});

  const leer = useCallback(async () => {
    try {
      setFoto(await api.foto());
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    leer();
    const t = setInterval(() => document.visibilityState === "visible" && leer(), 3000);
    return () => clearInterval(t);
  }, [leer]);

  useEffect(() => {
    if (!aviso) return;
    const t = setTimeout(() => setAviso(null), 6000);
    return () => clearTimeout(t);
  }, [aviso]);

  async function hacer(clave: string, f: () => Promise<unknown>) {
    setOcupado((o) => ({ ...o, [clave]: true }));
    try {
      await f();
      setTimeout(leer, 1500);
    } catch (e) {
      setAviso(String(e));
    } finally {
      setTimeout(() => setOcupado((o) => ({ ...o, [clave]: false })), 1500);
    }
  }

  const encendidos = foto?.programas.filter((p) => p.estado.encendido).length ?? 0;
  const malEntorno = foto?.entorno.filter((c) => c.resultado === "Mal").length ?? 0;

  return (
    <div className="app">
      <header>
        <div className="marca">
          <img src="/icono.png" alt="" />
          <span>K-Lab</span>
        </div>
        <nav>
          <button className={pestana === "programas" ? "activa" : ""} onClick={() => setPestana("programas")}>
            Programas {foto && <small>{encendidos} en marcha</small>}
          </button>
          <button className={pestana === "entorno" ? "activa" : ""} onClick={() => setPestana("entorno")}>
            Entorno {malEntorno > 0 && <small className="mal">{malEntorno} sin cuadrar</small>}
          </button>
        </nav>
        <div className="raiz" title="La carpeta de K-Lab">{foto?.raiz}</div>
      </header>

      {error && <div className="banda mal">{error}</div>}
      {foto && foto.errores.length > 0 && (
        <div className="banda mal">
          {foto.errores.map((e) => <div key={e}>{e}</div>)}
        </div>
      )}
      {!api.enVentana && <div className="banda info">Vista desde la red: solo se puede mirar. Encender y apagar, desde la ventana del PC.</div>}

      <main>
        {!foto && !error && <p className="vacio">Cargando…</p>}
        {foto && pestana === "programas" && <Programas foto={foto} ocupado={ocupado} hacer={hacer} />}
        {foto && pestana === "entorno" && <Entorno lista={foto.entorno} ocupado={!!ocupado.entorno} hacer={hacer} />}
      </main>

      {aviso && <div className="tostada" onClick={() => setAviso(null)}>{aviso}</div>}
    </div>
  );
}

function Programas({ foto, ocupado, hacer }: { foto: Foto; ocupado: Record<string, boolean>; hacer: (c: string, f: () => Promise<unknown>) => void }) {
  return (
    <>
      {foto.categorias.map((cat) => {
        const lista = foto.programas.filter((p) => p.categoria === cat);
        if (!lista.length) return null;
        return (
          <section key={cat}>
            <h2>{cat}</h2>
            <div className="rejilla">
              {lista.map((p) => <Tarjeta key={p.id} p={p} ocupado={ocupado} hacer={hacer} />)}
            </div>
          </section>
        );
      })}
    </>
  );
}

function Tarjeta({ p, ocupado, hacer }: { p: Ficha; ocupado: Record<string, boolean>; hacer: (c: string, f: () => Promise<unknown>) => void }) {
  const [variante, setVariante] = useState(0);
  const e = p.estado;
  const fuera = p.ruta.toLowerCase().includes("\\projectai\\");
  return (
    <article className={e.encendido ? "tarjeta encendida" : "tarjeta"}>
      <div className="cabeza">
        <span className={e.encendido ? "punto si" : "punto"} />
        <h3>{p.nombre}</h3>
        {p.propio && <span className="etiqueta">propio</span>}
        {fuera && <span className="etiqueta vieja" title={p.ruta}>en ProjectAI</span>}
      </div>
      {p.descripcion && <p className="desc">{p.descripcion}</p>}
      <div className="datos">
        {e.encendido ? (
          <>
            {e.puertos.length > 0 && <span>puerto {e.puertos.join(", ")}</span>}
            {e.procesos.length > 0 && <span title={e.procesos.map((x) => `${x.pid} ${x.exe}`).join("\n")}>{e.procesos.length} {e.procesos.length === 1 ? "proceso" : "procesos"}</span>}
            {e.memoria_mb > 0 && <span>{memoria(e.memoria_mb)}</span>}
            {e.desde && <span>{hace(e.desde)}</span>}
          </>
        ) : (
          <span className="apagado">apagado</span>
        )}
        {p.gpu.length > 0 && <span className="gpu" title="Recurso en GPU Swap">GPU: {p.gpu.join(", ")}</span>}
      </div>
      {p.avisos.length > 0 && (
        <ul className="avisos">
          {p.avisos.map((a) => <li key={a}>{a}</li>)}
        </ul>
      )}
      <div className="botones">
        {api.enVentana && p.arrancar.length > 0 && (
          <span className="arrancar">
            <button disabled={ocupado[`${p.id}:a`]} onClick={() => hacer(`${p.id}:a`, () => api.accion(p.id, "arrancar", variante))}>
              Arrancar
            </button>
            {p.arrancar.length > 1 && (
              <select value={variante} onChange={(ev) => setVariante(Number(ev.target.value))}>
                {p.arrancar.map((a, i) => <option key={i} value={i}>{a.nombre ?? a.lanzador}</option>)}
              </select>
            )}
          </span>
        )}
        {api.enVentana && p.cerrar && (
          <button disabled={ocupado[`${p.id}:c`]} onClick={() => hacer(`${p.id}:c`, () => api.accion(p.id, "cerrar"))}>Cerrar</button>
        )}
        {p.web && (api.enVentana ? (
          <button onClick={() => hacer(`${p.id}:w`, () => api.abrir(p.id, "web"))}>Web</button>
        ) : (
          <a className="boton" href={api.webDesdeFuera(p.web)} target="_blank" rel="noreferrer">Web</a>
        ))}
        {api.enVentana && <button onClick={() => hacer(`${p.id}:f`, () => api.abrir(p.id, "carpeta"))}>Carpeta</button>}
        {api.enVentana && p.actualizar && (
          <button className="secundario" disabled={ocupado[`${p.id}:u`]} onClick={() => hacer(`${p.id}:u`, () => api.accion(p.id, "actualizar"))}>Actualizar</button>
        )}
      </div>
    </article>
  );
}

const iconos: Record<string, string> = { Bien: "✓", Arreglado: "↻", Mal: "✗", Aviso: "!" };

function Entorno({ lista, ocupado, hacer }: { lista: Comprobacion[]; ocupado: boolean; hacer: (c: string, f: () => Promise<unknown>) => void }) {
  const grupos = [...new Set(lista.map((c) => c.grupo))];
  return (
    <>
      <p className="explica">
        Lo que K-Lab necesita fuera de los programas (<code>entorno.json</code>): junctions, variables y ajustes de otros programas. Se revisa al
        arrancar y se rehace lo que falte.
      </p>
      {api.enVentana && (
        <div className="botones">
          <button disabled={ocupado} onClick={() => hacer("entorno", () => api.entorno(false))}>Revisar</button>
          <button disabled={ocupado} onClick={() => hacer("entorno", () => api.entorno(true))}>Revisar y arreglar</button>
        </div>
      )}
      {lista.length === 0 && <p className="vacio">Revisando…</p>}
      {grupos.map((g) => (
        <section key={g}>
          <h2>{g}</h2>
          <table className="entorno">
            <tbody>
              {lista.filter((c) => c.grupo === g).map((c) => (
                <tr key={c.que} className={c.resultado.toLowerCase()} title={c.motivo}>
                  <td className="icono">{iconos[c.resultado]}</td>
                  <td className="que">{c.que}</td>
                  <td className="detalle">{c.detalle}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      ))}
    </>
  );
}
