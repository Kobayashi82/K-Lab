// Hablar con K-Lab. En la ventana del PC, por el comando `api` de Tauri; en el navegador (red de casa), por
// `POST /api/<orden>`. Las dos hacen lo mismo.
import { invoke } from "@tauri-apps/api/core";

export const enVentana = "__TAURI_INTERNALS__" in window;

export interface Accion { nombre?: string; lanzador: string; argumentos: string[] }
export interface Proceso { exe?: string; contiene?: string }
export interface Pid { pid: number; exe: string }
export interface Ahora { encendido: boolean; puertos: number[]; procesos: Pid[]; desde: number | null; memoria_mb: number; cpu: number }
export interface Ficha {
  id: string;
  nombre: string;
  categoria: string;
  propio: boolean;
  descripcion: string;
  carpeta: string;
  ruta: string;
  manifiesto: string;
  web: string | null;
  gpu: string[];
  arrancar: Accion[];
  cerrar: Accion | null;
  actualizar: Accion | null;
  estado: { puertos: number[]; procesos: Proceso[] };
  notas: string[];
  ahora: Ahora;
  avisos: string[];
}
export type Resultado = "Bien" | "Arreglado" | "Mal" | "Aviso";
export interface Comprobacion { grupo: string; que: string; resultado: Resultado; detalle: string; motivo: string }

// GPU Swap (lo que da su /estado; solo lo que se usa)
export interface Turno { id: string; cliente: string; necesita: string[]; prioridad: string; estado: string; lleva?: number; posicion?: number; motivo?: string }
export interface Grupo { id: string; nombre: string; tipo: string; recurso: string | null; vram: number; ram: number; cpu: number }
export interface Cargado { recurso: string; cliente: string | null; mib: number; sin_usar_s: number }
export interface Evento { t: number; evento: string; motivo?: string | null; cliente?: string; recurso?: string; prioridad?: string }
export interface Gpu {
  bloqueo: string | null;
  juego_exe: string | null;
  pausa_hasta: number | null;
  presupuesto_mib: number;
  ajena_mib: number;
  en_uso_mib: number;
  activos: Turno[];
  avisando: Turno[];
  cola: Turno[];
  historial: Evento[];
  cargados: Cargado[];
  medidor: {
    gpu: { usada: number; total: number; uso: number; temp: number; w: number; w_max: number; ventilador: number; reloj: number; nombre: string; compartida: number };
    ram: { usada: number; total: number; swap_usada: number; swap_total: number; cpu: number };
    grupos: Grupo[];
  } | null;
}

export interface Foto {
  version: string;
  raiz: string;
  repo: string;
  web_lan: string | null;
  categorias: string[];
  programas: Ficha[];
  errores: string[];
  entorno: Comprobacion[];
  gpu: Gpu | null;
}

export async function orden<T = unknown>(nombre: string, args: Record<string, unknown> = {}): Promise<T> {
  if (enVentana) return invoke<T>("api", { orden: nombre, args });
  const r = await fetch(`/api/${nombre}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(args) });
  if (!r.ok) throw new Error((await r.text()) || `K-Lab ha respondido ${r.status}`);
  return r.json();
}

export const foto = () => orden<Foto>("foto");
export const accion = (id: string, que: "arrancar" | "cerrar" | "actualizar", indice = 0) => orden("accion", { id, que, indice });
export const abrir = (id: string, que: "web" | "carpeta") => orden("abrir", { id, que });
export const entorno = (arreglar: boolean) => orden<Comprobacion[]>("entorno", { arreglar });
export const recargar = () => orden("recargar");
export const autostart = (poner?: boolean) => orden<boolean>("autostart", poner === undefined ? {} : { poner });
export const gpuPausa = (poner: boolean, minutos?: number) => orden("gpu_pausa", minutos ? { poner, minutos } : { poner });

/** La web de un programa. Desde otro equipo, «127.0.0.1» sería ese equipo: se usa el nombre por el que se ha entrado. */
export function urlWeb(url: string): string {
  if (enVentana) return url;
  return url.replace(/\/\/(127\.0\.0\.1|localhost)(?=[:/]|$)/, `//${location.hostname}`);
}

/** Lo que ocupa un programa en la gráfica, según GPU Swap: por su recurso o por su nombre. */
export function vramDe(p: Ficha, gpu: Gpu | null): number {
  const grupos = gpu?.medidor?.grupos ?? [];
  const nombre = p.nombre.toLowerCase();
  return grupos.filter((g) => (g.recurso && p.gpu.includes(g.recurso)) || g.nombre.toLowerCase() === nombre).reduce((s, g) => s + g.vram, 0);
}
