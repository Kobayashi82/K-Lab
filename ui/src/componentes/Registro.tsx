import { ArrowDownToLine, Copy, ExternalLink, Maximize2, Minimize2, Search, TerminalSquare } from "lucide-react";
import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import * as api from "../api";
import type { Ficha, Trozo } from "../api";
import { useKLab } from "../estado";
import CajaTexto from "./CajaTexto";
import { bytes, hace } from "../formato";

/** Las líneas que se guardan como mucho (las más viejas se van). */
const MAX_LINEAS = 6000;
const CADA_MS = 1000;

// ---------- Colores ANSI ----------

interface Estilo { fg?: string; negrita?: boolean; tenue?: boolean }
interface Tramo { texto: string; e: Estilo }

const PALETA = ["#5c6370", "#f87171", "#34d399", "#f5b14c", "#60a5fa", "#c084fc", "#22d3ee", "#d1d5db"];
const BRILLANTE = ["#7d8699", "#fca5a5", "#6ee7b7", "#fcd34d", "#93c5fd", "#d8b4fe", "#67e8f9", "#f9fafb"];

/** Cualquier secuencia de escape que no sea de color (mover el cursor, títulos de ventana...). */
const OTRAS = /\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b\[[0-9;?]*[A-Za-ln-z]|\x1b[()][A-Za-z0-9]|\x1b[=>]/g;

function tramos(linea: string): Tramo[] {
  const out: Tramo[] = [];
  let e: Estilo = {};
  const partes = linea.replace(OTRAS, "").split(/\x1b\[([0-9;]*)m/);
  partes.forEach((p, i) => {
    if (i % 2 === 0) {
      if (p) out.push({ texto: p, e });
      return;
    }
    const codigos = p === "" ? [0] : p.split(";").map(Number);
    e = { ...e };
    for (let k = 0; k < codigos.length; k++) {
      const c = codigos[k];
      if (c === 0) e = {};
      else if (c === 1) e.negrita = true;
      else if (c === 2) e.tenue = true;
      else if (c === 22) e.negrita = e.tenue = false;
      else if (c >= 30 && c <= 37) e.fg = PALETA[c - 30];
      else if (c >= 90 && c <= 97) e.fg = BRILLANTE[c - 90];
      else if (c === 39) e.fg = undefined;
      else if (c === 38 && codigos[k + 1] === 5) {
        const n = codigos[k + 2];
        e.fg = n < 8 ? PALETA[n] : n < 16 ? BRILLANTE[n - 8] : undefined;
        k += 2;
      } else if (c === 38 && codigos[k + 1] === 2) {
        e.fg = `rgb(${codigos[k + 2]},${codigos[k + 3]},${codigos[k + 4]})`;
        k += 4;
      }
    }
  });
  return out;
}

/** Sin colores: para buscar y copiar. */
const plano = (l: string) => l.replace(OTRAS, "").replace(/\x1b\[[0-9;]*m/g, "");

/**
 * Una línea como la vería una terminal: `\r` vuelve al principio y lo que sigue la sobrescribe (las barras de
 * progreso), salvo el `\r` de un fin de línea de Windows.
 */
function comoTerminal(l: string): string {
  const sin = l.endsWith("\r") ? l.slice(0, -1) : l;
  const i = sin.lastIndexOf("\r");
  return i < 0 ? sin : sin.slice(i + 1);
}

// ---------- El visor ----------

interface Lectura {
  lineas: string[];
  /** La última línea, si aún no ha acabado (una barra de progreso que se va rehaciendo). */
  pendiente: string;
  fin: number | null;
  tamano: number;
  omitido: number;
  modificado: number | null;
  /** `null`: el archivo aún no existe. */
  hay: boolean | null;
  error: string | null;
}

const VACIA: Lectura = { lineas: [], pendiente: "", fin: null, tamano: 0, omitido: 0, modificado: null, hay: null, error: null };

function anadir(l: Lectura, t: Trozo): Lectura {
  const base = t.nuevo ? { lineas: [] as string[], pendiente: "" } : l;
  const partes = (base.pendiente + t.texto).split("\n");
  const pendiente = partes.pop() ?? "";
  let lineas = partes.length ? base.lineas.concat(partes.map(comoTerminal)) : base.lineas;
  if (lineas.length > MAX_LINEAS) lineas = lineas.slice(lineas.length - MAX_LINEAS);
  return { lineas, pendiente, fin: t.fin, tamano: t.tamano, omitido: t.nuevo ? t.omitido : l.omitido, modificado: t.modificado, hay: true, error: null };
}

/** Lee un registro cada segundo mientras se ve, desde donde se quedó. */
function useRegistro(id: string, indice: number, activo: boolean): Lectura {
  const [l, setL] = useState<Lectura>(VACIA);
  const fin = useRef<number | null>(null);
  useEffect(() => {
    let vivo = true;
    let espera: ReturnType<typeof setTimeout>;
    fin.current = null;
    setL(VACIA);
    const leer = async () => {
      if (!document.hidden && activo) {
        try {
          const t = await api.registro(id, indice, fin.current ?? undefined);
          if (!vivo) return;
          if (t === null) {
            fin.current = null;
            setL({ ...VACIA, hay: false });
          } else if (t.nuevo || t.texto || t.fin !== fin.current) {
            fin.current = t.fin;
            setL((x) => anadir(x, t));
          } else {
            setL((x) => (x.modificado === t.modificado ? x : { ...x, modificado: t.modificado, tamano: t.tamano }));
          }
        } catch (e) {
          if (vivo) setL((x) => ({ ...x, error: String((e as Error).message ?? e) }));
        }
      }
      if (vivo) espera = setTimeout(leer, CADA_MS);
    };
    leer();
    return () => {
      vivo = false;
      clearTimeout(espera);
    };
  }, [id, indice, activo]);
  return l;
}

function Linea({ texto, buscar }: { texto: string; buscar: string }) {
  const t = useMemo(() => tramos(texto), [texto]);
  return (
    <div className="reg-linea">
      {t.length === 0
        ? "\u00a0"
        : t.map((x, i) => (
            <span key={i} style={{ color: x.e.fg, fontWeight: x.e.negrita ? 650 : undefined, opacity: x.e.tenue ? 0.6 : undefined }}>
              {buscar ? <Resaltar texto={x.texto} buscar={buscar} /> : x.texto}
            </span>
          ))}
    </div>
  );
}

function Resaltar({ texto, buscar }: { texto: string; buscar: string }) {
  const partes = texto.split(new RegExp(`(${buscar.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})`, "gi"));
  return (
    <>
      {partes.map((p, i) => (i % 2 ? <mark key={i}>{p}</mark> : <Fragment key={i}>{p}</Fragment>))}
    </>
  );
}

/**
 * La consola (lo que guardó K-Lab al arrancarlo) y los registros que escribe el propio programa, en vivo. Sigue el
 * final mientras no se suba; con «Ampliar» ocupa toda la ventana.
 */
export default function Registros({ p }: { p: Ficha }) {
  const { avisar, hacer } = useKLab();
  const fuentes = p.registros;
  const preferida = useCallback(() => {
    const consola = fuentes.findIndex((f) => f.consola && f.existe);
    return consola >= 0 ? consola : Math.max(0, fuentes.findIndex((f) => f.existe));
  }, [fuentes]);
  const [indice, setIndice] = useState(preferida);
  const [grande, setGrande] = useState(false);
  const [seguir, setSeguir] = useState(true);
  const [buscar, setBuscar] = useState("");
  const [buscando, setBuscando] = useState(false);
  const caja = useRef<HTMLDivElement>(null);
  const f = fuentes[Math.min(indice, fuentes.length - 1)];
  // Al empezar una actualización, se enseña su registro.
  const actualizando = p.trabajo?.fin === null;
  useEffect(() => {
    const i = fuentes.findIndex((x) => x.nombre === "Actualización");
    if (actualizando && i >= 0) (setIndice(i), setSeguir(true));
  }, [actualizando, fuentes.length]); // eslint-disable-line react-hooks/exhaustive-deps
  const l = useRegistro(p.id, Math.min(indice, fuentes.length - 1), !!f);

  const todas = useMemo(() => (l.pendiente ? l.lineas.concat(comoTerminal(l.pendiente)) : l.lineas), [l.lineas, l.pendiente]);
  const vistas = useMemo(() => (buscar ? todas.filter((x) => plano(x).toLowerCase().includes(buscar.toLowerCase())) : todas), [todas, buscar]);

  useLayoutEffect(() => {
    const c = caja.current;
    if (c && seguir) c.scrollTop = c.scrollHeight;
  }, [vistas, seguir, grande]);

  useEffect(() => {
    if (!grande) return;
    const t = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setGrande(false);
      }
    };
    document.addEventListener("keydown", t, true);
    return () => document.removeEventListener("keydown", t, true);
  }, [grande]);

  if (!f) return null;

  const alMover = () => {
    const c = caja.current;
    if (!c) return;
    const abajo = c.scrollHeight - c.scrollTop - c.clientHeight < 24;
    if (abajo !== seguir) setSeguir(abajo);
  };
  const copiar = () => navigator.clipboard?.writeText(vistas.map(plano).join("\n")).then(() => avisar("info", "Copiado", `${vistas.length} líneas de ${f.nombre}`));

  const vacio =
    l.hay === false
      ? f.consola
        ? "Todavía no lo ha arrancado K-Lab. Al arrancarlo desde aquí, su salida se ve en vivo."
        : "El programa aún no ha escrito este registro."
      : l.hay && !todas.length
        ? "Vacío por ahora."
        : null;

  const visor = (
    <div className={grande ? "registro grande" : "registro"}>
      <div className="reg-barra">
        <div className="reg-fuentes" role="tablist">
          {fuentes.map((x, i) => (
            <button
              key={x.ruta}
              type="button"
              role="tab"
              aria-selected={i === indice}
              className={i === indice ? "reg-fuente activa" : "reg-fuente"}
              onClick={() => (setIndice(i), setSeguir(true))}
              title={x.ruta}
            >
              {x.consola && <TerminalSquare size={12} />}
              {x.nombre}
              {!x.existe && <span className="reg-sin" />}
            </button>
          ))}
        </div>
        <span className="hueco" />
        {buscando ? (
          <CajaTexto
            className="reg-buscar"
            autoFocus
            icono={Search}
            valor={buscar}
            onValor={setBuscar}
            placeholder="Buscar"
            spellCheck={false}
            onBlur={() => !buscar && setBuscando(false)}
            onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), setBuscar(""), setBuscando(false))}
          />
        ) : (
          <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => setBuscando(true)} title="Buscar (solo las líneas que lo contienen)">
            <Search size={14} />
          </button>
        )}
        <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={copiar} disabled={!vistas.length} title="Copiar lo que se ve">
          <Copy size={14} />
        </button>
        <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => hacer("No se pudo abrir el registro", () => api.abrir(p.id, "registro", indice))} disabled={!l.hay} title={`Abrir en el PC: ${f.ruta}`}>
          <ExternalLink size={14} />
        </button>
        <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => setGrande(!grande)} title={grande ? "Volver a la ficha (Esc)" : "Ampliar"}>
          {grande ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
        </button>
      </div>

      <div className="reg-texto" ref={caja} onScroll={alMover}>
        {l.omitido > 0 && !buscar && <div className="reg-nota">… {bytes(l.omitido)} anteriores sin cargar: «Abrir en el PC» lo enseña entero</div>}
        {vacio ? <div className="reg-vacio">{vacio}</div> : vistas.map((x, i) => <Linea key={i} texto={x} buscar={buscar} />)}
        {buscar && !vistas.length && todas.length > 0 && <div className="reg-vacio">Ninguna línea contiene «{buscar}».</div>}
      </div>

      <div className="reg-pie">
        <span>{l.error ? <span className="rojo">{l.error}</span> : l.modificado ? `escrito hace ${hace(l.modificado)}` : f.consola ? "consola de K-Lab" : "registro del programa"}</span>
        {l.hay && <span>{bytes(l.tamano)}</span>}
        {buscar && <span>{vistas.length} de {todas.length} líneas</span>}
        <span className="hueco" />
        {!seguir && (
          <button type="button" className="btn btn-fantasma btn-peq" onClick={() => setSeguir(true)}>
            <ArrowDownToLine size={13} /> Ir al final
          </button>
        )}
      </div>
    </div>
  );

  return grande ? (
    <>
      <div className="registro-hueco">Ampliado</div>
      <div className="velo-registro" onMouseDown={(e) => e.target === e.currentTarget && setGrande(false)}>
        {visor}
      </div>
    </>
  ) : (
    visor
  );
}
