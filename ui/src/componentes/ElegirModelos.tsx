import { Eye, Play, Plus, Search, X } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import type { ModeloSandbox, Pasada, TipoPrueba } from "../api";
import { useKLab } from "../estado";
import { bytes, plural } from "../formato";
import CajaTexto from "./CajaTexto";
import { Boton, Interruptor } from "./comunes";

type Donde = "grafica" | "cpu";
/** Cómo va un modelo elegido: dónde y, si ya tiene resultado, si se vuelve a generar. */
interface Elegido {
  donde: Donde;
  repetir: boolean;
}

interface Props {
  id: string;
  tipo: TipoPrueba;
  /** Las imágenes que lleva cada caso, en las de edición. */
  imagenes: number;
  /** En las de voz: el idioma y si todos clonan la misma. */
  idioma?: string;
  clonar: boolean;
  /** Las veces que amplían, en las de ampliar. */
  aumento?: number;
  /** Todos los resultados de la prueba, del más nuevo al más viejo, y la huella de como está ahora. */
  hechas: Pasada[];
  huella: string;
  ciegas: boolean;
  onCerrar: () => void;
  /** `fuera`: los que tienen resultado y no se han elegido, para no enseñarlos. */
  onEmpezada: (fuera: string[], ciegas: boolean) => void;
}

const SITIOS = [["grafica", "Gráfica"], ["cpu", "CPU"]] as const;

/** Como en la página: un mismo modelo en la gráfica y en la CPU son dos que comparar. */
const claveEn = (clave: string, donde: Donde) => `${clave}|${donde === "cpu" && !clave.startsWith("swap:") ? "CPU" : "gráfica"}`;

/** Qué modelos se comparan: los que ya tienen resultado se mantienen o se repiten; los demás se generan. */
export default function ElegirModelos({ id, tipo, imagenes, idioma, clonar, aumento, hechas, huella, ciegas: antes, onCerrar, onEmpezada }: Props) {
  const { hacer } = useKLab();
  const [lista, setLista] = useState<ModeloSandbox[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [buscar, setBuscar] = useState("");
  // Salen marcados los de la última vez, también si la prueba ha cambiado: entonces no hay nada que mantener.
  const [elegidos, setElegidos] = useState<Record<string, Elegido>>(() => {
    const validas = hechas.filter((p) => p.huella === huella);
    const ultimas = validas.length ? validas : hechas.filter((p) => p.huella === hechas[0].huella);
    const e: Record<string, Elegido> = {};
    for (const p of ultimas) e[p.modelo.clave] ??= { donde: p.donde, repetir: false };
    return e;
  });
  const [ciegas, setCiegas] = useState(antes || ((tipo === "hablar" || tipo === "musica") && !hechas.length));
  const [enviando, setEnviando] = useState(false);
  useEffect(() => {
    api.sandboxModelos(tipo, imagenes, idioma, clonar, aumento).then(setLista, (e) => setError(String((e as Error).message ?? e)));
  }, [tipo, imagenes, idioma, clonar, aumento]);
  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && onCerrar();
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [onCerrar]);

  const conResultado = new Set(hechas.filter((p) => p.huella === huella).map((p) => claveEn(p.modelo.clave, p.donde)));
  const tiene = (clave: string, donde: Donde) => conResultado.has(claveEn(clave, donde));
  // Un modelo que ya no está en el disco puede seguir en la comparación, pero no repetirse.
  const hay = new Set(lista?.filter((m) => !m.motivo).flatMap((m) => (m.voces ? m.voces.map((v) => `${m.clave}:${v}`) : [m.clave])));
  const todos = Object.entries(elegidos).filter(([c, e]) => hay.has(c) || tiene(c, e.donde));
  const generar = todos.filter(([c, e]) => hay.has(c) && (e.repetir || !tiene(c, e.donde)));
  const cambiar = (c: string, e: Partial<Elegido>) => setElegidos((x) => ({ ...x, [c]: { ...x[c], ...e } }));
  /** Dónde va uno si no se dice: donde ya tiene resultado o, si no, en su sitio. */
  const suSitio = (m: ModeloSandbox | undefined, c: string): Donde => {
    const puede = m?.va_en?.length ? m.va_en : (["grafica", "cpu"] as const);
    return m?.donde ?? puede.find((d) => tiene(c, d)) ?? puede[0];
  };
  const seElige = (m: ModeloSandbox) => m.clave.startsWith("gguf:") || (m.va_en?.length ?? 0) > 1;
  const alternar = (c: string) =>
    setElegidos((x) => {
      const { [c]: ya, ...resto } = x;
      return ya ? resto : { ...x, [c]: { donde: suSitio(lista?.find((m) => m.clave === c), c), repetir: false } };
    });
  const empezar = async () => {
    setEnviando(true);
    const bien = !generar.length || (await hacer("No se pudo empezar", () => api.sandboxPasar(id, generar.map(([clave, e]) => ({ clave, donde: e.donde })))));
    setEnviando(false);
    if (bien) onEmpezada([...conResultado].filter((c) => !elegidos[c.slice(0, c.lastIndexOf("|"))]), ciegas);
  };

  const probada = (c: string) => tiene(c, "grafica") || tiene(c, "cpu");
  // Un motor con varias voces: cada una que se elige es un modelo más que comparar.
  const deMotor = (m: ModeloSandbox) => Object.keys(elegidos).filter((c) => c.startsWith(`${m.clave}:`));
  const anadirVoz = (m: ModeloSandbox, voz: string) => setElegidos((x) => ({ ...x, [`${m.clave}:${voz}`]: { donde: suSitio(m, `${m.clave}:${voz}`), repetir: false } }));
  const cambiarVoz = (m: ModeloSandbox, de: string, voz: string) => setElegidos((x) => Object.fromEntries(Object.entries(x).map(([c, e]) => (c === de ? [`${m.clave}:${voz}`, { ...e, repetir: false }] : [c, e]))));
  const quitarVoces = (l: string[]) => setElegidos((x) => Object.fromEntries(Object.entries(x).filter(([c]) => !l.includes(c))));

  const opciones = <T extends string>(valor: T, l: readonly (readonly [T, string])[], poner: (v: T) => void) => (
    <span className="segmentos">
      {l.map(([v, t]) => (
        <button key={v} type="button" aria-pressed={valor === v} className={valor === v ? "activo" : undefined} onClick={() => poner(v)}>
          {t}
        </button>
      ))}
    </span>
  );
  const grupo = (titulo: string, ayuda: string, l: ModeloSandbox[]) =>
    l.length > 0 && (
      <>
        <h4>
          {titulo} <small>{ayuda}</small>
        </h4>
        <ul className="desc-lista">
          {l.map((m) => {
            if (m.voces && !m.motivo) {
              const suyas = deMotor(m);
              const vozDe = (c: string) => c.slice(m.clave.length + 1);
              const libres = m.voces.filter((v) => !suyas.includes(`${m.clave}:${v}`));
              return (
                <li key={m.clave} className="sb-elegir sb-con-voces">
                  <label>
                    <input type="checkbox" checked={suyas.length > 0} onChange={() => (suyas.length ? quitarVoces(suyas) : anadirVoz(m, m.voces!.find((v) => probada(`${m.clave}:${v}`)) ?? m.voces![0]))} />
                    <span className="desc-nombre">{m.nombre}</span>
                    {!suyas.length && m.voces.some((v) => probada(`${m.clave}:${v}`)) && <span className="chip chip-verde">ya probado</span>}
                    <span className="num">{plural(m.voces.length, "voz", "voces")} · {m.donde === "cpu" ? "CPU" : m.donde ? "gráfica" : "gráfica o CPU"}</span>
                  </label>
                  {suyas.length > 0 && (
                    <div className="sb-voces">
                      {suyas.map((c) => (
                        <div key={c}>
                          <select aria-label={`Voz de ${m.nombre}`} value={vozDe(c)} onChange={(x) => cambiarVoz(m, c, x.target.value)}>
                            {[...new Set([vozDe(c), ...m.voces!])].filter((v) => v === vozDe(c) || libres.includes(v)).sort((a, b) => a.localeCompare(b, "es")).map((v) => (
                              <option key={v} value={v}>
                                {v[0].toUpperCase() + v.slice(1)}
                              </option>
                            ))}
                          </select>
                          {seElige(m) && opciones(elegidos[c].donde, SITIOS, (donde) => cambiar(c, { donde }))}
                          {hay.has(c) && tiene(c, elegidos[c].donde) && opciones(elegidos[c].repetir ? "si" : "no", [["no", "Mantener"], ["si", "Repetir"]] as const, (v) => cambiar(c, { repetir: v === "si" }))}
                          {suyas.length > 1 && <Boton icono={X} tipo="fantasma" pequeno title="Quitar esta voz" onClick={() => quitarVoces([c])} />}
                        </div>
                      ))}
                      {libres.length > 0 && (
                        <Boton icono={Plus} tipo="fantasma" pequeno onClick={() => anadirVoz(m, libres[0])}>
                          Otra voz
                        </Boton>
                      )}
                    </div>
                  )}
                </li>
              );
            }
            const e = elegidos[m.clave];
            // El que ya tiene resultado se puede comparar aunque ahora no se pueda repetir.
            if (m.motivo && !probada(m.clave))
              return (
                <li key={m.clave} className="sb-elegir sb-no-vale" aria-disabled>
                  <label>
                    <input type="checkbox" disabled />
                    <span className="desc-nombre">
                      {m.nombre}
                      <small>{m.motivo}</small>
                    </span>
                  </label>
                </li>
              );
            return (
              <li key={m.clave} className="sb-elegir">
                <label>
                  <input type="checkbox" checked={!!e} onChange={() => alternar(m.clave)} />
                  <span className="desc-nombre">{m.nombre}</span>
                  {!e && probada(m.clave) && <span className="chip chip-verde">ya probado</span>}
                  {m.va_en && (m.donde || !e) && <span className="num">{m.donde === "cpu" ? "CPU" : m.donde ? "gráfica" : "gráfica o CPU"}</span>}
                  {m.bytes != null && <span className="num">{bytes(m.bytes)}</span>}
                </label>
                {e && seElige(m) && opciones(e.donde, SITIOS, (donde) => cambiar(m.clave, { donde }))}
                {e && !m.motivo && tiene(m.clave, e.donde) && opciones(e.repetir ? "si" : "no", [["no", "Mantener"], ["si", "Repetir"]] as const, (v) => cambiar(m.clave, { repetir: v === "si" }))}
              </li>
            );
          })}
        </ul>
      </>
    );
  const t = buscar.trim().toLowerCase();
  const vistos = (lista ?? []).filter((m) => !t || m.nombre.toLowerCase().includes(t));
  const conGrafica = generar.some(([c, e]) => e.donde === "grafica" || /^(flujo|swap):/.test(c));
  const cambiada = hechas.length > 0 && !conResultado.size;

  return (
    <div className="velo" onMouseDown={onCerrar}>
      <div className="dialogo ancho desc sb-elegir-dialogo" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-modal aria-label="Probar modelos">
        <h3>Probar modelos</h3>
        <CajaTexto icono={Search} valor={buscar} onValor={setBuscar} placeholder="Buscar" autoFocus />
        {error && <p className="rojo">{error}</p>}
        {cambiada && <p className="tenue act-nota">La prueba ha cambiado desde la última vez: hay que volver a generarlos todos.</p>}
        <div className="sb-modelos">
          {grupo("Archivos", "los carga el Sandbox con llama.cpp", vistos.filter((m) => m.clave.startsWith("gguf:")))}
          {grupo("Flujos de ComfyUI", tipo === "video" ? "los que hacen un vídeo" : tipo === "fondo" ? "cada modelo de los que quitan el fondo" : tipo === "ampliar" ? "cada modelo de los que amplían" : tipo === "edicion" ? "los que editan una imagen con una instrucción" : "los que hacen una imagen con un prompt", vistos.filter((m) => m.clave.startsWith("flujo:")))}
          {grupo("Modelos", tipo === "decidir" ? "los de decidir: el Sandbox abre el suyo" : tipo === "musica" ? "el Sandbox abre el suyo: las canciones no van a tus carpetas" : "el Sandbox abre el suyo: el que usan los programas no se toca", vistos.filter((m) => m.clave.startsWith("voz:")))}
          {grupo("Llama-Swap", "con la configuración que usan los programas", vistos.filter((m) => m.clave.startsWith("swap:")))}
        </div>
        {lista?.length === 0 && <p className="tenue act-nota">{tipo === "decidir" ? "No hay ninguno. Los de decidir se conectan en Sandbox\\Candidatos, con su motor.toml." : tipo === "embeddings" ? "No hay ninguno de embeddings en formato GGUF. Se bajan en Modelos, a la carpeta Texto." : "No hay ninguno."}</p>}
        {tipo !== "embeddings" && tipo !== "oir" && tipo !== "decidir" && (
          <div className="sb-opciones">
            <Interruptor encendido={ciegas} onClick={() => setCiegas(!ciegas)} />
            <span>
              Comparar a ciegas
              <small>Las respuestas salen al acabar todos, sin decir de quién son.</small>
            </span>
          </div>
        )}
        {conGrafica && <p className="tenue act-nota">Espera su turno y ocupa la gráfica entera: se descarga lo que haya cargado. Si otro programa la necesita, se la deja y luego repite ese modelo.{["imagen", "edicion", "video", "fondo", "ampliar"].includes(tipo) && " Si ComfyUI está cerrado, se abre."}</p>}
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cancelar
          </Boton>
          <Boton icono={generar.length ? Play : Eye} tipo="primario" disabled={!lista || !todos.length || enviando} onClick={empezar}>
            {generar.length ? `Generar ${plural(generar.length, "modelo", "modelos")}` : todos.length ? `Comparar ${plural(todos.length, "modelo", "modelos")}` : "Elige alguno"}
          </Boton>
        </div>
      </div>
    </div>
  );
}
