// El estado de la interfaz: la foto de K-Lab (se pide sola), las operaciones en curso y los avisos.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as api from "./api";
import type { Ficha, Foto } from "./api";

export type TipoAviso = "bien" | "mal" | "info";
export interface Aviso { id: number; tipo: TipoAviso; titulo: string; texto?: string }

/** Una orden que espera a que se vea su efecto: arrancar hasta que está encendido, cerrar hasta que se apaga. */
export interface EnCurso { que: "arrancando" | "cerrando"; desde: number }

const ESPERA_MAX = 180; // s: si no cambia en este tiempo, se avisa
const NORMAL = 3000;
const RAPIDO = 1000;

interface Ctx {
  foto: Foto | null;
  error: string | null;
  enCurso: Record<string, EnCurso>;
  avisos: Aviso[];
  avisar: (tipo: TipoAviso, titulo: string, texto?: string) => void;
  quitarAviso: (id: number) => void;
  refrescar: () => Promise<void>;
  arrancar: (p: Ficha, variante?: number) => Promise<void>;
  cerrar: (p: Ficha) => Promise<void>;
  actualizar: (p: Ficha) => Promise<void>;
  abrir: (p: Ficha, que: "web" | "carpeta") => Promise<void>;
  hacer: (titulo: string, f: () => Promise<unknown>, bien?: string) => Promise<boolean>;
}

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
  const siguiente = useRef(1);
  const pidiendo = useRef(false);

  const quitarAviso = useCallback((id: number) => setAvisos((a) => a.filter((x) => x.id !== id)), []);
  const avisar = useCallback(
    (tipo: TipoAviso, titulo: string, texto?: string) => {
      const id = siguiente.current++;
      setAvisos((a) => [...a.slice(-4), { id, tipo, titulo, texto }]);
      setTimeout(() => quitarAviso(id), tipo === "mal" ? 9000 : 5000);
    },
    [quitarAviso],
  );

  const refrescar = useCallback(async () => {
    if (pidiendo.current) return;
    pidiendo.current = true;
    try {
      setFoto(await api.foto());
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      pidiendo.current = false;
    }
  }, []);

  // Más a menudo mientras algo arranca o se cierra.
  const prisa = Object.keys(enCurso).length > 0;
  useEffect(() => {
    refrescar();
    const t = setInterval(() => document.visibilityState === "visible" && refrescar(), prisa ? RAPIDO : NORMAL);
    const alVolver = () => document.visibilityState === "visible" && refrescar();
    document.addEventListener("visibilitychange", alVolver);
    return () => {
      clearInterval(t);
      document.removeEventListener("visibilitychange", alVolver);
    };
  }, [refrescar, prisa]);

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
    async (p: Ficha, variante = 0) => {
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
  const actualizar = useCallback(
    async (p: Ficha) => {
      await hacer(`No se pudo actualizar ${p.nombre}`, () => api.accion(p.id, "actualizar"), `Actualización de ${p.nombre} abierta en el PC`);
    },
    [hacer],
  );
  const abrir = useCallback(
    async (p: Ficha, que: "web" | "carpeta") => {
      if (que === "web" && !api.enVentana && p.web) {
        window.open(api.urlWeb(p.web), "_blank", "noopener");
        return;
      }
      await hacer(`No se pudo abrir ${que === "web" ? "la web" : "la carpeta"}`, () => api.abrir(p.id, que), que === "carpeta" && !api.enVentana ? "Carpeta abierta en el PC" : undefined);
    },
    [hacer],
  );

  const valor = useMemo(
    () => ({ foto, error, enCurso, avisos, avisar, quitarAviso, refrescar, arrancar, cerrar, actualizar, abrir, hacer }),
    [foto, error, enCurso, avisos, avisar, quitarAviso, refrescar, arrancar, cerrar, actualizar, abrir, hacer],
  );
  return <Contexto.Provider value={valor}>{children}</Contexto.Provider>;
}

/** El estado que se enseña: el real, o el de la operación en curso. */
export function estadoVisible(p: Ficha, op?: EnCurso): "encendido" | "apagado" | "arrancando" | "cerrando" {
  if (op) return op.que;
  return p.ahora.encendido ? "encendido" : "apagado";
}
