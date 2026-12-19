import { Boxes, Download, FlaskConical, FolderOpen, Globe, HardDrive, RefreshCw, Search, SearchX, Trash2, Unlink } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "../api";
import type { Modelo } from "../api";
import { categoria } from "../categorias";
import FilasModelos, { hayModelos, ModelosNuevos } from "../componentes/ActModelos";
import CajaTexto from "../componentes/CajaTexto";
import DescargarModelo from "../componentes/DescargarModelo";
import ListaDescargas from "../componentes/ListaDescargas";
import { Avatar, Boton, ChipVariante, Confirmar, nombreModelo, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";
import { bytes, hace, plural } from "../formato";
import { ir, type Ruta } from "../ruta";

/** Para qué es un modelo, de lo que dice su página. */
const TAREAS: Record<string, string> = {
  "sentence-similarity": "Embeddings: buscar por el significado",
  "feature-extraction": "Embeddings: buscar por el significado",
  "text-to-speech": "Texto a voz",
  "text-to-audio": "Texto a audio",
  "audio-to-audio": "Convierte audio",
  "automatic-speech-recognition": "Voz a texto",
  "audio-classification": "Clasifica audio",
  "text-generation": "Escribe texto",
  "image-text-to-text": "Escribe texto a partir de imágenes",
  "text-ranking": "Reordena resultados de búsqueda",
  "text-to-image": "Texto a imagen",
  "image-to-image": "Edita imágenes",
  "text-to-video": "Texto a vídeo",
  translation: "Traduce",
};
/** Cómo se ordenan dentro de cada tipo. */
const ORDENES = { carpeta: "Por carpeta", nombre: "Por nombre", tamano: "Por tamaño" };

const sinDueno = (m: Modelo) => !m.usan.length && !m.candidatos.length;

const suma = (l: Modelo[]) => l.reduce((s, m) => s + m.bytes, 0);

/** La página de la que salió un modelo, si se sabe. */
function DeDonde({ o }: { o?: api.Origen }) {
  const url = o && (o.url ?? (o.repo && `https://huggingface.co/${o.repo}`));
  if (!o || !url) return <span />;
  return (
    <a className="btn btn-fantasma btn-icono btn-peq" href={url} target="_blank" rel="noopener noreferrer" title={`De ${o.repo ?? o.titulo}`} aria-label={`Su página: ${o.repo ?? o.titulo}`}>
      <Globe size={14} />
    </a>
  );
}

/** Todos los modelos del disco: qué son, qué ocupan y qué programas los usan. */
export default function Modelos({ ruta }: { ruta: Extract<Ruta, { pagina: "modelos" }> }) {
  const { foto, hacer } = useKLab();
  const [lista, setLista] = useState<Modelo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cargando, setCargando] = useState(false);
  const [origenes, setOrigenes] = useState<Record<string, api.Origen>>({});
  const [buscar, setBuscar] = useState("");
  const [bajando, setBajando] = useState(false);
  const [orden, setOrden] = useState<keyof typeof ORDENES>("carpeta");
  const [tipo, setTipo] = useState<string | null>(null);
  const [borrando, setBorrando] = useState<Modelo | null>(null);

  const cargar = useCallback(async (deNuevo: boolean) => {
    setCargando(true);
    try {
      setLista(await api.modelos(deNuevo));
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
    setCargando(false);
  }, []);
  useEffect(() => {
    cargar(false);
    api.origenes().then(setOrigenes, () => {});
  }, [cargar]);
  // Al acabar de cambiar uno, su tamaño y su origen son otros.
  const acabados = Object.values(foto?.modelos.trabajos ?? {}).map((t) => t.fin ?? 0).join();
  useEffect(() => {
    if (acabados) {
      cargar(false);
      api.origenes().then(setOrigenes, () => {});
    }
  }, [acabados, cargar]);

  const de = ruta.de ?? null;
  const vistos = useMemo(() => {
    const t = buscar.trim().toLowerCase();
    return (lista ?? []).filter((m) => (!tipo || m.grupo === tipo) && (!de || (de === "nadie" ? sinDueno(m) : m.usan.includes(de))) && (!t || `${m.grupo} ${m.carpeta} ${m.nombre} ${m.variante ?? ""}`.toLowerCase().includes(t)));
  }, [lista, de, buscar, tipo]);
  const grupos = useMemo(() => {
    const g = new Map<string, Modelo[]>();
    for (const m of vistos) g.set(m.grupo, [...(g.get(m.grupo) ?? []), m]);
    // Por carpeta es como llegan.
    if (orden === "tamano") g.forEach((l) => l.sort((a, b) => b.bytes - a.bytes));
    if (orden === "nombre") g.forEach((l) => l.sort((a, b) => nombreModelo(a).localeCompare(nombreModelo(b), "es", { numeric: true })));
    return [...g];
  }, [vistos, orden]);

  if (!foto) return null;
  if (!lista) return error ? <Vacio icono={Boxes} titulo="No se pudo leer la lista" texto={error} /> : <Vacio icono={Boxes} titulo="Buscando modelos…" />;

  const filtro = (clave: string | null, texto: React.ReactNode, l: Modelo[]) => (
    <button key={clave ?? "todos"} type="button" className={de === clave ? "filtro activo" : "filtro"} onClick={() => ir(clave ? { pagina: "modelos", de: clave } : { pagina: "modelos" }, null, true)}>
      {texto} · {bytes(suma(l))}
    </button>
  );
  const usos = (m: Modelo) => [...m.usan.map((id) => foto.programas.find((p) => p.id === id)?.nombre ?? id), ...m.candidatos.map((c) => `${c} (en el Sandbox)`)];
  const iconoDe = (g: string) => (g === "Hugging Face" ? { icono: HardDrive, color: "#facc15" } : categoria(foto.programas.find((p) => p.nombre === g)?.categoria ?? g));
  const sueltos = lista.filter(sinDueno);

  return (
    <div className="pagina">
      <p className="pagina-texto tenue">
        Los archivos de modelo de <code>Modelos</code>, los que guardan los programas en su carpeta y la caché de Hugging Face. Quién usa cada uno sale de los manifiestos y de las configuraciones que los nombran.
      </p>
      <ListaDescargas className="mod-nuevos" />
      {hayModelos(foto.modelos) && (
      <Panel
        titulo="Actualizaciones"
        className="mod-nuevos"
        accion={
          <span className="act-cuando">
            {foto.modelos.mirando ? "comprobando…" : foto.modelos.cuando ? `comprobado hace ${hace(foto.modelos.cuando)}` : "sin comprobar todavía"}
            <Boton icono={RefreshCw} pequeno tipo="fantasma" disabled={foto.modelos.mirando} onClick={() => hacer("No se pudo comprobar", () => api.modelosMirar())} title="Comprobar ahora si han cambiado en su página" />
          </span>
        }
      >
        <ul className="nov-lista">
          <FilasModelos m={foto.modelos} />
        </ul>
      </Panel>
      )}
      <ModelosNuevos m={foto.modelos} className="mod-nuevos" />
      <div className="filtros">
        {[null, ...new Set(lista.map((m) => m.grupo))].map((g) => {
          const suyos = g ? lista.filter((m) => m.grupo === g) : lista;
          const Icono = g ? iconoDe(g).icono : Boxes;
          return (
            <button key={g ?? ""} type="button" aria-pressed={tipo === g} className={tipo === g ? "filtro mod-tipo-filtro activo" : "filtro mod-tipo-filtro"} style={g ? ({ "--c": iconoDe(g).color } as React.CSSProperties) : undefined} onClick={() => setTipo(g)}>
              <Icono size={14} /> {g ?? "Todos los tipos"} · {bytes(suma(suyos))}
            </button>
          );
        })}
      </div>
      <div className="filtros">
        {filtro(null, `Todos (${lista.length})`, lista)}
        {foto.programas
          .map((p) => ({ p, l: lista.filter((m) => m.usan.includes(p.id)) }))
          .filter((x) => x.l.length)
          .map((x) => filtro(x.p.id, x.p.nombre, x.l))}
        {sueltos.length > 0 && filtro("nadie", `Sin dueño (${sueltos.length})`, sueltos)}
      </div>
      <div className="mod-barra">
        <CajaTexto icono={Search} valor={buscar} onValor={setBuscar} placeholder="Buscar por nombre, carpeta o variante" spellCheck={false} />
        <span className="tenue">
          {plural(vistos.length, "modelo", "modelos")} · {bytes(suma(vistos))}
        </span>
        <span className="hueco" />
        <span className="segmentos" role="group" aria-label="Orden">
          {(Object.keys(ORDENES) as (keyof typeof ORDENES)[]).map((x) => (
            <button key={x} type="button" aria-pressed={orden === x} className={orden === x ? "activo" : undefined} onClick={() => setOrden(x)}>
              {ORDENES[x]}
            </button>
          ))}
        </span>
        <Boton icono={Download} pequeno tipo="primario" onClick={() => setBajando(true)}>
          Descargar modelo
        </Boton>
        <Boton icono={RefreshCw} pequeno tipo="fantasma" disabled={cargando} onClick={() => cargar(true)} title="Volver a buscar en el disco" />
      </div>
      {borrando && (
        <Confirmar
          titulo={`Borrar ${nombreModelo(borrando)}`}
          texto={
            <>
              Se liberan {bytes(borrando.bytes)}. No pasa por la papelera: no se puede deshacer{origenes[borrando.ruta]?.repo || origenes[borrando.ruta]?.url ? ", aunque se puede volver a bajar de su página" : ""}.
              {usos(borrando).length > 0 && <strong>Lo usa {usos(borrando).join(", ")}: sin él puede dejar de funcionar lo que lo necesite.</strong>}
              <span className="act-lista-nombres">{borrando.ruta}</span>
            </>
          }
          aceptar={`Borrar ${bytes(borrando.bytes)}`}
          peligro
          onCancelar={() => setBorrando(null)}
          onAceptar={async () => {
            const m = borrando;
            setBorrando(null);
            if (await hacer("No se pudo borrar", () => api.modeloBorrar(m.ruta), `${nombreModelo(m)}, borrado`)) cargar(true);
          }}
        />
      )}
      {bajando && <DescargarModelo onCerrar={() => setBajando(false)} />}
      {error && <p className="rojo">{error}</p>}
      {de === "nadie" && sueltos.length > 0 && (
        <div className="banda-aviso">
          <Unlink size={15} /> K-Lab no sabe que los use ningún programa. Antes de borrar uno, comprueba que no lo usas a mano.
        </div>
      )}
      {!vistos.length && <Vacio icono={SearchX} titulo="Ningún modelo coincide" />}
      {grupos.map(([g, l]) => {
        const programa = foto.programas.find((p) => p.nombre === g);
        const meta = iconoDe(g);
        const Icono = meta.icono;
        return (
          <section key={g} className="mod-grupo" style={{ "--c": meta.color } as React.CSSProperties}>
            <header>
              <Icono size={16} />
              <h3>{g}</h3>
              {programa && <span className="tenue">en su carpeta</span>}
              {g === "Hugging Face" && <span className="tenue">caché: lo que bajan los programas por su cuenta</span>}
              <span className="hueco" />
              <span className="tenue">
                {l.length} · {bytes(suma(l))}
              </span>
            </header>
            <div className="mod-lista">
              {l.map((m) => (
                <div key={m.ruta} className="mod-fila">
                  <span className="mod-quien" title={m.ruta}>
                    <strong>
                      {nombreModelo(m)}
                      {foto.modelos.nuevas.some((n) => n.modelos.includes(m.ruta)) && <span className="chip chip-ambar">archivos nuevos</span>}
                    </strong>
                    <small>
                      {m.carpeta || "—"}
                      {m.partes > 1 && ` · ${m.partes} partes`}
                      {TAREAS[origenes[m.ruta]?.tarea ?? ""] && ` · ${TAREAS[origenes[m.ruta].tarea!]}`}
                    </small>
                  </span>
                  <span className="mod-tipo">
                    <small>{m.formato}</small>
                    <ChipVariante m={m} />
                  </span>
                  <strong className="num">{bytes(m.bytes)}</strong>
                  <span className="mod-usan">
                    {m.candidatos.map((c) => (
                      <button key={c} type="button" className="mod-dueno" onClick={() => ir({ pagina: "sandbox" })} title="Se está probando en el Sandbox">
                        <FlaskConical size={13} />
                        {c}
                      </button>
                    ))}
                    {!sinDueno(m)
                      ? m.usan.map((id) => {
                          const p = foto.programas.find((x) => x.id === id);
                          return (
                            p && (
                              <button key={id} type="button" className="mod-dueno" onClick={() => ir(ruta, id)} title={`Ficha de ${p.nombre}`}>
                                <Avatar p={p} />
                                {p.nombre}
                              </button>
                            )
                          );
                        })
                      : <span className="chip chip-ambar">sin dueño</span>}
                  </span>
                  <DeDonde o={origenes[m.ruta]} />
                  <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => hacer("No se pudo abrir la carpeta", () => api.abrirModelo(m.ruta))} title="Abrir su carpeta (en el PC)">
                    <FolderOpen size={14} />
                  </button>
                  <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => setBorrando(m)} title="Borrar el modelo">
                    <Trash2 size={14} />
                  </button>
                </div>
              ))}
            </div>
          </section>
        );
      })}
    </div>
  );
}
