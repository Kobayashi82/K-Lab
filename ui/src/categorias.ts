import { AudioLines, Cpu, Image, MessageSquareText, Music, ServerCog, type LucideIcon } from "lucide-react";

export interface Categoria { icono: LucideIcon; color: string; texto: string }

const META: Record<string, Categoria> = {
  Texto: { icono: MessageSquareText, color: "#8b7cf6", texto: "Lo que habla con los modelos de lenguaje: Open WebUI, Echo y Anyone. Los modelos los cargan los motores." },
  Audio: { icono: Music, color: "#ec6fa8", texto: "Música generada: ACE Music, ACE Step y Radio Slop." },
  Imagen: { icono: Image, color: "#f59e5b", texto: "Imagen y vídeo: ComfyUI y de imagen a SVG." },
  Voz: { icono: AudioLines, color: "#38bdf8", texto: "Texto a voz y voz a texto, compartidos por todos los programas." },
  Motores: { icono: Cpu, color: "#a3e635", texto: "Lo que carga los modelos de lenguaje para los demás: llama.cpp, Strata y Bonsai, con Llama-Swap delante (puerto 8082), que arranca cada modelo cuando se le pide." },
  Servicios: { icono: ServerCog, color: "#94a3b8", texto: "Lo que funciona por debajo de los demás. GPU Swap reparte la gráfica hasta que K-Lab lo absorba (fase 5)." },
};

/**
 * Las categorías que no son de programas y no salen en ese grupo del menú. Motores va en Sistema; Servicios (GPU Swap,
 * hasta que K-Lab lo absorba) no tiene entrada: se llega desde Rendimiento.
 */
export const DE_SISTEMA = ["Motores", "Servicios"];

export function categoria(nombre: string): Categoria {
  return META[nombre] ?? { icono: Music, color: "#94a3b8", texto: "" };
}
