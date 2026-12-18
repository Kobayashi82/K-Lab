import { AudioLines, FolderHeart, Image, MessageSquareText, Music, type LucideIcon } from "lucide-react";

export interface Categoria { icono: LucideIcon; color: string; texto: string }

const META: Record<string, Categoria> = {
  Texto: { icono: MessageSquareText, color: "#8b7cf6", texto: "Modelos de lenguaje: los motores, el servidor que los reparte y los chats." },
  Audio: { icono: Music, color: "#ec6fa8", texto: "Música generada: ACE Music y ACE Step." },
  Imagen: { icono: Image, color: "#f59e5b", texto: "Imagen y vídeo: ComfyUI y de imagen a SVG." },
  Voz: { icono: AudioLines, color: "#38bdf8", texto: "Texto a voz y voz a texto, compartidos por todos los programas." },
  "Mis Proyectos": { icono: FolderHeart, color: "#34d399", texto: "Los proyectos propios: Echo, Radio Slop, Anyone y GPU Swap." },
};

export function categoria(nombre: string): Categoria {
  return META[nombre] ?? { icono: Music, color: "#94a3b8", texto: "" };
}
