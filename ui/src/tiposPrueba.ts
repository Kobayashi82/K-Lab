import { Ear, Image, ImagePlus, MessageSquareText, Speech, TextSearch, Video, type LucideIcon } from "lucide-react";
import type { TipoPrueba } from "./api";

/** Las categorías del Sandbox: cómo se llaman y qué es cada cosa en ellas. */
export const TIPOS: Record<TipoPrueba, { nombre: string; icono: LucideIcon; texto: string; uno: string; varios: string }> = {
  texto: { nombre: "Texto", icono: MessageSquareText, texto: "Modelos de lenguaje y traductores.", uno: "texto", varios: "textos" },
  imagen: { nombre: "Imagen", icono: Image, texto: "Los flujos de ComfyUI que hacen una imagen a partir de un prompt, todos con la misma semilla y el mismo tamaño.", uno: "prompt", varios: "prompts" },
  edicion: { nombre: "Edición", icono: ImagePlus, texto: "Los flujos de ComfyUI que cambian una imagen tuya siguiendo una instrucción. Los resultados se ven al lado de la original.", uno: "caso", varios: "casos" },
  video: { nombre: "Vídeo", icono: Video, texto: "Los flujos de ComfyUI que hacen un vídeo con un prompt, solo o a partir de una imagen. Todos con el mismo tamaño y la misma duración.", uno: "vídeo", varios: "vídeos" },
  embeddings: { nombre: "Embeddings", icono: TextSearch, texto: "Los modelos que buscan por el significado. Se puntúan solos: cuántas veces dejan el primero el documento que responde a la pregunta.", uno: "pregunta", varios: "preguntas" },
  hablar: { nombre: "Hablar", icono: Speech, texto: "Los modelos que leen un texto en voz alta, con su voz o clonando una tuya. Se juzgan de oído, mejor a ciegas, y suenan igual de fuerte para que el volumen no engañe.", uno: "texto", varios: "textos" },
  oir: { nombre: "Transcribir", icono: Ear, texto: "Los modelos que escriben lo que oyen. Se puntúan solos: cuántas palabras fallan.", uno: "audio", varios: "audios" },
};
export const ORDEN = Object.keys(TIPOS) as TipoPrueba[];
