import { AlertTriangle, CheckCircle2, ChevronDown, Download, ExternalLink, Loader2, RefreshCw, Square, Undo2, X, XCircle } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import type { Ficha, Novedad, NovedadesDe, PaqueteViejo, Pedido } from "../api";
import { useKLab } from "../estado";
import { bytes, duracion, hace, hora, plural } from "../formato";
import { Boton, Confirmar } from "./comunes";

/** Lo que espera la confirmación. */
interface Pendiente { titulo: string; texto: React.ReactNode; aceptar: string; pedido: Pedido }

const cuando = (f: string | null) => (f ? new Date(f).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" }) : null);
const abrir = (url: string) => window.open(url, "_blank", "noopener");

/** Las notas de lo que cambia, plegadas. */
function Cambios({ n }: { n: Novedad }) {
  const [abierto, setAbierto] = useState(false);
  if (!n.cambios.length) return null;
  return (
    <>
      <button type="button" className="desplegar" aria-expanded={abierto} onClick={() => setAbierto(!abierto)}>
        <ChevronDown size={14} /> Qué cambia ({n.cambios.length})
      </button>
      {abierto && (
        <ul className="act-cambios">
          {n.cambios.map((c, i) => (
            <li key={i}>
              <strong>{c.titulo}</strong>
              {cuando(c.fecha) && <small>{cuando(c.fecha)}</small>}
              {c.texto && <p>{c.texto}</p>}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** La actualización en marcha o cómo acabó la última. */
export function Trabajo({ p }: { p: Ficha }) {
  const { hacer, refrescar } = useKLab();
  const [parar, setParar] = useState(false);
  const t = p.trabajo;
  if (!t) return null;
  if (t.fin === null)
    return (
      <div className="act-trabajo">
        <Loader2 size={16} className="girar" />
        <span>
          <strong>{t.que}</strong>
          <small>
            {t.paso} · {duracion(Date.now() / 1000 - t.inicio)}
          </small>
        </span>
        <Boton icono={Square} pequeno tipo="fantasma" onClick={() => setParar(true)} title="Parar">
          Parar
        </Boton>
        {parar && (
          <Confirmar
            titulo="¿Parar la actualización?"
            texto={`${p.nombre} puede quedar a medias. Si pasa, se arregla volviendo a actualizar o volviendo a la versión anterior.`}
            aceptar="Parar"
            onCancelar={() => setParar(false)}
            onAceptar={() => (setParar(false), hacer("No se pudo parar", () => api.actualizarParar(p.id)))}
          />
        )}
      </div>
    );
  return (
    <div className={t.bien ? "act-trabajo bien" : "act-trabajo mal"}>
      {t.bien ? <CheckCircle2 size={16} /> : <XCircle size={16} />}
      <span>
        <strong>{t.bien ? t.mensaje : `${t.que}: no ha podido ser`}</strong>
        <small>{t.bien ? `${hora(t.fin)} · ${duracion(t.fin - t.inicio)}` : t.mensaje}</small>
      </span>
      <button type="button" className="btn btn-fantasma btn-icono btn-peq" title="Quitar este aviso" onClick={() => api.actualizarVisto(p.id).then(refrescar)}>
        <X size={14} />
      </button>
    </div>
  );
}

const MAX_RETENIDOS = 200;

function Paquetes({ p, d, choques, pedir, ocupado }: { p: Ficha; d: NovedadesDe; choques: string[] | null; pedir: (x: Pendiente) => void; ocupado: boolean }) {
  const [abierto, setAbierto] = useState(false);
  const [retenidos, setRetenidos] = useState(false);
  const [elegidos, setElegidos] = useState<string[]>([]);
  const lista = d.paquetes;
  const entornos = [...new Set(lista.map((x) => x.entorno))];
  const libres = lista.filter((x) => !x.retenido.length);
  const fijos = lista.filter((x) => x.retenido.length);
  if (!choques) return null;
  const mal = [...choques, ...d.faltan];
  const estado = mal.length ? (
    <>
      <p className="act-al-dia act-mal">
        <AlertTriangle size={15} /> Paquetes de Python: {plural(mal.length, "problema", "problemas")}
      </p>
      <ul className="act-faltan">
        {mal.map((x) => (
          <li key={x}>{x}</li>
        ))}
      </ul>
      {d.faltan.length > 0 && <p className="tenue act-nota">Solo importa si usas la parte del nodo que lo necesita. Si te funciona, no hay que hacer nada.</p>}
    </>
  ) : d.paquetes_error ? (
    <p className="rojo">No se han podido comprobar los paquetes de Python: {d.paquetes_error}</p>
  ) : (
    <p className="act-al-dia">
      <CheckCircle2 size={15} /> Paquetes de Python: en orden
    </p>
  );
  if (!p.paquetes_sueltos || !lista.length) return <div className="act-paquetes">{estado}</div>;
  const subir = (entorno: string, nombres: string[]) =>
    pedir({
      titulo: nombres.length === 1 ? `Actualizar ${nombres[0]}` : `Actualizar ${nombres.length} paquetes`,
      texto: (
        <>
          Se instalan en el Python de {p.nombre} sin tocar PyTorch. Si algo deja de encajar con lo demás, K-Lab lo deja todo como estaba.
          <span className="act-lista-nombres">{libres.filter((x) => x.entorno === entorno && nombres.includes(x.nombre)).map((x) => `${x.nombre} ${x.instalada} → ${x.ultima}`).join("\n")}</span>
        </>
      ),
      aceptar: "Actualizar",
      pedido: { que: "paquetes", entorno, nombres },
    });
  const fila = (x: PaqueteViejo) => {
    const clave = `${x.entorno}|${x.nombre}`;
    const libre = !x.retenido.length;
    return (
      <li key={clave} title={libre ? undefined : x.retenido.join("\n")}>
        {libre && <input type="checkbox" aria-label={x.nombre} checked={elegidos.includes(clave)} onChange={() => setElegidos((e) => (e.includes(clave) ? e.filter((y) => y !== clave) : [...e, clave]))} />}
        <span>{x.nombre}</span>
        <code>
          {x.instalada} → {x.ultima}
        </code>
        {!libre && <small>{x.retenido[0] + (x.retenido.length > 1 ? ` y ${x.retenido.length - 1} más` : "")}</small>}
      </li>
    );
  };
  return (
    <div className="act-paquetes">
      {estado}
      <button type="button" className="desplegar" aria-expanded={abierto} onClick={() => setAbierto(!abierto)}>
        <ChevronDown size={14} /> Versiones más nuevas, por si un nodo las pide
      </button>
      {abierto && (
        <>
          <p className="tenue act-nota">{p.nombre} funciona con los que tiene: sube solo el que te pida un nodo. Hay {libres.length} que se pueden subir y {fijos.length} retenidos.</p>
          {entornos.map((e) => {
            const suyos = libres.filter((x) => x.entorno === e);
            const marcados = suyos.filter((x) => elegidos.includes(`${e}|${x.nombre}`)).map((x) => x.nombre);
            return (
              <div key={e}>
                {entornos.length > 1 && <code className="tenue">{e}</code>}
                <ul className="act-tabla">{suyos.map(fila)}</ul>
                {suyos.length > 0 && (
                  <Boton icono={Download} pequeno disabled={ocupado || !marcados.length} onClick={() => subir(e, marcados)}>
                    {marcados.length ? `Actualizar ${marcados.length === 1 ? marcados[0] : `los ${marcados.length} marcados`}` : "Marca los que quieras actualizar"}
                  </Boton>
                )}
              </div>
            );
          })}
          {fijos.length > 0 && (
            <>
              <button type="button" className="desplegar" aria-expanded={retenidos} onClick={() => setRetenidos(!retenidos)}>
                <ChevronDown size={14} /> Los {fijos.length} retenidos, y por quién
              </button>
              {retenidos && <ul className="act-tabla">{fijos.slice(0, MAX_RETENIDOS).map(fila)}</ul>}
            </>
          )}
        </>
      )}
    </div>
  );
}

const seCierra = (p: Ficha) => p.ahora.encendido && !p.actualizar?.en_marcha;
const NotaCerrar = () => <strong> Está en marcha: se cierra y, al acabar, se vuelve a arrancar.</strong>;

/** Lo que se pregunta antes de actualizar un programa. */
function paraPrograma(p: Ficha, n: Novedad | null | undefined): Pendiente {
  return {
    titulo: `Actualizar ${p.nombre}`,
    texto: (
      <>
        {n?.hay && (
          <>
            De <code>{n.instalada}</code> a <code>{n.ultima}</code>.{" "}
          </>
        )}
        {n?.bytes ? `Descarga: ${bytes(n.bytes)}. ` : "No se sabe cuánto hay que bajar. "}
        {p.actualizar?.aviso} Antes se guarda una copia para poder volver.
        {seCierra(p) && <NotaCerrar />}
      </>
    ),
    aceptar: "Actualizar",
    pedido: { que: "programa" },
  };
}

/** Lo que se pregunta antes de actualizar unos nodos, con los avisos de cada uno. */
function paraNodos(p: Ficha, l: Novedad[]): Pendiente {
  return {
    titulo: l.length === 1 ? `Actualizar ${l[0].nombre}` : `Actualizar ${l.length} nodos`,
    texto: (
      <>
        De cada uno se guarda la versión de ahora. Si piden otros paquetes, se instalan sin tocar PyTorch.
        {p.ahora.encendido && <NotaCerrar />}
        <span className="act-avisos">
          {l
            .filter((x) => x.aviso)
            .map((x) => (
              <span key={x.nombre} className="act-aviso">
                <AlertTriangle size={14} />
                <span>
                  <strong>{x.nombre}</strong> {x.aviso}.
                </span>
              </span>
            ))}
        </span>
      </>
    ),
    aceptar: "Actualizar",
    pedido: { que: "nodos", nombres: l.map((x) => x.nombre) },
  };
}

/** Qué hay nuevo de un programa, de sus nodos y de sus paquetes, y los botones para ponerlo. */
export default function Actualizaciones({ p }: { p: Ficha }) {
  const { hacer, refrescar } = useKLab();
  const [d, setD] = useState<NovedadesDe | null>(null);
  const [choques, setChoques] = useState<string[] | null>(null);
  const [pendiente, setPendiente] = useState<Pendiente | null>(null);
  const marca = `${p.nuevo?.cuando ?? 0}|${p.trabajo?.fin ?? 0}`;

  const cargar = useCallback(() => {
    // Los paquetes que no encajan entre sí los dice el detalle, que los mira al momento.
    api.detalle(p.id).then((x) => setChoques(x.entornos.flatMap((e) => e.avisos)), () => {});
    return api.novedades(p.id).then(setD, () => {});
  }, [p.id]);
  useEffect(() => {
    cargar();
  }, [cargar, marca]);

  const ocupado = p.trabajo?.fin === null || p.mirando;
  const n = d?.programa;
  const nodos = d?.nodos.filter((x) => x.hay) ?? [];
  const todos = nodos.filter((x) => !x.grande);
  const fallos = d?.nodos.filter((x) => x.error) ?? [];
  const notaCerrar = p.ahora.encendido && <NotaCerrar />;
  const pedirPrograma = () => setPendiente(paraPrograma(p, n));
  const pedirNodos = (l: Novedad[]) => setPendiente(paraNodos(p, l));
  const volver = () =>
    setPendiente({
      titulo: `Volver a ${p.anterior}`,
      texto: (
        <>
          Se recupera la copia que se guardó antes de la última actualización, con sus paquetes.
          {p.actualizar?.copia.some((c) => c.includes("%")) && " Vuelven también sus datos (conversaciones) de aquel momento; los de ahora se apartan en las copias de K-Lab."}
          {notaCerrar}
        </>
      ),
      aceptar: "Volver",
      pedido: { que: "volver" },
    });

  if (!p.nuevo && !p.actualizar && !p.mirando) return null;
  return (
    <section>
      <h4 className="h-accion">
        Actualizaciones
        <span className="act-cuando">
          {p.mirando ? "comprobando…" : p.nuevo ? `comprobado hace ${hace(p.nuevo.cuando)}` : "sin comprobar todavía"}
          <button type="button" className="btn btn-fantasma btn-icono btn-peq" disabled={ocupado} onClick={() => hacer("No se pudo comprobar", () => api.novedadesMirar(p.id)).then(() => (refrescar(), cargar()))} title="Comprobar ahora si hay versiones nuevas">
            <RefreshCw size={13} className={p.mirando ? "girar" : undefined} />
          </button>
        </span>
      </h4>
      <Trabajo p={p} />

      {n?.error && (
        <p className="rojo">
          No se ha podido comprobar{n.error_desde ? ` desde hace ${hace(n.error_desde)}` : ""}: {n.error}
        </p>
      )}
      {n?.hay ? (
        <div className="act-nueva">
          <div className="act-nueva-cabeza">
            <span>
              <strong>{n.ultima}</strong>
              <small>{[`tienes ${n.instalada}`, cuando(n.fecha), n.bytes ? bytes(n.bytes) : null].filter(Boolean).join(" · ")}</small>
            </span>
            {n.url && <Boton icono={ExternalLink} pequeno tipo="fantasma" onClick={() => abrir(n.url!)} title="Verla en su página" />}
            {p.actualizar && (
              <Boton icono={Download} pequeno tipo="primario" disabled={ocupado} onClick={pedirPrograma}>
                Actualizar
              </Boton>
            )}
          </div>
          <Cambios n={n} />
        </div>
      ) : (
        n &&
        !n.error && (
          <p className="act-al-dia">
            <CheckCircle2 size={15} /> {p.nombre} está al día ({n.instalada}).
          </p>
        )
      )}
      {p.anterior && (
        <Boton icono={Undo2} pequeno tipo="fantasma" disabled={ocupado} onClick={volver}>
          Volver a {p.anterior}
        </Boton>
      )}

      {d && d.nodos.length > 0 && (
        <div className="act-nodos">
          <div className="act-sub">
            <strong>Nodos</strong>
            <span className="tenue">{nodos.length ? `${nodos.length} de ${d.nodos.length} con versión nueva` : `los ${d.nodos.length}, al día`}</span>
            <span className="hueco" />
            {todos.length > 1 && (
              <Boton icono={Download} pequeno disabled={ocupado} onClick={() => pedirNodos(todos)} title={todos.length < nodos.length ? "Menos los que dan un salto grande: esos, de uno en uno" : undefined}>
                Actualizar {todos.length}
              </Boton>
            )}
          </div>
          <ul className="act-tabla">
            {nodos.map((x) => (
              <li key={x.nombre} className="act-nodo">
                <span>
                  {x.nombre}
                  {x.aviso && (
                    <i title={x.aviso}>
                      <AlertTriangle size={13} />
                    </i>
                  )}
                </span>
                <code>
                  {x.instalada} → {x.ultima}
                </code>
                {x.url && (
                  <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => abrir(x.url!)} title="Ver en su página">
                    <ExternalLink size={13} />
                  </button>
                )}
                <button type="button" className="btn btn-fantasma btn-icono btn-peq" disabled={ocupado} onClick={() => pedirNodos([x])} title={`Actualizar ${x.nombre}`}>
                  <Download size={14} />
                </button>
              </li>
            ))}
            {d.nodos_con_copia.map((x) => (
              <li key={`volver-${x}`} className="act-nodo">
                <span className="tenue">{x}, actualizado</span>
                <Boton
                  icono={Undo2}
                  pequeno
                  tipo="fantasma"
                  disabled={ocupado}
                  onClick={() => setPendiente({ titulo: `Volver a la versión anterior de ${x}`, texto: <>Se recupera el nodo como estaba antes de actualizarlo.{notaCerrar}</>, aceptar: "Volver", pedido: { que: "volver_nodo", nombre: x } })}
                >
                  Volver a la anterior
                </Boton>
              </li>
            ))}
          </ul>
          {fallos.length > 0 && (
            <p className="tenue act-nota" title={fallos.map((x) => `${x.nombre}: ${x.error}`).join("\n")}>
              No se ha podido comprobar {plural(fallos.length, "nodo", "nodos")}: {fallos.map((x) => x.nombre).join(", ")}.
            </p>
          )}
        </div>
      )}

      {d && p.python.length > 0 && p.nuevo && <Paquetes p={p} d={d} choques={choques} pedir={setPendiente} ocupado={ocupado} />}

      {pendiente && (
        <Confirmar
          titulo={pendiente.titulo}
          texto={pendiente.texto}
          aceptar={pendiente.aceptar}
          onCancelar={() => setPendiente(null)}
          onAceptar={() => {
            setPendiente(null);
            hacer("No se pudo empezar", () => api.actualizar(p.id, pendiente.pedido));
          }}
        />
      )}
    </section>
  );
}

type Parte = "programa" | "nodos";

/** El panel del Resumen: una fila por cada cosa que tiene versión nueva, con su botón, y lo que se está actualizando. */
export function PanelNovedades({ programas, abrirFicha }: { programas: Ficha[]; abrirFicha: (id: string) => void }) {
  const { hacer, refrescar } = useKLab();
  const [pendiente, setPendiente] = useState<{ id: string; p: Pendiente } | null>(null);
  const [pedida, setPedida] = useState<string | null>(null);

  const empezar = (id: string, pedido: Pedido) => hacer("No se pudo empezar", () => api.actualizar(id, pedido)).then(refrescar);
  /** Empieza ya; solo pregunta si hay que cerrar el programa o si algún nodo tiene un aviso. */
  const pulsar = async (p: Ficha, parte: Parte) => {
    setPedida(`${p.id}|${parte}`);
    await hacer("No se pudo empezar", async () => {
      const d = await api.novedades(p.id);
      const nodos = d.nodos.filter((x) => x.hay && !x.grande);
      const x = parte === "programa" ? paraPrograma(p, d.programa) : paraNodos(p, nodos);
      if (parte === "programa" ? seCierra(p) : p.ahora.encendido || nodos.some((n) => n.aviso)) setPendiente({ id: p.id, p: x });
      else await api.actualizar(p.id, x.pedido);
    });
    await refrescar();
    setPedida(null);
  };

  const fila = (p: Ficha, clave: string, texto: string, derecha?: React.ReactNode, que?: string, estado?: React.ReactNode) => (
    <li key={`${p.id}|${clave}`} className="nov-fila">
      <button type="button" className="nov-abrir" onClick={() => abrirFicha(p.id)} title={texto}>
        <strong>{p.nombre}</strong>
        {que && <span>{que}</span>}
        <span className="tenue" data-cortable>
          {texto}
        </span>
        {estado}
      </button>
      {derecha}
    </li>
  );
  const botonDe = (p: Ficha, parte: Parte, titulo: string) => (
    <button type="button" className="btn btn-fantasma btn-icono btn-peq nov-actualizar" disabled={pedida !== null || p.mirando} onClick={() => pulsar(p, parte)} title={titulo} aria-label={titulo}>
      {pedida === `${p.id}|${parte}` ? <Loader2 size={15} className="girar" /> : <Download size={15} />}
    </button>
  );

  return (
    <>
      <ul className="nov-lista">
        {programas.flatMap((p) => {
          const t = p.trabajo;
          if (t?.fin === null) return [fila(
                p,
                "trabajo",
                t.paso,
                <span className="nov-girando">
                  <Loader2 size={15} className="girar" />
                </span>,
              )];
          const filas = [];
          if (t)
            filas.push(
              fila(
                p,
                "trabajo",
                t.bien ? t.mensaje : `Ha fallado: ${t.mensaje}`,
                <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => hacer("No se pudo quitar", () => api.actualizarVisto(p.id)).then(refrescar)} title="Quitar de la lista" aria-label="Quitar de la lista">
                  <X size={15} />
                </button>,
                undefined,
                t.bien ? <CheckCircle2 size={15} className="verde" /> : <XCircle size={15} className="rojo" />,
              ),
            );
          if (p.nuevo?.avisar)
            filas.push(fila(p, "programa", [p.nuevo.ultima, p.nuevo.bytes ? bytes(p.nuevo.bytes) : null].filter(Boolean).join(" · "), p.actualizar && botonDe(p, "programa", `Actualizar ${p.nombre}`)));
          if (p.nuevo?.nodos) filas.push(fila(p, "nodos", plural(p.nuevo.nodos, "con versión nueva", "con versión nueva"), botonDe(p, "nodos", `Actualizar ${plural(p.nuevo.nodos, "nodo", "nodos")} de ${p.nombre}`), "nodos"));
          const mal = (p.nuevo?.fallos ?? []).filter((x) => x.avisar);
          if (mal.length)
            filas.push(
              <li key={`${p.id}|fallo`} className="nov-fila nov-fallo">
                <button type="button" className="nov-abrir" onClick={() => abrirFicha(p.id)} title={mal.map((x) => [x.nodo, x.motivo].filter(Boolean).join(": ")).join("\n")}>
                  <AlertTriangle size={15} className="ambar" />
                  <span>
                    <strong>{p.nombre}</strong>
                    <small>
                      {mal.length === 1 ? `${mal[0].nodo ? `${mal[0].nodo}: ` : ""}no se puede comprobar desde hace ${hace(mal[0].desde)}` : `${mal.length} cosas no se pueden comprobar, la primera desde hace ${hace(Math.min(...mal.map((x) => x.desde)))}`}
                    </small>
                    <small>{mal[0].motivo}</small>
                  </span>
                </button>
                <button type="button" className="btn btn-fantasma btn-icono btn-peq" disabled={p.mirando} onClick={() => hacer("No se pudo comprobar", () => api.novedadesMirar(p.id)).then(refrescar)} title="Volver a probar" aria-label={`Volver a comprobar ${p.nombre}`}>
                  <RefreshCw size={15} className={p.mirando ? "girar" : undefined} />
                </button>
              </li>,
            );
          return filas;
        })}
      </ul>
      {pendiente && (
        <Confirmar
          titulo={pendiente.p.titulo}
          texto={pendiente.p.texto}
          aceptar={pendiente.p.aceptar}
          onCancelar={() => setPendiente(null)}
          onAceptar={() => {
            setPendiente(null);
            empezar(pendiente.id, pendiente.p.pedido);
          }}
        />
      )}
    </>
  );
}

/** Cuántos programas tienen algo que avisar (la versión o sus nodos). */
export const conNovedades = (l: Ficha[]) => l.filter((p) => p.nuevo?.avisar || p.nuevo?.nodos).length;

/** Si hay algo que no se puede comprobar y merece salir en el Resumen. */
export const conFallos = (l: Ficha[]) => l.some((p) => p.nuevo?.fallos.some((x) => x.avisar));
