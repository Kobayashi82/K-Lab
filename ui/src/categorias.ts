import { AudioLines, Cpu, FolderHeart, Image, MessageSquareText, Music, type LucideIcon } from "lucide-react";

export interface Categoria { icono: LucideIcon; color: string; texto: string }

const META: Record<string, Categoria> = {
  Texto: { icono: MessageSquareText, color: "#8b7cf6", texto: "Programas para hablar con los modelos de lenguaje. Los modelos los cargan los motores." },
  Audio: { icono: Music, color: "#ec6fa8", texto: "Música generada: ACE Music y ACE Step." },
  Imagen: { icono: Image, color: "#f59e5b", texto: "Imagen y vídeo: ComfyUI y de imagen a SVG." },
  Voz: { icono: AudioLines, color: "#38bdf8", texto: "Texto a voz y voz a texto, compartidos por todos los programas." },
  "Mis Proyectos": { icono: FolderHeart, color: "#34d399", texto: "Los proyectos propios: Echo, Radio Slop, Anyone y GPU Swap." },
  Motores: { icono: Cpu, color: "#a3b1c6", texto: "Lo que carga los modelos de lenguaje para los demás: llama.cpp, Strata y Bonsai, con Llama-Swap delante (puerto 8082), que arranca cada modelo cuando se le pide." },
};

/** Las categorías que van con el sistema, no con los programas. */
export const DE_SISTEMA = ["Motores"];

export function categoria(nombre: string): Categoria {
  return META[nombre] ?? { icono: Music, color: "#94a3b8", texto: "" };
}
