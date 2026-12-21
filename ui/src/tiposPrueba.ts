import { Ear, Image, ImagePlus, ImageUpscale, ListChecks, MessageSquareText, Music, Scissors, Speech, TextSearch, Video, type LucideIcon } from "lucide-react";
import type { TipoPrueba } from "./api";

/** Las categorías del Sandbox: cómo se llaman y qué es cada cosa en ellas. */
export const TIPOS: Record<TipoPrueba, { nombre: string; icono: LucideIcon; texto: string; uno: string; varios: string }> = {
  texto: { nombre: "Texto", icono: MessageSquareText, texto: "Modelos de lenguaje y traductores, también preguntándoles sobre una imagen.", uno: "texto", varios: "textos" },
  imagen: { nombre: "Imagen", icono: Image, texto: "Los flujos de ComfyUI que hacen una imagen con un prompt, que cambian o juntan las tuyas, que les quitan el fondo o que las amplían.", uno: "prompt", varios: "prompts" },
  edicion: { nombre: "Edición", icono: ImagePlus, texto: "Los flujos de ComfyUI que cambian una imagen tuya siguiendo una instrucción. Los resultados se ven al lado de la original.", uno: "caso", varios: "casos" },
  fondo: { nombre: "Quitar fondo", icono: Scissors, texto: "Los modelos que recortan lo de delante y dejan el resto transparente. Con la lupa se ven los bordes: pelo, cristal, huecos.", uno: "imagen", varios: "imágenes" },
  ampliar: { nombre: "Ampliar", icono: ImageUpscale, texto: "Los modelos que hacen una imagen más grande sin cambiar lo que hay. La lupa enseña el mismo trozo en todos.", uno: "imagen", varios: "imágenes" },
  video: { nombre: "Vídeo", icono: Video, texto: "Los flujos de ComfyUI que hacen un vídeo con un prompt, solo o a partir de una imagen. Todos con el mismo tamaño y la misma duración.", uno: "vídeo", varios: "vídeos" },
  decidir: { nombre: "Decidir", icono: ListChecks, texto: "Los modelos que responden preguntas cerradas sobre un documento (sí o no, una opción, un nivel) con la probabilidad de cada respuesta, sin escribir nada. Se puntúan solos, y los de lenguaje entran respondiendo en JSON para compararlos.", uno: "documento", varios: "documentos" },
  embeddings: { nombre: "Embeddings", icono: TextSearch, texto: "Los modelos que buscan por el significado. Se puntúan solos: cuántas veces dejan el primero el documento que responde a la pregunta.", uno: "pregunta", varios: "preguntas" },
  hablar: { nombre: "Hablar", icono: Speech, texto: "Los modelos que leen un texto en voz alta, con su voz o clonando una tuya. Se juzgan de oído, mejor a ciegas, y suenan igual de fuerte para que el volumen no engañe.", uno: "texto", varios: "textos" },
  oir: { nombre: "Transcribir", icono: Ear, texto: "Los modelos que escriben lo que oyen. Se puntúan solos: cuántas palabras fallan.", uno: "audio", varios: "audios" },
  musica: { nombre: "Música", icono: Music, texto: "Los modelos que hacen una canción con un estilo y una letra. Cada uno hace la suya: se comparan de oído, mejor a ciegas, y suenan igual de fuerte.", uno: "canción", varios: "canciones" },
};
/** La pestaña de cada tipo: las que parten de una imagen van con las que la crean. */
export const pestanaDe = (t: TipoPrueba): TipoPrueba => (t === "edicion" || t === "fondo" || t === "ampliar" ? "imagen" : t);
export const ORDEN = (Object.keys(TIPOS) as TipoPrueba[]).filter((t) => pestanaDe(t) === t);
