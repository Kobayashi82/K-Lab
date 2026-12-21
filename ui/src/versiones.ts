import type { Prueba } from "./api";

/** Lo que tenía de distinto una prueba antes de cambiarla, para leerlo detrás de «tenía». */
export function queCambia(antes: Prueba, ahora: Prueba): string {
  const otro = (f: (p: Prueba) => unknown) => JSON.stringify(f(antes) ?? null) !== JSON.stringify(f(ahora) ?? null);
  const audios = antes.tipo === "oir";
  const resto = (p: Prueba) => [p.sistema, p.ajustes.temperatura, p.ajustes.max_tokens, p.ajustes.contexto, p.ajustes.pensar];
  const l = [
    !antes.muestra !== !ahora.muestra ? (antes.muestra ? "una voz que clonar" : "la voz de cada modelo") : otro((p) => p.muestra?.audio) ? "otra voz que clonar" : otro((p) => p.muestra?.texto) && "otro texto para la voz que se clona",
    otro((p) => p.aumento) && "otro aumento",
    otro((p) => p.prompt) && "otro prompt",
    otro((p) => p.textos.map((t) => t.imagenes ?? [])) && "otras imágenes",
    audios ? otro((p) => p.textos.map((t) => t.audio)) && "otros audios" : !["fondo", "ampliar"].includes(antes.tipo) && otro((p) => p.textos.map((t) => t.texto)) && "otros textos",
    otro((p) => p.textos.map((t) => t.letra ?? "")) && "otra letra",
    otro((p) => p.documentos) && "otros documentos",
    otro((p) => p.preguntas) && "otras preguntas",
    otro((p) => p.idioma) && "otro idioma",
    otro((p) => p.imagen) && "otro tamaño",
    otro((p) => p.segundos) && "otra duración",
    otro((p) => p.ajustes.semilla) && "otra semilla",
    antes.tipo === "texto" && otro(resto) && "otros ajustes",
  ].filter((x): x is string => !!x);
  return l.length > 1 ? `${l.slice(0, -1).join(", ")} y ${l[l.length - 1]}` : (l[0] ?? "otros datos");
}
