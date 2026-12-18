import { ChevronDown, Loader2, Play, Square, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Ficha } from "../api";
import { categoria } from "../categorias";
import { estadoVisible, useKLab } from "../estado";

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

export function Avatar({ p, grande = false }: { p: Ficha; grande?: boolean }) {
  const c = categoria(p.categoria);
  const Icono = c.icono;
  return (
    <span className={grande ? "avatar grande" : "avatar"} style={{ "--c": c.color } as React.CSSProperties}>
      <Icono size={grande ? 22 : 16} />
    </span>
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

/** Arrancar o cerrar según el estado; si tiene varias formas de arrancar, con un desplegable al lado. */
export function BotonMarcha({ p, pequeno }: { p: Ficha; pequeno?: boolean }) {
  const { enCurso, arrancar, cerrar } = useKLab();
  const e = estadoVisible(p, enCurso[p.id]);
  if (e === "arrancando" || e === "cerrando")
    return (
      <Boton pequeno={pequeno} disabled icono={Loader2}>
        {e === "arrancando" ? "Arrancando" : "Cerrando"}
      </Boton>
    );
  if (e === "encendido")
    return p.cerrar ? (
      <Boton pequeno={pequeno} icono={Square} onClick={() => cerrar(p)}>
        Cerrar
      </Boton>
    ) : null;
  if (!p.arrancar.length) return null;
  if (p.arrancar.length === 1)
    return (
      <Boton pequeno={pequeno} tipo="primario" icono={Play} onClick={() => arrancar(p)}>
        Arrancar
      </Boton>
    );
  return (
    <div className="dividido">
      <Boton pequeno={pequeno} tipo="primario" icono={Play} onClick={() => arrancar(p)} title={p.arrancar[0].nombre}>
        Arrancar
      </Boton>
      <Menu
        derecha
        boton={(abrir) => (
          <button type="button" className={`btn btn-primario btn-flecha${pequeno ? " btn-peq" : ""}`} onClick={abrir} title="Otras formas de arrancarlo">
            <ChevronDown size={14} />
          </button>
        )}
      >
        {(cerrarMenu) =>
          p.arrancar.map((a, i) => (
            <OpcionMenu
              key={i}
              icono={Play}
              detalle={a.lanzador}
              onClick={() => {
                cerrarMenu();
                arrancar(p, i);
              }}
            >
              {a.nombre ?? a.lanzador}
              {i === 0 ? " (normal)" : ""}
            </OpcionMenu>
          ))
        }
      </Menu>
    </div>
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
