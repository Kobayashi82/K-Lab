import { AlertTriangle, Boxes, ChevronDown, FileCog, RefreshCw, Search } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import type { Detalle, EntornoPython, Ficha, Modelo } from "../api";
import { bytes, hace } from "../formato";
import { ir } from "../ruta";
import { ChipVariante, nombreModelo } from "./comunes";
import CajaTexto from "./CajaTexto";
import FormularioAjustes from "./FormularioAjustes";
import EditorConfiguracion from "./EditorConfiguracion";
import ModelosSwap from "./ModelosSwap";

const COLORES = ["#8b7cf6", "#38bdf8", "#34d399", "#f5b14c", "#ec6fa8", "#2dd4bf", "#a3e635", "#94a3b8"];

function Disco({ d }: { d: Detalle }) {
  if (!d.disco) return <p className="tenue">Midiendo… La primera vez tarda un poco.</p>;
  const total = d.disco.partes.reduce((s, x) => s + x.bytes, 0);
  return (
    <div className="disco">
      <div className="disco-cabeza">
        <strong>{bytes(total)}</strong>
        <span className="tenue">{d.midiendo ? "midiendo otra vez…" : `sin contar los modelos · medido hace ${hace(d.disco.cuando)}`}</span>
      </div>
      <div className="disco-barra">
        {d.disco.partes.map((x, i) => (
          <span key={x.nombre} style={{ flexGrow: x.bytes, background: COLORES[i % COLORES.length] }} title={`${x.nombre}: ${bytes(x.bytes)}`} />
        ))}
      </div>
      <ul className="disco-partes">
        {d.disco.partes.map((x, i) => (
          <li key={x.nombre}>
            <i style={{ background: COLORES[i % COLORES.length] }} />
            <span>{x.nombre}</span>
            <small>{x.archivos.toLocaleString("es-ES")} archivos</small>
            <strong>{bytes(x.bytes)}</strong>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Entorno({ e, solo }: { e: EntornoPython; solo: boolean }) {
  const [abierto, setAbierto] = useState(false);
  const [buscar, setBuscar] = useState("");
  const clave = e.paquetes.filter((p) => p.clave);
  const hayTorch = e.paquetes.some((p) => p.nombre === "torch");
  const vistos = e.paquetes.filter((p) => p.nombre.includes(buscar.trim().toLowerCase()));
  // Las carpetas de ACE Music son un hash de 64 letras: se acorta, y la entera está en el tooltip.
  const ruta = e.ruta.replace(/([0-9a-f]{8})[0-9a-f]{40,}/g, "$1…");
  return (
    <div className="py-entorno">
      {!solo && (
        <code className="tenue" title={e.ruta}>
          {ruta}
        </code>
      )}
      <div className="py-claves">
        <span className="py-dato">
          Python <strong>{e.python ?? "?"}</strong>
        </span>
        {hayTorch && (
          <span className="py-dato">
            CUDA <strong>{e.cuda ?? "no (CPU)"}</strong>
          </span>
        )}
        {clave.map((p) => (
          <span key={p.nombre + p.version} className="py-dato">
            {p.nombre} <strong>{p.version.split("+")[0]}</strong>
          </span>
        ))}
      </div>
      {e.avisos.length > 0 && (
        <ul className="lista-avisos">
          {e.avisos.map((x) => (
            <li key={x}>
              <AlertTriangle size={14} /> {x}
            </li>
          ))}
        </ul>
      )}
      {e.paquetes.length > 0 && (
        <button type="button" className="desplegar" aria-expanded={abierto} onClick={() => setAbierto(!abierto)}>
          <ChevronDown size={14} /> {abierto ? "Ocultar" : "Ver"} los {e.paquetes.length} paquetes
        </button>
      )}
      {abierto && (
        <div className="py-todos">
          <CajaTexto icono={Search} valor={buscar} onValor={setBuscar} placeholder="Buscar un paquete" spellCheck={false} />
          <ul>
            {vistos.map((p) => (
              <li key={p.nombre + p.version}>
                <span>{p.nombre}</span>
                <code>{p.version}</code>
              </li>
            ))}
          </ul>
          {!vistos.length && <p className="tenue">Ninguno se llama así.</p>}
        </div>
      )}
    </div>
  );
}

const MAX_MODELOS = 6;

function ModelosDe({ p, modelos }: { p: Ficha; modelos: Modelo[] }) {
  const orden = [...modelos].sort((a, b) => b.bytes - a.bytes);
  return (
    <div className="mod-ficha">
      <ul>
        {orden.slice(0, MAX_MODELOS).map((m) => (
          <li key={m.ruta} title={m.ruta}>
            <Boxes size={14} />
            <span className="mod-nombre">{nombreModelo(m)}</span>
            <ChipVariante m={m} />
            <strong>{bytes(m.bytes)}</strong>
          </li>
        ))}
      </ul>
      <button type="button" className="enlace" onClick={() => ir({ pagina: "modelos", de: p.id })}>
        {orden.length > MAX_MODELOS ? `Ver los ${orden.length}` : "Ver en Modelos"} · {bytes(orden.reduce((s, m) => s + m.bytes, 0))}
      </button>
    </div>
  );
}

/** La parte de la ficha que tarda en saberse: versión, disco, dependencias, modelos y configuración. */
export default function DetallePrograma({ p }: { p: Ficha }) {
  const [d, setD] = useState<Detalle | null>(null);
  const [modelos, setModelos] = useState<Modelo[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [cargando, setCargando] = useState(false);
  const [editando, setEditando] = useState<number | null>(null);
  /** Sube cuando la lista de modelos cambia el archivo: el formulario de abajo lo lee otra vez. */
  const [cambiado, setCambiado] = useState(0);

  const cargar = useCallback(
    async (deNuevo: boolean) => {
      setCargando(true);
      try {
        setD(await api.detalle(p.id, deNuevo));
        setError(null);
      } catch (e) {
        setError(String((e as Error).message ?? e));
      }
      setCargando(false);
    },
    [p.id],
  );
  useEffect(() => {
    let vivo = true;
    cargar(false);
    api.modelos().then(
      (m) => vivo && setModelos(m.filter((x) => x.usan.includes(p.id))),
      () => {},
    );
    return () => {
      vivo = false;
    };
  }, [cargar, p.id]);
  // Mientras se mide, se vuelve a preguntar hasta que acabe.
  useEffect(() => {
    if (!d?.midiendo) return;
    const t = setTimeout(() => cargar(false), 1500);
    return () => clearTimeout(t);
  }, [d, cargar]);

  const v = d?.version;
  return (
    <>
      <section>
        <h4 className="h-accion">
          Versión y disco
          <button type="button" className="btn btn-fantasma btn-icono btn-peq" disabled={cargando || d?.midiendo} onClick={() => cargar(true)} title="Volver a mirar la versión y las dependencias, y medir el disco">
            <RefreshCw size={13} className={cargando || d?.midiendo ? "girar" : undefined} />
          </button>
        </h4>
        {error && <p className="rojo">{error}</p>}
        {!d ? (
          !error && <p className="tenue">Mirando…</p>
        ) : (
          <>
            <div className="version-fila">
              {v ? (
                <>
                  <strong className="version-n">{v.version}</strong>
                  <span className="tenue">{[v.detalle, v.fecha].filter(Boolean).join(" · ")}</span>
                  {v.origen && <code className="tenue">{v.origen.replace(/^https?:\/\/|\.git$/g, "")}</code>}
                </>
              ) : (
                <span className={d.version_error ? "rojo" : "tenue"}>{d.version_error ? `No se sabe la versión: ${d.version_error}` : "No lleva número de versión."}</span>
              )}
            </div>
            <Disco d={d} />
          </>
        )}
      </section>

      {d && d.entornos.length > 0 && (
        <section>
          <h4>Dependencias</h4>
          {d.entornos.map((e) => (
            <Entorno key={e.ruta} e={e} solo={d.entornos.length === 1} />
          ))}
        </section>
      )}

      {modelos.length > 0 && (
        <section>
          <h4>Modelos que usa</h4>
          <ModelosDe p={p} modelos={modelos} />
        </section>
      )}

      {p.pasarela && (
        <section>
          <h4>Modelos que sirve</h4>
          <ModelosSwap key={editando === null ? "ver" : "editando"} p={p} alCambiar={() => setCambiado((n) => n + 1)} />
        </section>
      )}

      {p.configuracion.length > 0 && (
        <section>
          <h4>Configuración</h4>
          {p.ajustes.length > 0 && <FormularioAjustes key={`${editando === null ? "ver" : "editando"}-${cambiado}`} p={p} />}
          <div className="carpetas">
            {p.configuracion.map((c, i) => (
              <button key={c.ruta} type="button" className="carpeta" onClick={() => setEditando(i)} title={`Ver y editar ${c.ruta}`}>
                <FileCog size={15} />
                <span>
                  <strong>{c.nombre}</strong>
                  <small>{c.ruta}</small>
                </span>
              </button>
            ))}
          </div>
        </section>
      )}
      {editando !== null && <EditorConfiguracion p={p} indice={editando} cerrar={() => setEditando(null)} />}
    </>
  );
}
