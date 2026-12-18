import { Check, ChevronDown, Loader2, Play, Square, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Ficha, Pid } from "../api";
import { categoria } from "../categorias";
import { estadoVisible, useKLab } from "../estado";
import { memoria, porcentaje } from "../formato";

export function EstadoPill({ p, compacto = false }: { p: Ficha; compacto?: boolean }) {
  const { enCurso } = useKLab();
  const e = estadoVisible(p, enCurso[p.id]);
  const texto = { encendido: "En marcha", apagado: "Apagado", arrancando: "Arrancando…", cerrando: "Cerrando…" }[e];
  return (
    <span className={`pill pill-${e}`} title={texto}>
      {e === "arrancando" || e === "cerrando" ? <Loader2 className="girar" size={12} /> : <span className="punto" />}
      {!compacto && texto}
    </span>
  );
}

/** La imagen del programa; sin ella, el icono de su categoría. */
export function Avatar({ p, grande = false }: { p: Ficha; grande?: boolean }) {
  const { imagenes } = useKLab();
  const c = categoria(p.categoria);
  const Icono = c.icono;
  const img = imagenes[p.id];
  return (
    <span className={`avatar${grande ? " grande" : ""}${img ? " con-imagen" : ""}`} style={{ "--c": c.color } as React.CSSProperties}>
      {img ? <img src={img} alt="" draggable={false} /> : <Icono size={grande ? 24 : 17} />}
    </span>
  );
}

/** El nombre de una forma de arrancar. */
export function nombreForma(p: Ficha, i: number): string {
  const a = p.arrancar[i];
  return a?.nombre ?? (p.arrancar.length > 1 ? a?.lanzador.replace(/\.(vbs|ps1|bat|cmd|exe)$/i, "") : "Normal") ?? "";
}

/** Elegir con qué forma arranca (no lo arranca). */
export function FormasArranque({ p }: { p: Ficha }) {
  const { elegir } = useKLab();
  return (
    <div className="formas" role="radiogroup">
      {p.arrancar.map((a, i) => (
        <button key={i} type="button" role="radio" aria-checked={i === p.elegido} className={i === p.elegido ? "forma elegida" : "forma"} onClick={() => i !== p.elegido && elegir(p, i)}>
          <span className="forma-marca">{i === p.elegido && <Check size={12} strokeWidth={3} />}</span>
          <span className="forma-texto">
            <strong>{nombreForma(p, i)}</strong>
            <small>{a.lanzador}</small>
          </span>
        </button>
      ))}
    </div>
  );
}

/** Los procesos de un programa juntando los que se llaman igual («python.exe ×7»), en columnas. */
export function Procesos({ procesos }: { procesos: Pid[] }) {
  const grupos = new Map<string, Pid[]>();
  for (const x of procesos) grupos.set(x.nombre.toLowerCase(), [...(grupos.get(x.nombre.toLowerCase()) ?? []), x]);
  const suma = (xs: Pid[], f: (x: Pid) => number) => xs.reduce((s, x) => s + f(x), 0);
  const filas = [...grupos.values()].sort((a, b) => suma(b, (x) => x.vram_mb) - suma(a, (x) => x.vram_mb) || suma(b, (x) => x.memoria_mb) - suma(a, (x) => x.memoria_mb));
  return (
    <table className="tabla-procesos">
      <thead>
        <tr>
          <th>Proceso</th>
          <th className="num">CPU</th>
          <th className="num">RAM</th>
          <th className="num">VRAM</th>
          <th className="num">GPU</th>
        </tr>
      </thead>
      <tbody>
        {filas.map((xs) => {
          const rutas = [...new Set(xs.map((x) => x.exe).filter(Boolean))];
          const vram = suma(xs, (x) => x.vram_mb);
          const gpu = suma(xs, (x) => x.gpu);
          return (
            <tr key={xs[0].nombre} title={`${rutas.join("\n")}\nPID ${xs.map((x) => x.pid).join(", ")}`}>
              <td>
                <code>{xs[0].nombre}</code>
                {xs.length > 1 && <span className="veces">×{xs.length}</span>}
              </td>
              <td className="num">{porcentaje(suma(xs, (x) => x.cpu), 1)}</td>
              <td className="num">{memoria(suma(xs, (x) => x.memoria_mb))}</td>
              <td className={vram ? "num" : "num tenue"}>{vram ? memoria(vram) : "—"}</td>
              <td className={gpu >= 0.5 ? "num" : "num tenue"}>{gpu >= 0.5 ? porcentaje(gpu) : "—"}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function Barra({ valor, total, color, alto = 6, partes }: { valor: number; total: number; color?: string; alto?: number; partes?: { valor: number; color: string; titulo: string }[] }) {
  const pct = total > 0 ? Math.min(100, (valor / total) * 100) : 0;
  return (
    <div className="barra" style={{ height: alto }}>
      {partes ? (
        partes.map((x, i) => <div key={i} title={x.titulo} style={{ width: `${total > 0 ? (x.valor / total) * 100 : 0}%`, background: x.color }} />)
      ) : (
        <div style={{ width: `${pct}%`, background: color ?? (pct > 90 ? "var(--rojo)" : pct > 75 ? "var(--ambar)" : "var(--acento)") }} />
      )}
    </div>
  );
}

export function Boton({ icono: Icono, children, onClick, tipo = "normal", disabled, title, pequeno }: { icono?: LucideIcon; children?: ReactNode; onClick?: () => void; tipo?: "normal" | "primario" | "peligro" | "fantasma"; disabled?: boolean; title?: string; pequeno?: boolean }) {
  return (
    <button type="button" className={`btn btn-${tipo}${pequeno ? " btn-peq" : ""}${children ? "" : " btn-icono"}`} onClick={onClick} disabled={disabled} title={title}>
      {Icono && <Icono size={pequeno ? 14 : 15} />}
      {children}
    </button>
  );
}

/** Un menú que se abre con un botón y se cierra al pulsar fuera o con Escape. */
export function Menu({ boton, children, derecha = false }: { boton: (abrir: () => void, abierto: boolean) => ReactNode; children: (cerrar: () => void) => ReactNode; derecha?: boolean }) {
  const [abierto, setAbierto] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!abierto) return;
    const fuera = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setAbierto(false);
    const tecla = (e: KeyboardEvent) => e.key === "Escape" && setAbierto(false);
    document.addEventListener("mousedown", fuera);
    document.addEventListener("keydown", tecla);
    return () => {
      document.removeEventListener("mousedown", fuera);
      document.removeEventListener("keydown", tecla);
    };
  }, [abierto]);
  return (
    <div className="menu-ancla" ref={ref}>
      {boton(() => setAbierto((a) => !a), abierto)}
      {abierto && <div className={derecha ? "menu derecha" : "menu"}>{children(() => setAbierto(false))}</div>}
    </div>
  );
}

export function OpcionMenu({ icono: Icono, children, onClick, peligro, detalle }: { icono?: LucideIcon; children: ReactNode; onClick: () => void; peligro?: boolean; detalle?: string }) {
  return (
    <button type="button" className={peligro ? "opcion peligro" : "opcion"} onClick={onClick}>
      {Icono ? <Icono size={15} /> : <span style={{ width: 15 }} />}
      <span className="opcion-texto">
        {children}
        {detalle && <small>{detalle}</small>}
      </span>
    </button>
  );
}

/**
 * Arrancar o cerrar según el estado. Si tiene varias formas de arrancar, el desplegable elige con cuál (sin arrancarlo)
 * y el botón arranca con la elegida. Siempre del mismo ancho, para que las filas queden parejas; `soloIcono` para la
 * barra de la ficha.
 */
export function BotonMarcha({ p, pequeno, soloIcono }: { p: Ficha; pequeno?: boolean; soloIcono?: boolean }) {
  const { enCurso, arrancar, cerrar, elegir } = useKLab();
  const e = estadoVisible(p, enCurso[p.id]);
  const clase = soloIcono ? "marcha-boton icono" : "marcha-boton";
  const texto = (t: string) => (soloIcono ? undefined : t);
  if (e === "arrancando" || e === "cerrando")
    return (
      <span className={clase}>
        <Boton pequeno={pequeno} disabled icono={Loader2} title={e === "arrancando" ? "Arrancando…" : "Cerrando…"}>
          {texto(e === "arrancando" ? "Arrancando" : "Cerrando")}
        </Boton>
      </span>
    );
  if (e === "encendido")
    return p.cerrar ? (
      <span className={clase}>
        <Boton pequeno={pequeno} icono={Square} onClick={() => cerrar(p)} title={`Cerrar ${p.nombre}`}>
          {texto("Cerrar")}
        </Boton>
      </span>
    ) : (
      <span className={clase} />
    );
  if (!p.arrancar.length) return <span className={clase} />;
  if (p.arrancar.length === 1)
    return (
      <span className={clase}>
        <Boton pequeno={pequeno} tipo="primario" icono={Play} onClick={() => arrancar(p)} title={`Arrancar ${p.nombre}`}>
          {texto("Arrancar")}
        </Boton>
      </span>
    );
  return (
    <span className={`${clase} dividido`}>
      <Boton pequeno={pequeno} tipo="primario" icono={Play} onClick={() => arrancar(p)} title={`Arrancar: ${nombreForma(p, p.elegido)}`}>
        {texto("Arrancar")}
      </Boton>
      <Menu
        derecha
        boton={(abrir) => (
          <button type="button" className={`btn btn-primario btn-flecha${pequeno ? " btn-peq" : ""}`} onClick={abrir} title={`Forma de arrancar: ${nombreForma(p, p.elegido)}`}>
            <ChevronDown size={14} />
          </button>
        )}
      >
        {(cerrarMenu) => (
          <>
            <div className="menu-titulo">Arrancar con</div>
            {p.arrancar.map((a, i) => (
              <OpcionMenu
                key={i}
                icono={i === p.elegido ? Check : undefined}
                detalle={a.lanzador}
                onClick={() => {
                  cerrarMenu();
                  if (i !== p.elegido) elegir(p, i);
                }}
              >
                {nombreForma(p, i)}
              </OpcionMenu>
            ))}
          </>
        )}
      </Menu>
    </span>
  );
}

export function Confirmar({ titulo, texto, aceptar, peligro, onAceptar, onCancelar }: { titulo: string; texto: ReactNode; aceptar: string; peligro?: boolean; onAceptar: () => void; onCancelar: () => void }) {
  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && onCancelar();
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [onCancelar]);
  return (
    <div className="velo" onMouseDown={onCancelar}>
      <div className="dialogo" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-modal>
        <h3>{titulo}</h3>
        <div className="dialogo-texto">{texto}</div>
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCancelar}>
            Cancelar
          </Boton>
          <Boton tipo={peligro ? "peligro" : "primario"} onClick={onAceptar}>
            {aceptar}
          </Boton>
        </div>
      </div>
    </div>
  );
}

export function Vacio({ icono: Icono, titulo, texto }: { icono: LucideIcon; titulo: string; texto?: string }) {
  return (
    <div className="vacio">
      <Icono size={28} />
      <strong>{titulo}</strong>
      {texto && <span>{texto}</span>}
    </div>
  );
}

export function Panel({ titulo, accion, children, className }: { titulo?: ReactNode; accion?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`panel ${className ?? ""}`}>
      {(titulo || accion) && (
        <header className="panel-cabeza">
          <h3>{titulo}</h3>
          {accion}
        </header>
      )}
      {children}
    </section>
  );
}
