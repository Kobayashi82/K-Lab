import type { Evento } from "../api";
import { duracion, hora } from "../formato";

type Tono = "verde" | "azul" | "ambar" | "rojo" | "gris";

/** Qué dice cada evento del reparto de la gráfica y de qué color va. */
const EVENTOS: Record<string, [string, Tono]> = {
  pide: ["Pide turno", "azul"],
  pedido: ["Pide turno", "azul"],
  espera: ["En cola", "ambar"],
  concede: ["Turno concedido", "verde"],
  concedido: ["Turno concedido", "verde"],
  terminado: ["Turno terminado", "gris"],
  soltado: ["Suelta la gráfica", "gris"],
  suelta: ["Suelta la gráfica", "gris"],
  renueva: ["Renueva el turno", "gris"],
  aviso: ["Cuenta atrás en pantalla", "ambar"],
  avisa: ["Le pide que suelte la gráfica", "ambar"],
  avisando: ["Le pide que suelte la gráfica", "ambar"],
  aviso_fallido: ["No se le pudo avisar", "rojo"],
  cancelando: ["Cancelando su turno", "rojo"],
  cancelado: ["Turno cancelado", "rojo"],
  cancela: ["Turno cancelado", "rojo"],
  caducado: ["Turno caducado", "rojo"],
  caduca: ["Turno caducado", "rojo"],
  denegado: ["Turno denegado", "rojo"],
  juego: ["Juego abierto: turnos en pausa", "ambar"],
  fin_juego: ["Sin juego: turnos reanudados", "verde"],
  pausa: ["Turnos en pausa", "ambar"],
  fin_pausa: ["Fin de la pausa", "verde"],
  reanuda: ["Turnos reanudados", "verde"],
  descarga: ["Descarga de la gráfica", "gris"],
  libera: ["Descargado para dejar sitio", "ambar"],
  cierra: ["Cerrado para dejar sitio", "ambar"],
  carga: ["Carga en la gráfica", "azul"],
  arranque: ["Empieza el reparto", "azul"],
};

export function textoEvento(e: Evento): string {
  return EVENTOS[e.evento]?.[0] ?? e.evento.replace(/_/g, " ");
}

type Linea = Evento & { lleva?: number; alMomento?: boolean; veces: number; desde: number };

const mismo = (a: Evento, b: Evento) => a.evento === b.evento && a.cliente === b.cliente && a.recurso === b.recurso && a.motivo === b.motivo && a.prioridad === b.prioridad && String(a.necesita ?? "") === String(b.necesita ?? "");

/** Los que se repiten seguidos, en una sola línea: la del último, con cuántas veces y desde cuándo. */
function juntar(lista: Omit<Linea, "veces" | "desde">[]): Linea[] {
  const out: Linea[] = [];
  for (const e of lista) {
    const nuevo = out[out.length - 1];
    // Los turnos no se juntan: cada uno tiene su duración.
    if (nuevo && !e.turno && !nuevo.turno && mismo(nuevo, e)) {
      nuevo.veces++;
      nuevo.desde = e.t;
    } else out.push({ ...e, veces: 1, desde: e.t });
  }
  return out;
}

/** Junta «pide» y «concede» del mismo turno cuando llegan a la vez, y apunta cuánto duró cada turno al terminar. */
function preparar(historial: Evento[]): (Evento & { lleva?: number; alMomento?: boolean })[] {
  // El historial llega del más nuevo al más viejo.
  // Los números de los turnos se repiten cada vez que se abre K-Lab: el que vale es el anterior más cercano.
  const concedido = (i: number) => historial.slice(i + 1).find((x) => x.turno === historial[i].turno && (x.evento === "concede" || x.evento === "concedido"))?.t;
  const out: (Evento & { lleva?: number; alMomento?: boolean })[] = [];
  for (let i = 0; i < historial.length; i++) {
    const e = historial[i];
    const nuevo = out[out.length - 1];
    if ((e.evento === "pide" || e.evento === "pedido") && nuevo && nuevo.turno === e.turno && (nuevo.evento === "concede" || nuevo.evento === "concedido") && nuevo.t - e.t < 1) {
      nuevo.alMomento = true;
      continue;
    }
    const desde = e.turno ? concedido(i) : undefined;
    out.push({ ...e, lleva: e.evento === "terminado" && desde !== undefined ? e.t - desde : undefined });
  }
  return out;
}

export default function Actividad({ historial, max, columnas = false }: { historial: Evento[]; max?: number; columnas?: boolean }) {
  const lista = juntar(preparar(historial)).slice(0, max);
  return (
    <ol className={columnas ? "actividad dos-columnas" : "actividad"}>
      {lista.map((e, i) => {
        const tono = EVENTOS[e.evento]?.[1] ?? "gris";
        const recursos = e.necesita ?? (e.recurso ? [e.recurso] : []);
        const juego = e.evento === "juego" || e.evento === "pausa";
        return (
          <li key={`${e.t}-${i}`} className={`evento tono-${tono}`}>
            <time>{hora(e.t)}</time>
            <span className="evento-punto" />
            <div className="evento-cuerpo">
              <div className="evento-linea">
                <strong>{textoEvento(e)}</strong>
                {e.cliente && <span className="evento-quien">{e.cliente}</span>}
                {recursos.map((r) => (
                  <code key={r} className="etiqueta">
                    {r}
                  </code>
                ))}
                {e.veces > 1 && <span className="evento-veces">{e.veces} veces</span>}
                {juego && e.motivo && <code className="etiqueta etiqueta-ambar">{e.motivo}</code>}
              </div>
              {(e.veces > 1 || e.alMomento || e.lleva !== undefined || (e.motivo && !juego) || e.prioridad === "rapida") && (
                <small>
                  {[e.alMomento ? "sin esperar" : null, e.lleva !== undefined ? `duró ${duracion(e.lleva)}` : null, e.prioridad === "rapida" ? "prioridad rápida" : null, !juego ? e.motivo : null, e.veces > 1 ? `la primera, ${hora(e.desde)}` : null].filter(Boolean).join(" · ")}
                </small>
              )}
            </div>
          </li>
        );
      })}
    </ol>
  );
}
