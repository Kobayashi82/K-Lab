// Hablar con K-Lab: en la ventana, por los comandos de Tauri; en el navegador, por la API de solo lectura.
import { invoke } from "@tauri-apps/api/core";

export const enVentana = "__TAURI_INTERNALS__" in window;

export interface Accion { nombre?: string; lanzador: string; argumentos: string[] }
export interface Pid { pid: number; exe: string }
export interface Estado { encendido: boolean; puertos: number[]; procesos: Pid[]; desde: number | null; memoria_mb: number }
export interface Ficha {
  id: string;
  nombre: string;
  categoria: string;
  propio: boolean;
  descripcion: string;
  carpeta: string;
  ruta: string;
  web: string | null;
  gpu: string[];
  arrancar: Accion[];
  cerrar: Accion | null;
  actualizar: Accion | null;
  notas: string[];
  estado: Estado;
  avisos: string[];
}
export type Resultado = "Bien" | "Arreglado" | "Mal" | "Aviso";
export interface Comprobacion { grupo: string; que: string; resultado: Resultado; detalle: string; motivo: string }
export interface Foto { raiz: string; categorias: string[]; programas: Ficha[]; errores: string[]; entorno: Comprobacion[] }

export async function foto(): Promise<Foto> {
  if (enVentana) return invoke<Foto>("foto");
  const r = await fetch("/api/foto");
  if (!r.ok) throw new Error(`K-Lab no responde (${r.status})`);
  return r.json();
}

export const accion = (id: string, que: "arrancar" | "cerrar" | "actualizar", indice = 0) => invoke<void>("accion", { id, que, indice });
export const abrir = (id: string, que: "web" | "carpeta") => invoke<void>("abrir", { id, que });
export const entorno = (arreglar: boolean) => invoke<Comprobacion[]>("entorno", { arreglar });
export const recargar = () => invoke<void>("recargar");
export const getAutostart = () => invoke<boolean>("get_autostart");
export const setAutostart = (on: boolean) => invoke<void>("set_autostart", { on });

/** Desde otro equipo, «127.0.0.1» es ese equipo: la web de un programa se abre con el nombre del PC. */
export function webDesdeFuera(url: string): string {
  if (enVentana) return url;
  return url.replace("//127.0.0.1", `//${location.hostname}`).replace("//localhost", `//${location.hostname}`);
}
