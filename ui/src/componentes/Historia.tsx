// Las gráficas de Rendimiento: la VRAM y la RAM de la última hora, apiladas por programa (como las de GPU Swap), y
// líneas pequeñas para los sensores. Los datos los guarda K-Lab aunque nadie mire (app/src/historia.rs).
import { useEffect, useMemo, useRef, useState } from "react";
import * as api from "../api";
import type { Punto } from "../api";
import { memoria } from "../formato";

const DURA = 3600;
const CADA = 3000;
/** Más separación que esto entre dos puntos es un hueco (K-Lab estuvo cerrado): no se une. */
const HUECO = 15;

/** La última hora de mediciones, al día cada pocos segundos. */
export function useHistoria(): Punto[] {
  const [puntos, setPuntos] = useState<Punto[]>([]);
  const ultimo = useRef(0);
  useEffect(() => {
    let vivo = true;
    const traer = async () => {
      try {
        const nuevos = await api.historia(ultimo.current);
        if (!vivo || !nuevos.length) return;
        ultimo.current = nuevos[nuevos.length - 1].t;
        setPuntos((v) => {
          const todo = [...v, ...nuevos];
          const corte = ultimo.current - DURA;
          return todo.filter((p) => p.t >= corte);
        });
      } catch {
        // sin conexión: la banda de arriba ya lo dice
      }
    };
    traer();
    const t = setInterval(() => document.visibilityState === "visible" && traer(), CADA);
    return () => {
      vivo = false;
      clearInterval(t);
    };
  }, []);
  return puntos;
}

const hhmm = (t: number) => new Date(t * 1000).toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" });
const VENTANAS = [
  { s: 600, nombre: "10 min" },
  { s: 1800, nombre: "30 min" },
  { s: 3600, nombre: "1 h" },
];

export interface Serie {
  id: string;
  nombre: string;
  color: string;
}

/** Tramos sin huecos. */
function tramos(puntos: Punto[]): Punto[][] {
  const out: Punto[][] = [];
  for (const p of puntos) {
    const t = out[out.length - 1];
    if (t && p.t - t[t.length - 1].t <= HUECO) t.push(p);
    else out.push([p]);
  }
  return out;
}

/**
 * Áreas apiladas en el tiempo: abajo, en gris, lo que no es de ningún programa de K-Lab; encima, cada programa con su
 * color. Al pasar el ratón, lo de ese momento.
 */
export function GraficaApilada({
  puntos,
  total,
  capacidad,
  indice,
  series,
  resto,
  colorResto,
}: {
  puntos: Punto[];
  /** Lo usado en total en cada punto. */
  total: (p: Punto) => number;
  /** El techo del eje (los 12 GB de la gráfica, los 64 GB de RAM). */
  capacidad: number;
  /** 0 = VRAM, 1 = RAM, en `p` de cada punto. */
  indice: 0 | 1;
  series: Serie[];
  resto: string;
  colorResto: string;
}) {
  const [ventana, setVentana] = useState(1800);
  const [cursor, setCursor] = useState<number | null>(null);
  const caja = useRef<HTMLDivElement>(null);

  const fin = puntos.length ? puntos[puntos.length - 1].t : Date.now() / 1000;
  const inicio = fin - ventana;
  const vistos = useMemo(() => puntos.filter((p) => p.t >= inicio - CADA / 1000), [puntos, inicio]);
  // Solo los programas que aparecen en lo que se ve, de más a menos (el mayor, justo encima del gris).
  const orden = useMemo(() => {
    const max = new Map<string, number>();
    for (const p of vistos) for (const [id, v] of Object.entries(p.p)) max.set(id, Math.max(max.get(id) ?? 0, v[indice]));
    return series.filter((s) => (max.get(s.id) ?? 0) > 0).sort((a, b) => (max.get(b.id) ?? 0) - (max.get(a.id) ?? 0));
  }, [vistos, series, indice]);

  const W = 1000;
  const H = 220;
  const techo = Math.max(capacidad, ...vistos.map(total), 1);
  const x = (t: number) => ((t - inicio) / ventana) * W;
  const y = (v: number) => H - (v / techo) * H;
  const capas = (p: Punto) => {
    const propios = orden.map((s) => p.p[s.id]?.[indice] ?? 0);
    const otros = Math.max(0, total(p) - propios.reduce((a, b) => a + b, 0));
    return [otros, ...propios];
  };
  const colores = [colorResto, ...orden.map((s) => s.color)];

  const areas = tramos(vistos).flatMap((tr, ti) => {
    const pilas = tr.map((p) => {
      let suma = 0;
      return capas(p).map((v) => [suma, (suma += v)]);
    });
    return colores.map((color, ci) => {
      const arriba = tr.map((p, i) => `${x(p.t).toFixed(1)},${y(pilas[i][ci][1]).toFixed(1)}`);
      const abajo = tr.map((p, i) => `${x(p.t).toFixed(1)},${y(pilas[i][ci][0]).toFixed(1)}`).reverse();
      return <polygon key={`${ti}-${ci}`} points={[...arriba, ...abajo].join(" ")} fill={color} fillOpacity={ci === 0 ? 0.55 : 0.85} />;
    });
  });

  // El punto más cercano al ratón.
  const marcado = cursor === null || !vistos.length ? null : vistos.reduce((a, b) => (Math.abs(b.t - cursor) < Math.abs(a.t - cursor) ? b : a));
  const mover = (e: React.MouseEvent) => {
    const r = caja.current?.getBoundingClientRect();
    if (r) setCursor(inicio + ((e.clientX - r.left) / r.width) * ventana);
  };

  return (
    <div className="historia">
      <div className="historia-cabeza">
        <span className="tenue">Última {VENTANAS.find((v) => v.s === ventana)?.nombre}</span>
        <div className="segmentos">
          {VENTANAS.map((v) => (
            <button key={v.s} type="button" className={v.s === ventana ? "activo" : ""} onClick={() => setVentana(v.s)}>
              {v.nombre}
            </button>
          ))}
        </div>
      </div>
      <div className="historia-cuerpo">
        <div className="historia-eje-y">
          <span>{memoria(techo)}</span>
          <span>{memoria(techo / 2)}</span>
          <span>0</span>
        </div>
        <div className="historia-lienzo" ref={caja} onMouseMove={mover} onMouseLeave={() => setCursor(null)}>
          <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none">
            {[0.25, 0.5, 0.75].map((f) => (
              <line key={f} x1={0} x2={W} y1={H * f} y2={H * f} className="historia-rejilla" vectorEffect="non-scaling-stroke" />
            ))}
            {capacidad < techo + 1 && <line x1={0} x2={W} y1={y(capacidad)} y2={y(capacidad)} className="historia-techo" vectorEffect="non-scaling-stroke" />}
            {areas}
          </svg>
          {!vistos.length && <div className="historia-vacia">Midiendo… la gráfica se llena sola.</div>}
          {marcado && (
            <>
              <div className="historia-cursor" style={{ left: `${(x(marcado.t) / W) * 100}%` }} />
              <div className={x(marcado.t) / W > 0.6 ? "historia-tip izquierda" : "historia-tip"} style={{ left: `${(x(marcado.t) / W) * 100}%` }}>
                <b>
                  {hhmm(marcado.t)} · {memoria(total(marcado))}
                </b>
                {[...orden]
                  .map((s) => ({ s, v: marcado.p[s.id]?.[indice] ?? 0 }))
                  .filter((x) => x.v > 0)
                  .map(({ s, v }) => (
                    <span key={s.id}>
                      <i style={{ background: s.color }} /> {s.nombre} <em>{memoria(v)}</em>
                    </span>
                  ))}
                <span>
                  <i style={{ background: colorResto }} /> {resto} <em>{memoria(capas(marcado)[0])}</em>
                </span>
              </div>
            </>
          )}
        </div>
      </div>
      <div className="historia-eje-x">
        <span>{hhmm(inicio)}</span>
        <span>{hhmm(inicio + ventana / 2)}</span>
        <span>{hhmm(fin)}</span>
      </div>
    </div>
  );
}

/**
 * Una línea pequeña con los últimos 10 minutos de un valor (para los sensores). Con `max`, de 0 a `max`; sin él, se
 * ajusta a lo medido, pero con al menos `margen` de alto (un grado o un vatio arriba o abajo no es un pico).
 */
export function MiniLinea({ puntos, valor, max, margen = 10 }: { puntos: Punto[]; valor: (p: Punto) => number; max?: number; margen?: number }) {
  if (puntos.length < 2) return null;
  const fin = puntos[puntos.length - 1].t;
  const vistos = puntos.filter((p) => p.t >= fin - 600);
  if (vistos.length < 2) return null;
  const vals = vistos.map(valor);
  let techo = Math.max(max ?? 0, ...vals, 1);
  let suelo = max === undefined ? Math.min(...vals) : 0;
  if (max === undefined && techo - suelo < margen) {
    const medio = (techo + suelo) / 2;
    [suelo, techo] = [medio - margen / 2, medio + margen / 2];
  }
  const W = 100;
  const H = 24;
  const xy = vistos.map((p, i) => [((p.t - (fin - 600)) / 600) * W, H - 2 - ((vals[i] - suelo) / Math.max(1e-6, techo - suelo)) * (H - 4)]);
  return (
    <svg className="mini-linea" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none">
      <polyline points={xy.map(([a, b]) => `${a.toFixed(1)},${b.toFixed(1)}`).join(" ")} fill="none" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
