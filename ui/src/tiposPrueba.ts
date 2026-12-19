import { Image, MessageSquareText, type LucideIcon } from "lucide-react";
import type { TipoPrueba } from "./api";

/** Las categorías del Sandbox: cómo se llaman y qué es cada cosa en ellas. */
export const TIPOS: Record<TipoPrueba, { nombre: string; icono: LucideIcon; texto: string; uno: string; varios: string }> = {
  texto: { nombre: "Texto", icono: MessageSquareText, texto: "Modelos de lenguaje y traductores.", uno: "texto", varios: "textos" },
  imagen: { nombre: "Imagen", icono: Image, texto: "Los flujos de ComfyUI que hacen una imagen a partir de un prompt, todos con la misma semilla y el mismo tamaño.", uno: "prompt", varios: "prompts" },
};
export const ORDEN = Object.keys(TIPOS) as TipoPrueba[];
