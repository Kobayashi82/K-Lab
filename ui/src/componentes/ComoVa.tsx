import type { Trabajo } from "../api";
import { bytes, duracion } from "../formato";

/** Al pie de la barra de una descarga: a la izquierda lo que falta, y a la derecha la velocidad y lo que lleva. */
export default function ComoVa({ t }: { t: Trabajo }) {
  const p = t.progreso;
  if (!p) return <small>{t.paso}</small>;
  return (
    <small className="como-va">
      {/* Sin velocidad, o acaba de empezar o se ha cortado la conexión, y eso lo dice el paso. */}
      <span>{p.velocidad > 0 ? `faltan ${duracion((p.total - p.hecho) / p.velocidad)}` : t.paso.startsWith("Descargando") ? "empezando" : t.paso}</span>
      <span>
        {p.velocidad > 0 && `${bytes(p.velocidad)}/s · `}
        {bytes(p.hecho)} de {bytes(p.total)}
      </span>
    </small>
  );
}
