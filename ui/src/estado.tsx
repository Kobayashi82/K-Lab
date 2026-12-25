// El estado de la interfaz: la foto de K-Lab (se pide sola), las operaciones en curso, los avisos, las pestañas con la
// web de los programas y sus imágenes.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as api from "./api";
import type { Ficha, Foto } from "./api";
import { alPortapapeles } from "./portapapeles";
import { ir, leerRuta } from "./ruta";

export type TipoAviso = "bien" | "mal" | "info";
export interface Aviso { id: number; tipo: TipoAviso; titulo: string; texto?: string }

/** Una orden que espera a que se vea su efecto: arrancar hasta que está encendido, cerrar hasta que se apaga. */
export interface EnCurso { que: "arrancando" | "cerrando"; desde: number }

const ESPERA_MAX = 180; // s: si no cambia en este tiempo, se avisa
const NORMAL = 3000;
const RAPIDO = 1000;
/** Un fallo suelto no es quedarse sin conexión (el PC a tope, un cambio de red): se dice si dura esto, en ms. */
const SIN_CONEXION = 8000;

interface Ctx {
  foto: Foto | null;
  error: string | null;
  enCurso: Record<string, EnCurso>;
  avisos: Aviso[];
  avisar: (tipo: TipoAviso, titulo: string, texto?: string) => void;
  quitarAviso: (id: number) => void;
  /** Al portapapeles, y lo dice. `que`: lo que se enseña, si no es el texto. */
  copiar: (t: string, que?: string) => Promise<void>;
  /** K-Lab se ha actualizado y esta página es la de antes. */
  vieja: boolean;
  refrescar: () => Promise<void>;
  arrancar: (p: Ficha, variante?: number) => Promise<void>;
  cerrar: (p: Ficha) => Promise<void>;
  elegir: (p: Ficha, indice: number) => Promise<void>;
  /** En el navegador (el del PC desde la ventana; el del equipo desde la web). */
  abrirWeb: (p: Ficha) => Promise<void>;
  /** La carpeta del programa o una de sus carpetas con nombre, en el Explorador del PC. */
  abrirCarpeta: (p: Ficha, indice?: number) => Promise<void>;
  hacer: (titulo: string, f: () => Promise<unknown>, bien?: string) => Promise<boolean>;
  /** Las pestañas abiertas: la clave de cada una (`<id>` o `<id>~<n>` si está duplicada). */
  pestanas: string[];
  abrirPestana: (p: Ficha) => void;
  duplicarPestana: (clave: string) => void;
  cerrarPestana: (clave: string) => void;
  cerrarOtras: (clave: string) => void;
  /** Las imágenes de los programas, como `data:` URL. */
  imagenes: Record<string, string>;
}

const PESTANAS = "klab.pestanas";

const Contexto = createContext<Ctx | null>(null);

export function useKLab(): Ctx {
  const c = useContext(Contexto);
  if (!c) throw new Error("useKLab fuera de <Proveedor>");
  return c;
}

export function Proveedor({ children }: { children: ReactNode }) {
  const [foto, setFoto] = useState<Foto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [enCurso, setEnCurso] = useState<Record<string, EnCurso>>({});
  const [avisos, setAvisos] = useState<Aviso[]>([]);
  const [pestanas, setPestanas] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(PESTANAS) ?? "[]");
    } catch {
      return [];
    }
  });
  const [imagenes, setImagenes] = useState<Record<string, string>>({});
  const marcas = useRef<Record<string, string>>({});
  const ultimas = useRef(pestanas);
  ultimas.current = pestanas;
  const siguiente = useRef(1);
  const pidiendo = useRef(false);
  const interfaz = useRef<string>(undefined);
  /** Desde que falla: cuándo empezó, cuántas veces y si ya se ha dicho. */
  const fallando = useRef<{ desde: number; veces: number; dicho: boolean; motivo: string } | null>(null);
  const [reintentando, setReintentando] = useState(false);

  useEffect(() => localStorage.setItem(PESTANAS, JSON.stringify(pestanas)), [pestanas]);

  // Las imágenes se piden cuando aparecen o cambian (cada programa trae una marca que cambia con su imagen).
  useEffect(() => {
    if (!foto) return;
    for (const p of foto.programas) {
      const marca = p.imagen ?? "";
      if (marcas.current[p.id] === marca) continue;
      marcas.current[p.id] = marca;
      if (!marca) {
        setImagenes((m) => {
          const n = { ...m };
          delete n[p.id];
          return n;
        });
        continue;
      }
      api.imagen(p.id).then(
        (url) => url && setImagenes((m) => ({ ...m, [p.id]: url })),
        () => delete marcas.current[p.id],
      );
    }
  }, [foto]);

  const quitarAviso = useCallback((id: number) => setAvisos((a) => a.filter((x) => x.id !== id)), []);
  const avisar = useCallback(
    (tipo: TipoAviso, titulo: string, texto?: string) => {
      const id = siguiente.current++;
      setAvisos((a) => [...a.slice(-4), { id, tipo, titulo, texto }]);
      setTimeout(() => quitarAviso(id), tipo === "mal" ? 9000 : 5000);
    },
    [quitarAviso],
  );

  const copiar = useCallback(
    async (t: string, que = t) => ((await alPortapapeles(t)) ? avisar("info", "Copiado", que) : avisar("mal", "No se ha podido copiar", "El navegador no deja.")),
    [avisar],
  );

  const refrescar = useCallback(async () => {
    if (pidiendo.current) return;
    pidiendo.current = true;
    const inicio = Date.now();
    try {
      const f = await api.foto();
      interfaz.current ??= f.interfaz;
      setFoto(f);
      setError(null);
      setReintentando(false);
      const x = fallando.current;
      fallando.current = null;
      // En el propio PC no debería pasar: queda en el registro.
      if (x?.dicho && api.enVentana) api.fallo(`la ventana ha estado ${Math.round((Date.now() - x.desde) / 1000)} s sin respuesta de K-Lab (${x.veces} intentos)`, "conexión", x.motivo).catch(() => {});
    } catch (e) {
      const x = (fallando.current ??= { desde: inicio, veces: 0, dicho: false, motivo: "" });
      x.veces++;
      x.motivo = e instanceof Error ? `${e.message} ${e.cause ?? ""}` : String(e);
      setReintentando(true);
      if (x.veces > 1 && Date.now() - x.desde >= SIN_CONEXION) {
        x.dicho = true;
        setError(e instanceof Error ? e.message : String(e));
      }
    } finally {
      pidiendo.current = false;
    }
  }, []);

  // Más a menudo mientras algo arranca o se cierra.
  const prisa = Object.keys(enCurso).length > 0 || !!foto?.programas.some((p) => p.trabajo?.fin === null) || Object.values(foto?.modelos.trabajos ?? {}).some((t) => t.fin === null) || foto?.sandbox?.va != null || !!foto?.gpu?.avisando.length;

  // Cuando acaba una actualización, se avisa (también si se está en otra página).
  const actualizando = useRef<Set<string>>(new Set());
  useEffect(() => {
    for (const p of foto?.programas ?? []) {
      if (p.trabajo?.fin === null) actualizando.current.add(p.id);
      else if (actualizando.current.delete(p.id) && p.trabajo) avisar(p.trabajo.bien ? "bien" : "mal", p.trabajo.bien ? p.nombre : `${p.trabajo.que}: no ha podido ser`, p.trabajo.mensaje);
    }
    for (const [repo, t] of Object.entries(foto?.modelos.trabajos ?? {})) {
      const id = `modelo:${repo}`;
      if (t.fin === null) actualizando.current.add(id);
      else if (actualizando.current.delete(id)) avisar(t.bien ? "bien" : "mal", t.bien ? t.nombre : `${t.que}: no ha podido ser`, t.mensaje);
    }
  }, [foto, avisar]);
  // Lo que K-Lab cierra o descarga para hacer sitio en la gráfica también se avisa.
  const visto = useRef<number | null>(null);
  useEffect(() => {
    if (!foto?.gpu) return;
    const antes = visto.current;
    visto.current = foto.gpu.historial[0]?.t ?? antes ?? 0;
    if (antes === null) return;
    for (const e of foto.gpu.historial.filter((e) => e.t > antes && (e.evento === "libera" || e.evento === "cierra"))) {
      avisar("info", `${e.cliente}: ${e.evento === "cierra" ? "cerrado" : "fuera de la gráfica"}`, e.motivo ?? undefined);
    }
  }, [foto, avisar]);
  useEffect(() => {
    refrescar();
    const t = setInterval(() => document.visibilityState === "visible" && refrescar(), prisa || reintentando ? RAPIDO : NORMAL);
    const alVolver = () => {
      if (document.visibilityState !== "visible") return;
      // Escondida no se pide nada: ese rato no cuenta.
      if (fallando.current && !fallando.current.dicho) fallando.current = null;
      refrescar();
    };
    document.addEventListener("visibilitychange", alVolver);
    return () => {
      clearInterval(t);
      document.removeEventListener("visibilitychange", alVolver);
    };
  }, [refrescar, prisa, reintentando]);

  // Cuando se ve el efecto (o se pasa el tiempo), la operación termina.
  useEffect(() => {
    if (!foto) return;
    const ahora = Date.now() / 1000;
    const quedan: Record<string, EnCurso> = {};
    let cambia = false;
    for (const [id, op] of Object.entries(enCurso)) {
      const p = foto.programas.find((x) => x.id === id);
      const hecho = p && (op.que === "arrancando" ? p.ahora.encendido : !p.ahora.encendido);
      if (hecho) {
        cambia = true;
        avisar("bien", op.que === "arrancando" ? `${p!.nombre} está en marcha` : `${p!.nombre} se ha cerrado`);
      } else if (ahora - op.desde > ESPERA_MAX) {
        cambia = true;
        avisar("mal", `${p?.nombre ?? id} no ha ${op.que === "arrancando" ? "arrancado" : "cerrado"}`, "Han pasado 3 minutos sin verlo. Mira su registro o su ventana en el PC.");
      } else {
        quedan[id] = op;
      }
    }
    if (cambia) setEnCurso(quedan);
  }, [foto]); // eslint-disable-line react-hooks/exhaustive-deps

  const hacer = useCallback(
    async (titulo: string, f: () => Promise<unknown>, bien?: string) => {
      try {
        await f();
        if (bien) avisar("bien", bien);
        setTimeout(refrescar, 400);
        return true;
      } catch (e) {
        avisar("mal", titulo, String(e).replace(/^Error: /, ""));
        return false;
      }
    },
    [avisar, refrescar],
  );

  const marcar = (id: string, que: EnCurso["que"] | null) =>
    setEnCurso((m) => {
      const n = { ...m };
      if (que) n[id] = { que, desde: Date.now() / 1000 };
      else delete n[id];
      return n;
    });

  const arrancar = useCallback(
    async (p: Ficha, variante?: number) => {
      marcar(p.id, "arrancando");
      if (!(await hacer(`No se pudo arrancar ${p.nombre}`, () => api.accion(p.id, "arrancar", variante)))) marcar(p.id, null);
    },
    [hacer],
  );
  const cerrar = useCallback(
    async (p: Ficha) => {
      marcar(p.id, "cerrando");
      if (!(await hacer(`No se pudo cerrar ${p.nombre}`, () => api.accion(p.id, "cerrar")))) marcar(p.id, null);
    },
    [hacer],
  );
  const elegir = useCallback(
    async (p: Ficha, indice: number) => {
      if (await hacer("No se pudo elegir", () => api.elegir(p.id, indice))) {
        avisar("info", `${p.nombre} arrancará con «${p.arrancar[indice]?.nombre ?? p.arrancar[indice]?.lanzador}»`);
        refrescar();
      }
    },
    [hacer, avisar, refrescar],
  );
  const abrirWeb = useCallback(
    async (p: Ficha) => {
      if (!api.enVentana) {
        const url = api.urlWeb(p);
        // En la app, al navegador del móvil: window.open la abriría en su lugar.
        if (url) window.KLabApp ? window.KLabApp.openOutside(url) : window.open(url, "_blank", "noopener");
        else avisar("mal", `${p.nombre} no tiene dirección desde fuera`, "Su web solo se ve desde casa.");
        return;
      }
      await hacer("No se pudo abrir la web", () => api.abrir(p.id, "web"));
    },
    [hacer, avisar],
  );
  const abrirCarpeta = useCallback(
    async (p: Ficha, indice?: number) => {
      const nombre = indice === undefined ? "la carpeta" : `«${p.carpetas[indice]?.nombre}»`;
      await hacer(`No se pudo abrir ${nombre}`, () => api.abrir(p.id, "carpeta", indice), api.enVentana ? undefined : `Abierta en el PC: ${indice === undefined ? p.nombre : p.carpetas[indice]?.nombre}`);
    },
    [hacer],
  );

  const abrirPestana = useCallback((p: Ficha) => {
    // Si ya tiene una abierta, se va a ella.
    const hay = ultimas.current.find((c) => idDePestana(c) === p.id);
    if (!hay) setPestanas((t) => [...t, p.id]);
    ir({ pagina: "web", id: hay ?? p.id });
  }, []);
  const duplicarPestana = useCallback((clave: string) => {
    const nueva = `${idDePestana(clave)}~${Date.now().toString(36)}`;
    setPestanas((t) => {
      const i = t.indexOf(clave);
      return [...t.slice(0, i + 1), nueva, ...t.slice(i + 1)];
    });
    ir({ pagina: "web", id: nueva });
  }, []);
  const cerrarOtras = useCallback((clave: string) => {
    setPestanas([clave]);
    const { ruta } = leerRuta();
    if (ruta.pagina === "web" && ruta.id !== clave) ir({ pagina: "web", id: clave }, null, true);
  }, []);
  const cerrarPestana = useCallback((id: string) => {
    const t = ultimas.current;
    const n = t.filter((x) => x !== id);
    setPestanas(n);
    // Si era la que se estaba viendo, se pasa a la de al lado.
    const { ruta } = leerRuta();
    if (ruta.pagina === "web" && ruta.id === id) {
      const otra = n[Math.min(t.indexOf(id), n.length - 1)];
      ir(otra ? { pagina: "web", id: otra } : { pagina: "resumen" }, null, true);
    }
  }, []);

  const vieja = !!foto && foto.interfaz !== interfaz.current;
  const valor = useMemo(
    () => ({ foto, error, enCurso, avisos, avisar, quitarAviso, copiar, vieja, refrescar, arrancar, cerrar, elegir, abrirWeb, abrirCarpeta, hacer, pestanas, abrirPestana, duplicarPestana, cerrarPestana, cerrarOtras, imagenes }),
    [foto, error, enCurso, avisos, avisar, quitarAviso, copiar, vieja, refrescar, arrancar, cerrar, elegir, abrirWeb, abrirCarpeta, hacer, pestanas, abrirPestana, duplicarPestana, cerrarPestana, cerrarOtras, imagenes],
  );
  return <Contexto.Provider value={valor}>{children}</Contexto.Provider>;
}

/** El estado que se enseña: el real, o el de la operación en curso. */
export function estadoVisible(p: Ficha, op?: EnCurso): "encendido" | "apagado" | "arrancando" | "cerrando" {
  if (op) return op.que;
  return p.ahora.encendido ? "encendido" : "apagado";
}

/** El programa de una pestaña: su clave sin la marca de duplicada. */
export function idDePestana(clave: string): string {
  return clave.split("~")[0];
}
