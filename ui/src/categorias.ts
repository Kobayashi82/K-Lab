import { AudioLines, Cpu, Ear, Image, MessageSquareText, Music, type LucideIcon } from "lucide-react";
import type { Ficha } from "./api";

export interface Categoria { icono: LucideIcon; color: string; texto: string }

const META: Record<string, Categoria> = {
  Texto: { icono: MessageSquareText, color: "#8b7cf6", texto: "Lo que habla con los modelos de lenguaje: Open WebUI, Echo y Anyone. Los modelos los cargan los motores." },
  Audio: { icono: Music, color: "#ec6fa8", texto: "Música generada: ACE Music, ACE Step y Radio Slop." },
  Imagen: { icono: Image, color: "#f59e5b", texto: "Imagen y vídeo: K-Studio para crear, ComfyUI y de imagen a SVG." },
  Voz: { icono: AudioLines, color: "#38bdf8", texto: "Texto a voz y voz a texto, compartidos por todos los programas." },
  Motores: { icono: Cpu, color: "#a3e635", texto: "Lo que carga los modelos de lenguaje para los demás: llama.cpp, Strata y Bonsai, con Llama-Swap delante (puerto 8082), que arranca cada modelo cuando se le pide." },
};

export function categoria(nombre: string): Categoria {
  return META[nombre] ?? { icono: Music, color: "#94a3b8", texto: "" };
}

/** Los dos apartados de Voz: unos hablan y otros escriben lo que oyen. */
export const DE_VOZ = [
  { hace: "hablar", titulo: "Texto a voz", icono: AudioLines, color: "#38bdf8" },
  { hace: "oir", titulo: "Voz a texto", icono: Ear, color: "#22d3ee" },
] as const;

/** El icono y el color de un programa sin imagen: los de su categoría o, en Voz, los de su apartado. */
export function iconoPrograma(p: Pick<Ficha, "categoria" | "voz">): Pick<Categoria, "icono" | "color"> {
  return DE_VOZ.find((x) => x.hace === p.voz?.hace) ?? categoria(p.categoria);
}
