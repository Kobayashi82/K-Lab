import { ArrowLeft, Check, Eye, EyeOff, FlaskConical, Loader2, Pencil, Play, Plus, Square, Trash2, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "../api";
import type { MarchaSandbox, Pasada, PruebaSandbox, ResumenPrueba } from "../api";
import { Boton, Confirmar, Panel, Vacio } from "../componentes/comunes";
import EditorPrueba from "../componentes/EditorPrueba";
import ElegirModelos from "../componentes/ElegirModelos";
import { useKLab } from "../estado";
import { hora, memoria, plural } from "../formato";
import { ir, type Ruta } from "../ruta";

const n1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const segundos = (s: number) => (s ? `${n1.format(s)} s` : "—");
const dondeVa = (p: { modelo: { clave: string }; donde: string }) => (p.donde === "cpu" && !p.modelo.clave.startsWith("swap:") ? "CPU" : "gráfica");
/** Un mismo modelo en la gráfica y en la CPU son dos que comparar. */
const claveDe = (p: Pasada) => `${p.modelo.clave}|${dondeVa(p)}`;
const PASOS = { espera: "en cola", turno: "esperando la gráfica", carga: "cargando", responde: "respondiendo", bien: "hecho", mal: "no ha podido", parado: "parado" };

/** Un orden que parece al azar pero siempre es el mismo para el mismo texto: a ciegas, las columnas no bailan. */
function peso(s: string) {
  let h = 2166136261;
  for (const c of s) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  h = Math.imul(h ^ (h >>> 15), 2246822507);
  return (h ^ (h >>> 13)) >>> 0;
}

/** Lo que está en marcha: cada modelo, por dónde va, y parar. */
function EnMarcha({ m }: { m: MarchaSandbox }) {
  const { hacer } = useKLab();
  return (
    <Panel titulo={m.fin ? "Última vez" : "En marcha"} accion={!m.fin && <Boton icono={Square} pequeno onClick={() => hacer("No se pudo parar", api.sandboxParar)}>Parar</Boton>}>
      <ul className="sb-pasos">
        {m.pasos.map((p, i) => (
          <li key={i} className={p.estado}>
            <span className="sb-paso-icono">{p.estado === "bien" ? <Check size={14} /> : p.estado === "mal" ? <TriangleAlert size={14} /> : ["turno", "carga", "responde"].includes(p.estado) ? <Loader2 size={14} className="girar" /> : <span className="punto-apagado" />}</span>
            <span className="sb-paso-nombre">
              {p.modelo.nombre}
              {p.mensaje && <small>{p.mensaje}</small>}
            </span>
            <span className="tenue">
              {PASOS[p.estado]}
              {p.estado === "responde" && ` ${p.hechos}/${m.textos}`}
            </span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

function Lista({ pruebas, marcha, nueva }: { pruebas: ResumenPrueba[]; marcha: MarchaSandbox | null; nueva: () => void }) {
  return (
    <div className="pagina">
      <p className="pagina-texto tenue">Una prueba es un prompt y unos textos que se guardan. Todos los modelos responden a lo mismo, de uno en uno, y aquí se comparan sus respuestas, lo que tardan y lo que ocupan.</p>
      {marcha && !marcha.fin && <EnMarcha m={marcha} />}
      <div className="barra-acciones">
        <Boton icono={Plus} tipo="primario" onClick={nueva}>
          Nueva prueba
        </Boton>
      </div>
      {pruebas.length ? (
        <div className="sb-lista">
          {pruebas.map((p) => (
            <button key={p.id} type="button" className="sb-tarjeta" onClick={() => ir({ pagina: "sandbox", id: p.id })}>
              <strong>{p.nombre}</strong>
              <span className="sb-prompt">{p.prompt}</span>
              <small>
                {plural(p.textos, "texto", "textos")} · {p.modelos.length ? plural(p.modelos.length, "modelo probado", "modelos probados") : "sin probar"}
              </small>
            </button>
          ))}
        </div>
      ) : (
        <Vacio icono={FlaskConical} titulo="No hay pruebas" texto="Crea una con su prompt y sus textos." />
      )}
    </div>
  );
}

function Comparacion({ datos, pasadas, cambiar }: { datos: PruebaSandbox; pasadas: Pasada[]; cambiar: () => void }) {
  const { hacer } = useKLab();
  const [ocultos, setOcultos] = useState<string[]>([]);
  const [ciegas, setCiegas] = useState(false);
  const [quitar, setQuitar] = useState<Pasada | null>(null);
  const [votos, setVotos] = useState(datos.votos);
  useEffect(() => setVotos(datos.votos), [datos.votos]);

  const prueba = pasadas[0].prueba;
  const huella = pasadas[0].huella;
  const vistas = useMemo(() => pasadas.filter((p) => !ocultos.includes(claveDe(p))), [pasadas, ocultos]);
  const entre = useMemo(() => vistas.map((p) => p.id).sort(), [vistas]);
  const misma = (v: api.VotoSandbox) => v.huella === huella && v.entre.join() === entre.join();
  const suyos = votos.filter(misma);
  const referencias = datos.huella === huella ? datos.prueba.textos : prueba.textos;

  const votar = (texto: number, gana: string | null) =>
    hacer("No se pudo guardar el voto", async () => {
      const ya = suyos.find((v) => v.texto === texto);
      setVotos(await api.sandboxVotar(prueba.id, { huella, texto, entre, gana }, !!ya && ya.gana === gana));
    });
  const mejor = (f: (p: Pasada) => number, mayor = false) => {
    const v = vistas.map(f).filter((x) => x > 0);
    return vistas.length > 1 && v.length ? (mayor ? Math.max(...v) : Math.min(...v)) : null;
  };
  const columnas: { titulo: string; ayuda?: string; de: (p: Pasada) => number; ver: (x: number) => string; mayor?: boolean }[] = [
    { titulo: "Carga", ayuda: "Desde el disco hasta estar listo", de: (p) => p.carga_s, ver: segundos },
    { titulo: "1.ª en frío", ayuda: "Cargar y responder entero al primer texto", de: (p) => p.frio_s, ver: segundos },
    { titulo: "Ya cargado", ayuda: "La misma respuesta, sin tener que cargar", de: (p) => p.caliente_s, ver: segundos },
    { titulo: "Tokens/s", ayuda: "De media, mientras escribe", de: (p) => p.tps, ver: (x) => (x ? n1.format(x) : "—"), mayor: true },
    { titulo: "VRAM", ayuda: "Lo más que ha ocupado", de: (p) => p.vram_mb, ver: (x) => (x ? memoria(x) : "—") },
    { titulo: "RAM", ayuda: "Lo más que ha ocupado", de: (p) => p.ram_mb, ver: (x) => (x ? memoria(x) : "—") },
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
            Elige la mejor respuesta de cada texto sin saber de quién es. El orden cambia en cada uno. Llevas {suyos.length} de {prueba.textos.length}.
          </p>
        ) : (
          <div className="sb-tabla">
            <table className="tabla-uso">
              <thead>
                <tr>
                  <th>Modelo</th>
                  {columnas.map((c) => (
                    <th key={c.titulo} className="num" title={c.ayuda}>
                      {c.titulo}
                    </th>
                  ))}
                  <th className="num" title="Los textos en los que lo has preferido, entre los que se ven ahora">
                    Preferido
                  </th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {pasadas.map((p) => {
                  const ve = !ocultos.includes(claveDe(p));
                  const fallos = p.respuestas.filter((r) => r.error).length;
                  return (
                    <tr key={p.id} className={ve ? undefined : "sb-oculto"}>
                      <td>
                        <label className="sb-modelo">
                          <input type="checkbox" checked={ve} onChange={() => setOcultos((l) => (ve ? [...l, claveDe(p)] : l.filter((x) => x !== claveDe(p))))} />
                          <span>
                            {p.modelo.nombre}
                            <small>
                              {dondeVa(p)}
                              {p.en_grafica != null && p.en_grafica < 100 && <b title="No cabe entero: el resto va en la RAM, con la CPU"> · solo cabe el {p.en_grafica} %</b>} · {hora(p.cuando)}
                              {fallos > 0 && <b className="rojo"> · {plural(fallos, "fallo", "fallos")}</b>}
                              {p.acompanado && <b className="ambar" title="Otro programa usaba la gráfica a la vez: los tiempos no son de fiar"> · con otro a la vez</b>}
                            </small>
                          </span>
                        </label>
                      </td>
                      {columnas.map((c) => (
                        <td key={c.titulo} className={ve && c.de(p) === mejor(c.de, c.mayor) ? "num sb-mejor" : "num"}>
                          {c.ver(c.de(p))}
                        </td>
                      ))}
                      <td className="num">{ve && suyos.length ? suyos.filter((v) => v.gana === p.id).length : "—"}</td>
                      <td>
                        <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar este resultado" onClick={() => setQuitar(p)} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </Panel>

      {prueba.textos.map((t, i) => {
        const orden = ciegas ? [...vistas].sort((a, b) => peso(`${i}${huella}${a.id}`) - peso(`${i}${huella}${b.id}`)) : vistas;
        const voto = suyos.find((v) => v.texto === i);
        return (
          <section key={i} className="sb-texto">
            <header>
              <span className="sb-numero">{i + 1}</span>
              <p>{t.texto}</p>
            </header>
            {referencias[i]?.referencia && (
              <p className="sb-referencia">
                <small>Referencia</small>
                {referencias[i].referencia}
              </p>
            )}
            <div className="sb-respuestas">
              {orden.map((p, k) => {
                const r = p.respuestas[i];
                if (!r) return null;
                const gana = voto?.gana === p.id;
                return (
                  <article key={p.id} className={gana ? "gana" : undefined}>
                    <div className="sb-quien">
                      <strong>{ciegas ? `Respuesta ${String.fromCharCode(65 + k)}` : p.modelo.nombre}</strong>
                      {vistas.length > 1 && (
                        <Boton icono={Check} tipo={gana ? "primario" : "fantasma"} pequeno title={gana ? "Quitar el voto" : "Esta es la mejor"} onClick={() => votar(i, p.id)} />
                      )}
                    </div>
                    <div className={r.error ? "sb-salida rojo" : "sb-salida"}>{r.error ?? r.texto}</div>
                    {!ciegas && !r.error && (
                      <small className="tenue">
                        {segundos(r.total_s)} · {plural(r.tokens, "token", "tokens")}
                        {r.cortada && <b className="ambar"> · cortada al llegar al tope</b>}
                      </small>
                    )}
                  </article>
                );
              })}
            </div>
            {vistas.length > 1 && (
              <button type="button" className={voto && voto.gana === null ? "filtro activo" : "filtro"} onClick={() => votar(i, null)}>
                Igual de bien
              </button>
            )}
          </section>
        );
      })}
      {quitar && (
        <Confirmar
          titulo="Quitar este resultado"
          texto={`Se borran las respuestas y las medidas de ${quitar.modelo.nombre} en esta prueba. El modelo no se toca.`}
          aceptar="Quitar"
          peligro
          onCancelar={() => setQuitar(null)}
          onAceptar={async () => {
            const x = quitar;
            setQuitar(null);
            if (await hacer("No se pudo quitar", () => api.sandboxQuitar(prueba.id, x.id))) cambiar();
          }}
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
  const [borrando, setBorrando] = useState(false);
  const [version, setVersion] = useState<string | null>(null);

  const cargar = useCallback(async () => {
    try {
      setDatos(await api.sandboxPrueba(id));
      setError(null);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  }, [id]);
  const suya = marcha?.prueba === id ? marcha : null;
  // Cada modelo que acaba trae un resultado nuevo.
  const acabados = suya?.pasos.filter((p) => p.estado === "bien").length ?? 0;
  useEffect(() => {
    cargar();
  }, [cargar, acabados, suya?.fin]);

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
  return (
    <div className="pagina">
      <div className="barra-acciones sb-cabeza">
        {volver}
        <h2 className="sb-titulo">{datos.prueba.nombre}</h2>
        <Boton icono={Trash2} tipo="fantasma" title="Borrar la prueba" disabled={!!suya && !suya.fin} onClick={() => setBorrando(true)} />
        <Boton icono={Pencil} disabled={!!suya && !suya.fin} onClick={() => setEditando(true)}>
          Editar
        </Boton>
        <Boton icono={Play} tipo="primario" disabled={ocupado} title={ocupado ? "Ya hay una prueba en marcha" : undefined} onClick={() => setEligiendo(true)}>
          Probar modelos
        </Boton>
      </div>
      <pre className="sb-elprompt">{datos.prueba.prompt}</pre>
      {suya && (!suya.fin || suya.pasos.some((p) => p.estado !== "bien")) && <EnMarcha m={suya} />}
      {versiones.length > 1 && (
        <div className="filtros">
          {versiones.map((v) => {
            const u = datos.pasadas.find((p) => p.huella === v);
            return (
              <button key={v} type="button" className={v === actual ? "filtro activo" : "filtro"} onClick={() => setVersion(v)}>
                {v === datos.huella ? "Como está ahora" : `Como era el ${u ? hora(u.cuando) : ""}`}
              </button>
            );
          })}
        </div>
      )}
      {pasadas.length ? (
        <Comparacion key={actual} datos={datos} pasadas={pasadas} cambiar={cargar} />
      ) : (
        <Vacio icono={FlaskConical} titulo={datos.pasadas.length ? "La prueba ha cambiado" : "Aún no la ha pasado ningún modelo"} texto={datos.pasadas.length ? "Los resultados de antes no se pueden comparar con lo que hay ahora. Vuelve a pasar los modelos." : `${plural(datos.prueba.textos.length, "texto", "textos")} listos. Elige qué modelos quieres comparar.`} />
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
      {eligiendo && (
        <ElegirModelos
          id={id}
          hechos={datos.pasadas.filter((p) => p.huella === datos.huella).map(claveDe)}
          onCerrar={() => setEligiendo(false)}
          onEmpezada={() => {
            setEligiendo(false);
            setVersion(null);
            mirar();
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
      {ruta.id ? <Una key={ruta.id} id={ruta.id} marcha={todo.marcha} mirar={mirar} /> : <Lista pruebas={todo.pruebas} marcha={todo.marcha} nueva={() => setNueva(true)} />}
      {nueva && (
        <EditorPrueba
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
