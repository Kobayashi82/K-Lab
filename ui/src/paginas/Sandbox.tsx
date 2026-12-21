import { ArrowLeft, ArrowRight, Check, CopyPlus, Eye, EyeOff, FlaskConical, Loader2, Maximize2, Pencil, Play, Plus, Square, Trash2, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "../api";
import type { MarchaSandbox, Pasada, Prueba, PruebaSandbox, ResumenPrueba, TipoPrueba } from "../api";
import { Boton, Confirmar, Panel, Vacio } from "../componentes/comunes";
import ComparacionBusqueda from "../componentes/ComparacionBusqueda";
import ComparacionDecisiones from "../componentes/ComparacionDecisiones";
import ComparacionOido from "../componentes/ComparacionOido";
import EditorPrueba from "../componentes/EditorPrueba";
import ElegirModelos from "../componentes/ElegirModelos";
import ImagenLupa from "../componentes/ImagenLupa";
import Sonido from "../componentes/Sonido";
import VisorImagenes from "../componentes/VisorImagenes";
import { useKLab } from "../estado";
import { elDia, memoria, plural } from "../formato";
import { ir, type Ruta } from "../ruta";
import TablaModelos, { claveDe, nombreEntre, type Columna } from "../componentes/TablaModelos";
import { urlAudio } from "../audioPartida";
import { iguales } from "../iguales";
import { urlPartida } from "../imagenPartida";
import { ORDEN, pestanaDe, TIPOS } from "../tiposPrueba";
import { queCambia } from "../versiones";

const n1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const segundos = (s: number) => (s ? `${n1.format(s)} s` : "—");
const PASOS = { espera: "en cola", prepara: "preparando", turno: "esperando la gráfica", carga: "cargando", responde: "respondiendo", bien: "hecho", mal: "no ha podido", parado: "parado" };

/** Un orden que parece al azar pero siempre es el mismo para el mismo texto: a ciegas, las columnas no bailan. */
function peso(s: string) {
  let h = 2166136261;
  for (const c of s) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  h = Math.imul(h ^ (h >>> 15), 2246822507);
  return (h ^ (h >>> 13)) >>> 0;
}

/** Pone todos los vídeos de un caso desde el principio y a la vez. Sin sonido: juntos no se entendería ninguno. */
function aLaVez(caso: HTMLElement | null) {
  for (const v of caso?.querySelectorAll("video") ?? []) {
    v.muted = true;
    v.currentTime = 0;
    v.play().catch(() => {});
  }
}

/** Lo que está en marcha: cada modelo, por dónde va, y parar. */
function EnMarcha({ m, fuera }: { m: MarchaSandbox; /** Fuera de su prueba: dice cuál es, con un botón para ir a ella. */ fuera?: boolean }) {
  const { hacer } = useKLab();
  return (
    <Panel titulo={fuera ? `En marcha: ${m.nombre}` : m.fin ? "Última vez" : "En marcha"} accion={
        !m.fin && (
          <span className="panel-acciones">
            {fuera && <Boton icono={ArrowRight} tipo="fantasma" pequeno etiqueta={`Abrir «${m.nombre}»`} onClick={() => ir({ pagina: "sandbox", id: m.prueba })} />}
            <Boton icono={Square} pequeno onClick={() => hacer("No se pudo parar", api.sandboxParar)}>
              Parar
            </Boton>
          </span>
        )
      }
    >
      <ul className="sb-pasos">
        {m.pasos.map((p, i) => (
          <li key={i} className={p.estado}>
            <span className="sb-paso-icono">{p.estado === "bien" ? <Check size={14} /> : p.estado === "mal" ? <TriangleAlert size={14} /> : ["prepara", "turno", "carga", "responde"].includes(p.estado) ? <Loader2 size={14} className="girar" /> : <span className="punto-apagado" />}</span>
            <span className="sb-paso-nombre">
              {p.modelo.nombre}
              {p.mensaje && <small>{p.mensaje}</small>}
            </span>
            <span className="tenue">
              {p.estado === "responde" && p.modelo.clave.startsWith("flujo:") ? "generando" : p.estado === "responde" && p.modelo.clave.startsWith("voz:") ? "trabajando" : PASOS[p.estado]}
              {p.estado === "responde" && ` ${p.hechos}/${m.textos}`}
            </span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** Lo que se lee de una prueba en la lista: su descripción o, sin ella, lo que pregunta. */
const queEs = (p: ResumenPrueba) => p.descripcion || p.prompt.replace("{texto}", "").trim() || p.primero || "";

function Lista({ pruebas, marcha, tipo, setTipo, nueva, mirar }: { pruebas: ResumenPrueba[]; marcha: MarchaSandbox | null; tipo: TipoPrueba; setTipo: (t: TipoPrueba) => void; nueva: () => void; mirar: () => void }) {
  const { hacer } = useKLab();
  const [borrando, setBorrando] = useState<ResumenPrueba | null>(null);
  const [copiando, setCopiando] = useState<Prueba | null>(null);
  // Primero la última que se ha pasado; las que no, al final, por su nombre.
  const suyas = pruebas.filter((p) => pestanaDe(p.tipo) === tipo).sort((a, b) => (b.ultima ?? 0) - (a.ultima ?? 0) || a.nombre.localeCompare(b.nombre, "es"));
  const t = TIPOS[tipo];
  const solas = tipo === "oir" || tipo === "embeddings" || tipo === "decidir";
  return (
    <div className="pagina">
      {marcha && !marcha.fin && <EnMarcha m={marcha} fuera />}
      <div className="sb-tipos" role="tablist">
        {ORDEN.map((x) => {
          const Icono = TIPOS[x].icono;
          return (
            <button key={x} type="button" role="tab" aria-selected={x === tipo} className={x === tipo ? "activo" : undefined} onClick={() => setTipo(x)}>
              <Icono size={15} /> {TIPOS[x].nombre} <span>{pruebas.filter((p) => pestanaDe(p.tipo) === x).length}</span>
            </button>
          );
        })}
      </div>
      <div className="barra-acciones sb-cabeza">
        <p className="sb-titulo-texto tenue">{t.texto}</p>
        <Boton icono={Plus} tipo="primario" onClick={nueva}>
          Nueva prueba
        </Boton>
      </div>
      {suyas.length ? (
        <div className="sb-lista">
          {suyas.map((p) => (
            <article key={p.id} className="sb-tarjeta">
            <button type="button" className="sb-abrir" onClick={() => ir({ pagina: "sandbox", id: p.id })}>
              <strong>
                {p.nombre}
                {marcha && !marcha.fin && marcha.prueba === p.id ? <span className="chip chip-ambar">en marcha</span> : p.sin_ver && <span className="chip chip-verde">sin ver</span>}
              </strong>
              <span className="sb-prompt">{queEs(p)}</span>
              <small>
                {p.tipo === "texto" && p.imagenes > 0 && "Sobre imágenes · "}
                {p.tipo === "fondo" && "Quitar el fondo · "}
                {p.tipo === "ampliar" && "Ampliar · "}
                {p.tipo === "edicion" && `${p.imagenes > 1 ? "Varias referencias" : "Una referencia"} · `}
                {plural(p.textos, TIPOS[p.tipo].uno, TIPOS[p.tipo].varios)} · {p.modelos.length ? plural(p.modelos.length, "modelo probado", "modelos probados") : p.ultima ? "cambiada, sin probar" : "sin probar"}
              </small>
              {p.ultima && (
                <small>
                  Última vez, {elDia(p.ultima)}
                  {!solas && p.modelos.length > 0 && ` · ${p.valorados === p.textos ? "valorada" : p.valorados ? `${p.valorados} de ${p.textos} valorados` : "sin valorar"}`}
                </small>
              )}
            </button>
            <div className="sb-tarjeta-hace">
              <Boton icono={CopyPlus} tipo="fantasma" pequeno title="Clonar la prueba" onClick={() => hacer("No se pudo abrir la prueba", async () => setCopiando((await api.sandboxPrueba(p.id)).prueba))} />
              <Boton icono={Trash2} tipo="fantasma" pequeno title="Borrar la prueba" disabled={!!marcha && !marcha.fin && marcha.prueba === p.id} onClick={() => setBorrando(p)} />
            </div>
            </article>
          ))}
        </div>
      ) : (
        <Vacio icono={t.icono} titulo={`No hay pruebas de ${t.nombre.toLowerCase()}`} texto={`Crea una con sus ${t.varios}.`} />
      )}
      {copiando && (
        <EditorPrueba
          prueba={copiando}
          copia
          onCerrar={() => setCopiando(null)}
          onGuardada={(id) => {
            setCopiando(null);
            mirar();
            ir({ pagina: "sandbox", id });
          }}
        />
      )}
      {borrando && (
        <Confirmar
          titulo={`Borrar «${borrando.nombre}»`}
          texto={borrando.ultima ? "Se borra la prueba con todos sus resultados, también los de versiones anteriores. No se puede deshacer." : "Se borra la prueba. No se puede deshacer."}
          aceptar="Borrar"
          peligro
          onCancelar={() => setBorrando(null)}
          onAceptar={async () => {
            setBorrando(null);
            if (await hacer("No se pudo borrar", () => api.sandboxBorrar(borrando.id))) mirar();
          }}
        />
      )}
    </div>
  );
}

/** Lo que se ve detrás de un recorte: en blanco y en negro salen bordes distintos. */
const DETRAS = [["cuadros", "Cuadros"], ["blanco", "Blanco"], ["negro", "Negro"], ["verde", "Verde"]] as const;

interface PropsComparacion {
  datos: PruebaSandbox;
  pasadas: Pasada[];
  ocultos: string[];
  setOcultos: (f: (l: string[]) => string[]) => void;
  ciegas: boolean;
  setCiegas: (si: boolean) => void;
  cambiar: () => void;
}

function Comparacion({ datos, pasadas, ocultos, setOcultos, ciegas, setCiegas, cambiar }: PropsComparacion) {
  const { hacer } = useKLab();
  const [marcas, setMarcas] = useState(datos.marcas);
  /** La imagen que se ve en grande: de qué prompt y de qué modelo. */
  const [grande, setGrande] = useState<{ texto: number; pasada: string } | null>(null);
  useEffect(() => setMarcas(datos.marcas), [datos.marcas]);

  const prueba = pasadas[0].prueba;
  const musica = prueba.tipo === "musica";
  const hablar = prueba.tipo === "hablar" || musica;
  const imagen = prueba.tipo !== "texto" && !hablar;
  const ampliar = prueba.tipo === "ampliar";
  const recorte = prueba.tipo === "fondo";
  /** La lupa: cuántas veces amplía, y a qué sitio de cada caso se apunta. */
  const [veces, setVeces] = useState(ampliar ? 4 : 1);
  const [donde, setDonde] = useState<Record<number, { x: number; y: number }>>({});
  const lupa = (i: number) => (veces > 1 ? { ...(donde[i] ?? { x: 0.5, y: 0.5 }), veces } : null);
  const [tras, setTras] = useState("cuadros");
  const video = prueba.tipo === "video";
  const deQue = (i: number) => (prueba.textos[i].imagenes ?? []).map((n, k, l) => ({ id: `original-${k}`, url: urlPartida(n), nombre: video ? (k ? "Final" : "Principio") : l.length > 1 ? `Imagen ${k + 1}` : prueba.tipo === "texto" ? "Imagen" : "Original" }));
  const url = (p: Pasada, i: number) => `/sandbox/${prueba.id}/${p.id}/${p.respuestas[i].archivo}`;
  /** A ciegas, en otro orden en cada texto. */
  const enOrden = (i: number) => (ciegas ? [...vistas].sort((a, b) => peso(`${i}${huella}${a.id}`) - peso(`${i}${huella}${b.id}`)) : vistas);
  const nombreDe = (p: Pasada, k: number) => (ciegas ? `Respuesta ${String.fromCharCode(65 + k)}` : nombreEntre(p, vistas));
  const huella = pasadas[0].huella;
  /** Todos suenan como el que menos: si no, gusta más el que suena más fuerte. */
  const volumen = (p: Pasada, i: number) => {
    const n = p.respuestas[i].nivel ?? 0;
    return Math.min(1, 10 ** ((Math.min(n, ...vistas.flatMap((x) => x.respuestas[i]?.nivel ?? [])) - n) / 20));
  };
  const vistas = useMemo(() => pasadas.filter((p) => !ocultos.includes(claveDe(p))), [pasadas, ocultos]);
  const referencias = datos.huella === huella ? datos.prueba.textos : prueba.textos;

  // Por qué una respuesta cuenta como buena: lo ha dicho el usuario, o se marca sola.
  const solas = useMemo(
    () =>
      prueba.textos.map((_, i) => {
        const buenas = vistas.filter((p) => p.respuestas[i] && !p.respuestas[i].error && !p.respuestas[i].archivo);
        const todas = vistas.length > 1 && buenas.length === vistas.length && buenas.every((p) => iguales(p.respuestas[i].texto, buenas[0].respuestas[i].texto));
        const ref = referencias[i]?.referencia;
        return new Map(buenas.flatMap((p): [string, string][] => (ref && iguales(p.respuestas[i].texto, ref) ? [[p.id, "igual que la referencia"]] : todas ? [[p.id, "todas dicen lo mismo"]] : [])));
      }),
    [prueba, vistas, referencias],
  );
  const dicho = useMemo(() => new Map(marcas.map((m) => [`${m.pasada}|${m.texto}`, m.bien])), [marcas]);
  const esBuena = (p: Pasada, i: number) => dicho.get(`${p.id}|${i}`) ?? solas[i].has(p.id);
  const marcar = (texto: number, l: Pasada[], bien: boolean) => hacer("No se pudo guardar", async () => setMarcas(await api.sandboxMarcar(prueba.id, l.map((p) => ({ pasada: p.id, texto, bien })))));
  const mirados = prueba.textos.filter((_, i) => vistas.some((p) => dicho.has(`${p.id}|${i}`) || solas[i].has(p.id))).length;

  const total = prueba.textos.length;
  const columnas: Columna[] = [
    ...(imagen ? [] : [{ titulo: "Carga", ayuda: "Desde el disco hasta estar listo", de: (p: Pasada) => p.carga_s, ver: segundos }]),
    { titulo: "1.ª en frío", ayuda: musica ? "Cargar y hacer la primera canción" : hablar ? "Cargar y decir el primer texto" : video ? "Cargar los modelos y generar el primer vídeo" : recorte || ampliar ? "Cargar los modelos y hacer la primera imagen" : imagen ? "Cargar los modelos y generar la primera imagen" : "Cargar y responder entero al primer texto", de: (p) => p.frio_s, ver: segundos },
    { titulo: musica ? "Por canción" : "Ya cargado", ayuda: musica ? "De media, ya cargado" : video ? "La media de los demás, sin tener que cargar" : imagen ? "La media de las demás imágenes, sin tener que cargar" : "La misma respuesta, sin tener que cargar", de: (p) => p.caliente_s, ver: segundos },
    ...(hablar ? [{ titulo: "Velocidad", ayuda: musica ? "Los segundos de música que hace en cada segundo" : "Los segundos de voz que hace en cada segundo", de: (p: Pasada) => p.tps, ver: (x: number) => (x ? `${n1.format(x)}×` : "—"), mayor: true }] : []),
    ...(imagen || hablar ? [] : [{ titulo: "Tokens/s", ayuda: "De media, mientras escribe", de: (p: Pasada) => p.tps, ver: (x: number) => (x ? n1.format(x) : "—"), mayor: true }]),
    { titulo: "VRAM", ayuda: "Lo más que ha ocupado", de: (p) => p.vram_mb, ver: (x) => (x ? memoria(x) : "—") },
    { titulo: "RAM", ayuda: "Lo más que ha ocupado", de: (p) => p.ram_mb, ver: (x) => (x ? memoria(x) : "—") },
    { titulo: "Buenas", ayuda: "Las respuestas marcadas como buenas", de: (p) => prueba.textos.filter((_, i) => esBuena(p, i)).length, ver: (x, p) => (mirados && vistas.includes(p) ? `${x}/${total}` : "—"), sinMejor: true },
  ];

  return (
    <>
      <Panel
        titulo="Modelos"
        className="sin-relleno"
        accion={
          <Boton icono={ciegas ? Eye : EyeOff} pequeno onClick={() => setCiegas(!ciegas)} disabled={vistas.length < 2}>
            {ciegas ? "Enseñar los nombres" : "Comparar a ciegas"}
          </Boton>
        }
      >
        {ciegas ? (
          <p className="sb-ciegas">
            Marca las buenas de cada {TIPOS[prueba.tipo].uno} sin saber de quién son. El orden cambia en cada uno. Llevas {mirados} de {prueba.textos.length}.
          </p>
        ) : (
          <TablaModelos pasadas={pasadas} columnas={columnas} ocultos={ocultos} setOcultos={setOcultos} cambiar={cambiar} />
        )}
      </Panel>

      {imagen && !video && (
        <div className="sb-mirar">
          <span className="tenue">Lupa</span>
          <span className="segmentos" role="group" aria-label="Lupa">
            {[1, 2, 4, 8].map((n) => (
              <button key={n} type="button" aria-pressed={veces === n} className={veces === n ? "activo" : undefined} onClick={() => setVeces(n)}>
                {n === 1 ? "No" : `${n}×`}
              </button>
            ))}
          </span>
          {recorte && (
            <>
              <span className="tenue">Detrás</span>
              <span className="segmentos" role="group" aria-label="Lo que se ve detrás">
                {DETRAS.map(([id, nombre]) => (
                  <button key={id} type="button" aria-pressed={tras === id} className={tras === id ? "activo" : undefined} onClick={() => setTras(id)}>
                    {nombre}
                  </button>
                ))}
              </span>
            </>
          )}
          {veces > 1 && <small className="tenue">Pasa el ratón por una imagen: todas enseñan el mismo sitio.</small>}
        </div>
      )}

      {prueba.textos.map((t, i) => {
        const orden = enOrden(i);
        const validas = vistas.filter((p) => p.respuestas[i] && !p.respuestas[i].error);
        const todas = validas.length > 0 && validas.every((p) => esBuena(p, i));
        return (
          <section key={i} className="sb-texto" data-fondo={recorte ? tras : undefined}>
            <header>
              <span className="sb-numero">{i + 1}</span>
              <p>{t.texto}</p>
            </header>
            {musica && (t.letra ? <details className="sb-letra"><summary>Letra</summary><p>{t.letra}</p></details> : <small className="tenue">Instrumental</small>)}
            {referencias[i]?.referencia && (
              <p className="sb-referencia">
                <small>Referencia</small>
                {referencias[i].referencia}
              </p>
            )}
            <div className="sb-respuestas">
              {deQue(i).map((o) => (
                <article key={o.id} className="sb-original">
                  <div className="sb-quien">
                    <strong>{o.nombre}</strong>
                    <Boton icono={Maximize2} tipo="fantasma" pequeno title="Ver en grande" onClick={() => setGrande({ texto: i, pasada: o.id })} />
                  </div>
                  <ImagenLupa src={o.url} alt={o.nombre} lupa={imagen && !video ? lupa(i) : null} onMover={(d) => setDonde((x) => ({ ...x, [i]: d }))} />
                </article>
              ))}
              {prueba.muestra && (
                <article className="sb-original">
                  <div className="sb-quien">
                    <strong>La voz de muestra</strong>
                  </div>
                  <Sonido src={urlAudio(prueba.muestra.audio)} />
                </article>
              )}
              {orden.map((p, k) => {
                const r = p.respuestas[i];
                if (!r) return null;
                const buena = esBuena(p, i);
                const sola = buena && !dicho.has(`${p.id}|${i}`) ? solas[i].get(p.id) : null;
                return (
                  <article
                    key={p.id}
                    className={`${buena ? "buena" : ""}${r.error ? "" : " pulsable"}`}
                    // Todo el cuadro marca, menos sus botones y cuando se está seleccionando texto para copiarlo.
                    onClick={(e) => !r.error && !(e.target as HTMLElement).closest("button, video, .sonido") && !getSelection()?.toString() && marcar(i, [p], !buena)}
                  >
                    <div className="sb-quien">
                      <strong>{nombreDe(p, k)}</strong>
                      {r.archivo && imagen && !video && <Boton icono={Maximize2} tipo="fantasma" pequeno title="Ver en grande" onClick={() => setGrande({ texto: i, pasada: p.id })} />}
                      {!r.error && <Boton icono={Check} tipo={buena ? "primario" : "fantasma"} pequeno title={buena ? "Quitar de las buenas" : "Es buena"} onClick={() => marcar(i, [p], !buena)} />}
                    </div>
                    {r.archivo && hablar ? <Sonido src={url(p, i)} volumen={volumen(p, i)} grupo={musica ? `${prueba.id}-${i}` : undefined} /> : r.archivo && video ? <video className="sb-imagen" src={url(p, i)} controls loop playsInline preload="metadata" /> : r.archivo ? <ImagenLupa src={url(p, i)} alt={`${nombreDe(p, k)}: ${t.texto}`} lupa={lupa(i)} onMover={(d) => setDonde((x) => ({ ...x, [i]: d }))} /> : <div className={r.error ? "sb-salida rojo" : "sb-salida"}>{r.error ?? r.texto}</div>}
                    {!r.error && (!ciegas || sola) && (
                      <small className="tenue">
                        {!ciegas && (hablar ? `${segundos(r.audio_s ?? 0)} de ${musica ? "música" : "voz"} en ${segundos(r.total_s)}` : imagen ? segundos(r.total_s) : `${segundos(r.total_s)} · ${plural(r.tokens, "token", "tokens")}`)}
                        {!ciegas && r.cortada && <b className="ambar"> · cortada al llegar al tope</b>}
                        {sola && <span title="Se ha marcado sola: pulsa la marca para quitarla">{ciegas ? sola : ` · ${sola}`}</span>}
                      </small>
                    )}
                  </article>
                );
              })}
            </div>
            <div className="sb-pie">
              {video && validas.length > 0 && (
                <button type="button" className="filtro sb-igual" title="Desde el principio y sin sonido" onClick={(e) => aLaVez(e.currentTarget.closest("section"))}>
                  <Play size={14} /> {validas.length > 1 ? "Ver a la vez" : "Ver"}
                </button>
              )}
              {validas.length > 1 && (
                <button type="button" aria-pressed={todas} className={todas ? "filtro sb-igual activo" : "filtro sb-igual"} title={todas ? "Quitar la marca a todas" : "Marcar todas como buenas"} onClick={() => marcar(i, validas, !todas)}>
                  {todas && <Check size={14} />} Igual de bien
                </button>
              )}
            </div>
          </section>
        );
      })}
      {grande && (
        <VisorImagenes
          imagenes={[...deQue(grande.texto), ...(video ? [] : enOrden(grande.texto)).flatMap((p, k) => (p.respuestas[grande.texto]?.archivo ? [{ id: p.id, url: url(p, grande.texto), nombre: nombreDe(p, k) }] : []))]}
          inicial={grande.pasada}
          pie={prueba.textos[grande.texto].texto}
          fondo={recorte ? tras : undefined}
          onCerrar={() => setGrande(null)}
        />
      )}
    </>
  );
}

function Una({ id, marcha, mirar }: { id: string; marcha: MarchaSandbox | null; mirar: () => void }) {
  const { hacer } = useKLab();
  const [datos, setDatos] = useState<PruebaSandbox | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editando, setEditando] = useState(false);
  const [eligiendo, setEligiendo] = useState(false);
  const [duplicando, setDuplicando] = useState(false);
  const [borrando, setBorrando] = useState(false);
  const [version, setVersion] = useState<string | null>(null);
  const [quitando, setQuitando] = useState(false);
  const [ocultos, setOcultos] = useState<string[]>([]);
  // A ciegas sigue a ciegas aunque se vuelva a cargar la página.
  const [ciegas, ponerCiegas] = useState(() => localStorage.getItem(`klab-ciegas-${id}`) === "1");
  const setCiegas = (si: boolean) => {
    ponerCiegas(si);
    if (si) localStorage.setItem(`klab-ciegas-${id}`, "1");
    else localStorage.removeItem(`klab-ciegas-${id}`);
  };

  const cargar = useCallback(async () => {
    try {
      setDatos(await api.sandboxPrueba(id));
      setError(null);
    } catch (e) {
      // Si la han borrado desde otro sitio, sus audios e imágenes ya no están: no se deja a medias.
      if (String(e).includes("no existe esa prueba")) setDatos(null);
      setError(String((e as Error).message ?? e));
    }
  }, [id]);
  const suya = marcha?.prueba === id ? marcha : null;
  // Al volver a la ventana, por si ha cambiado desde otro sitio.
  useEffect(() => {
    window.addEventListener("focus", cargar);
    return () => window.removeEventListener("focus", cargar);
  }, [cargar]);
  // Cada modelo que acaba trae un resultado nuevo.
  const acabados = suya?.pasos.filter((p) => p.estado === "bien").length ?? 0;
  useEffect(() => {
    cargar();
  }, [cargar, acabados, suya?.fin]);

  // Al verlos con la prueba acabada, dejan de ser nuevos en la lista.
  const ultima = datos?.pasadas[0]?.cuando;
  const enCurso = !!suya && !suya.fin;
  useEffect(() => {
    if (ultima && !enCurso) api.sandboxVisto(id).catch(() => {});
  }, [id, ultima, enCurso]);

  // Las versiones de la prueba que tienen resultados, y la de ahora la primera.
  const versiones = useMemo(() => [...new Set([...(datos ? [datos.huella] : []), ...(datos?.pasadas.map((p) => p.huella) ?? [])])], [datos]);
  const actual = version && versiones.includes(version) ? version : datos?.huella;
  // De cada modelo, la última vez.
  const pasadas = useMemo(() => {
    const m = new Map<string, Pasada>();
    for (const p of datos?.pasadas ?? []) if (p.huella === actual && !m.has(claveDe(p))) m.set(claveDe(p), p);
    return [...m.values()].sort((a, b) => a.modelo.nombre.localeCompare(b.modelo.nombre, "es", { numeric: true }));
  }, [datos, actual]);

  const volver = (
    <Boton icono={ArrowLeft} tipo="fantasma" onClick={() => ir({ pagina: "sandbox" })}>
      Todas
    </Boton>
  );
  if (!datos)
    return (
      <div className="pagina">
        <div className="barra-acciones">{volver}</div>
        <Vacio icono={FlaskConical} titulo={error ? "No se pudo abrir la prueba" : "Abriendo…"} texto={error ?? undefined} />
      </div>
    );
  const ocupado = !!marcha && !marcha.fin;
  // La prueba como era, si se está mirando una versión que ya no es la de ahora.
  const anterior = actual !== datos.huella ? pasadas[0]?.prueba : undefined;
  return (
    <div className="pagina">
      <div className="barra-acciones sb-cabeza">
        {volver}
        <h2 className="sb-titulo">{datos.prueba.nombre}</h2>
        <Boton icono={Trash2} tipo="fantasma" title="Borrar la prueba" disabled={!!suya && !suya.fin} onClick={() => setBorrando(true)} />
        <Boton icono={CopyPlus} tipo="fantasma" title="Duplicar la prueba, para cambiar la copia sin tocar esta" onClick={() => setDuplicando(true)} />
        <Boton icono={Pencil} disabled={!!suya && !suya.fin} onClick={() => setEditando(true)}>
          Editar
        </Boton>
        <Boton icono={Play} tipo="primario" disabled={ocupado} title={ocupado ? "Ya hay una prueba en marcha" : undefined} onClick={() => setEligiendo(true)}>
          Probar modelos
        </Boton>
      </div>
      {datos.prueba.descripcion && <p className="pagina-texto tenue">{datos.prueba.descripcion}</p>}
      {(anterior ?? datos.prueba).prompt.trim() !== "{texto}" && <pre className="sb-elprompt">{(anterior ?? datos.prueba).prompt}</pre>}
      {suya && (!suya.fin || suya.pasos.some((p) => p.estado !== "bien")) && <EnMarcha m={suya} />}
      {versiones.length > 1 && (
        <div className="filtros">
          {versiones.map((v) => {
            const suyas = datos.pasadas.filter((p) => p.huella === v);
            const n = new Set(suyas.map(claveDe)).size;
            return (
              <button key={v} type="button" aria-pressed={v === actual} className={v === actual ? "filtro activo" : "filtro"} onClick={() => setVersion(v)}>
                {v === datos.huella ? `Versión actual · ${n ? plural(n, "modelo", "modelos") : "sin resultados"}` : `Versión anterior · ${plural(n, "modelo", "modelos")}, ${elDia(suyas[0].cuando)}`}
              </button>
            );
          })}
        </div>
      )}
      {anterior && (
        <div className="sb-version">
          <p>
            <strong>Cómo era la prueba antes de cambiarla.</strong> Tenía {queCambia(anterior, datos.prueba)}, así que sus resultados no se comparan con los de ahora.
          </p>
          <Boton icono={Trash2} pequeno disabled={!!suya && !suya.fin} onClick={() => setQuitando(true)}>
            Borrar esta versión
          </Boton>
        </div>
      )}
      {ciegas && suya && !suya.fin ? (
        <Vacio icono={EyeOff} titulo="A ciegas" texto="Las respuestas salen cuando acaben todos: si fueran llegando, se sabría de quién es cada una." />
      ) : pasadas.length ? (
        datos.prueba.tipo === "oir" ? (
          <ComparacionOido key={actual} datos={datos} pasadas={pasadas} ocultos={ocultos} setOcultos={setOcultos} cambiar={cargar} />
        ) : datos.prueba.tipo === "decidir" ? (
          <ComparacionDecisiones key={actual} datos={datos} pasadas={pasadas} ocultos={ocultos} setOcultos={setOcultos} cambiar={cargar} />
        ) : datos.prueba.tipo === "embeddings" ? (
          <ComparacionBusqueda key={actual} datos={datos} pasadas={pasadas} ocultos={ocultos} setOcultos={setOcultos} cambiar={cargar} />
        ) : (
          <Comparacion key={actual} datos={datos} pasadas={pasadas} ocultos={ocultos} setOcultos={setOcultos} ciegas={ciegas} setCiegas={setCiegas} cambiar={cargar} />
        )
      ) : (
        <Vacio icono={FlaskConical} titulo={datos.pasadas.length ? "Sin resultados todavía" : "Aún no la ha pasado ningún modelo"} texto={datos.pasadas.length ? `La prueba ha cambiado: antes tenía ${queCambia(datos.pasadas[0].prueba, datos.prueba)}. Pulsa «Probar modelos» para generarlos. Los de antes siguen en «Versión anterior».` : `Tiene ${plural(datos.prueba.textos.length, TIPOS[datos.prueba.tipo].uno, TIPOS[datos.prueba.tipo].varios)}. Elige qué modelos quieres comparar.`} />
      )}
      {editando && (
        <EditorPrueba
          prueba={datos.prueba}
          conResultados={datos.pasadas.length > 0}
          onCerrar={() => setEditando(false)}
          onGuardada={() => {
            setEditando(false);
            setVersion(null);
            cargar();
            mirar();
          }}
        />
      )}
      {duplicando && (
        <EditorPrueba
          prueba={datos.prueba}
          copia
          onCerrar={() => setDuplicando(false)}
          onGuardada={(nueva) => {
            setDuplicando(false);
            mirar();
            ir({ pagina: "sandbox", id: nueva });
          }}
        />
      )}
      {eligiendo && (
        <ElegirModelos
          id={id}
          tipo={datos.prueba.tipo}
          idioma={datos.prueba.idioma}
          clonar={!!datos.prueba.muestra}
          aumento={datos.prueba.aumento}
          imagenes={Math.max(...datos.prueba.textos.map((t) => t.imagenes?.length ?? 0))}
          hechas={datos.pasadas}
          huella={datos.huella}
          ciegas={ciegas}
          onCerrar={() => setEligiendo(false)}
          onEmpezada={(fuera, aCiegas) => {
            setEligiendo(false);
            setOcultos(fuera);
            setCiegas(aCiegas);
            setVersion(null);
            mirar();
          }}
        />
      )}
      {quitando && anterior && (
        <Confirmar
          titulo="Borrar la versión anterior"
          texto={`Se ${pasadas.length === 1 ? "borra el resultado" : "borran los resultados"} de ${pasadas.map((p) => p.modelo.nombre).join(", ")} de esa versión. La prueba y los de las demás versiones no se tocan. No se puede deshacer.`}
          aceptar="Borrar"
          peligro
          onCancelar={() => setQuitando(false)}
          onAceptar={async () => {
            setQuitando(false);
            await hacer("No se pudo borrar", async () => {
              for (const p of datos.pasadas.filter((p) => p.huella === actual)) await api.sandboxQuitar(id, p.id);
            });
            setVersion(null);
            cargar();
          }}
        />
      )}
      {borrando && (
        <Confirmar
          titulo={`Borrar «${datos.prueba.nombre}»`}
          texto={datos.pasadas.length ? `Se borran el prompt, los textos y ${plural(datos.pasadas.length, "resultado", "resultados")}. No se puede deshacer.` : "Se borran el prompt y los textos. No se puede deshacer."}
          aceptar="Borrar"
          peligro
          onCancelar={() => setBorrando(false)}
          onAceptar={async () => {
            setBorrando(false);
            if (await hacer("No se pudo borrar", () => api.sandboxBorrar(id))) {
              mirar();
              ir({ pagina: "sandbox" });
            }
          }}
        />
      )}
    </div>
  );
}

/** El Sandbox: las mismas pruebas para todos los modelos. */
export default function Sandbox({ ruta }: { ruta: Extract<Ruta, { pagina: "sandbox" }> }) {
  const [todo, setTodo] = useState<{ pruebas: ResumenPrueba[]; marcha: MarchaSandbox | null } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [nueva, setNueva] = useState(false);
  // La categoría que se estaba mirando; al volver de una prueba, la suya.
  const [tipo, ponerTipo] = useState<TipoPrueba>(() => ORDEN.find((t) => t === pestanaDe(localStorage.getItem("klab-sandbox-tipo") as TipoPrueba)) ?? "texto");
  const setTipo = (t: TipoPrueba) => {
    ponerTipo(t);
    localStorage.setItem("klab-sandbox-tipo", t);
  };
  const deLaRuta = todo?.pruebas.find((p) => p.id === ruta.id)?.tipo;
  useEffect(() => {
    if (deLaRuta) setTipo(pestanaDe(deLaRuta));
  }, [deLaRuta]);
  const mirar = useCallback(async () => {
    try {
      setTodo(await api.sandbox());
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, []);
  const ocupado = !!todo?.marcha && !todo.marcha.fin;
  useEffect(() => {
    mirar();
  }, [mirar, ruta.id]);
  // Con algo en marcha, al segundo; si no, por si se lanza desde otro sitio.
  useEffect(() => {
    const t = window.setInterval(async () => {
      if (document.hidden) return;
      try {
        const marcha = await api.sandboxMarcha();
        setTodo((x) => x && { ...x, marcha });
      } catch {
        /* Sin conexión ya lo dice la cabecera. */
      }
    }, ocupado ? 1000 : 5000);
    return () => window.clearInterval(t);
  }, [ocupado]);

  if (!todo) return <Vacio icono={FlaskConical} titulo={error ? "No se pudo abrir el Sandbox" : "Abriendo…"} texto={error ?? undefined} />;
  return (
    <>
      {ruta.id ? <Una key={ruta.id} id={ruta.id} marcha={todo.marcha} mirar={mirar} /> : <Lista pruebas={todo.pruebas} marcha={todo.marcha} tipo={tipo} setTipo={setTipo} nueva={() => setNueva(true)} mirar={mirar} />}
      {nueva && (
        <EditorPrueba
          tipo={tipo}
          onCerrar={() => setNueva(false)}
          onGuardada={(id) => {
            setNueva(false);
            mirar();
            ir({ pagina: "sandbox", id });
          }}
        />
      )}
    </>
  );
}
