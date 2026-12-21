import { Plus, Trash2 } from "lucide-react";
import type { PreguntaDecidir, TextoPrueba } from "../api";
import { plural } from "../formato";
import { Boton } from "./comunes";

const TIPOS_PREGUNTA = [
  { id: "sino", nombre: "Sí o no" },
  { id: "elegir", nombre: "Elegir una" },
  { id: "nivel", nombre: "Un nivel" },
] as const;
export const MAX_PREGUNTAS = 16;

/** Las respuestas que caben en una pregunta, en su orden: en las de sí o no, primero sí. */
export const clavesDe = (q: PreguntaDecidir) => (q.tipo === "sino" ? ["si", "no"] : (q.opciones ?? []).map((o) => o.clave));
/** Cómo se lee una respuesta. */
export const leer = (q: PreguntaDecidir, c: string) => (q.tipo === "sino" ? (c === "si" ? "Sí" : c === "no" ? "No" : c) : c);

interface Props {
  preguntas: PreguntaDecidir[];
  textos: TextoPrueba[];
  /** Los documentos cambian con ellas: guardan la respuesta buena a cada una. */
  onCambio: (preguntas: PreguntaDecidir[], textos: TextoPrueba[]) => void;
}

/** Las preguntas cerradas de una prueba de decidir: las mismas para todos los documentos. */
export default function EditorPreguntas({ preguntas, textos, onCambio }: Props) {
  /** Cambia una pregunta y, en cada documento, la respuesta buena que deja de existir o cambia de nombre. */
  const cambiar = (i: number, q: PreguntaDecidir, renombra?: [string, string]) =>
    onCambio(
      preguntas.map((x, k) => (k === i ? q : x)),
      textos.map((t) => {
        if (!t.correctas?.length) return t;
        const c = [...t.correctas];
        if (renombra && c[i] === renombra[0]) c[i] = renombra[1];
        if (c[i] && !clavesDe(q).includes(c[i])) c[i] = "";
        return { ...t, correctas: c };
      }),
    );
  const anadir = () => onCambio([...preguntas, { tipo: "sino", texto: "" }], textos.map((t) => (t.correctas?.length ? { ...t, correctas: [...t.correctas, ""] } : t)));
  const quitar = (i: number) => onCambio(preguntas.filter((_, k) => k !== i), textos.map((t) => (t.correctas?.length ? { ...t, correctas: t.correctas.filter((_, k) => k !== i) } : t)));

  return (
    <>
      <div className="sb-textos-cabeza">
        <h4>{plural(preguntas.length, "pregunta", "preguntas")}</h4>
        <Boton icono={Plus} pequeno disabled={preguntas.length >= MAX_PREGUNTAS} title={preguntas.length >= MAX_PREGUNTAS ? `Como mucho, ${MAX_PREGUNTAS}` : undefined} onClick={anadir}>
          Añadir
        </Boton>
      </div>
      <ul className="sb-textos sb-preguntas">
        {preguntas.map((q, i) => (
          <li key={i}>
            <span className="sb-numero">{i + 1}</span>
            <div className="sb-pregunta">
              <span className="segmentos">
                {TIPOS_PREGUNTA.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    aria-pressed={q.tipo === t.id}
                    className={q.tipo === t.id ? "activo" : undefined}
                    onClick={() => cambiar(i, { ...q, tipo: t.id, opciones: t.id === "sino" ? undefined : q.opciones?.length ? q.opciones : t.id === "nivel" ? [{ clave: "bajo" }, { clave: "medio" }, { clave: "alto" }] : [{ clave: "" }, { clave: "" }] })}
                  >
                    {t.nombre}
                  </button>
                ))}
              </span>
              <textarea rows={1} aria-label={`Pregunta ${i + 1}`} placeholder={q.tipo === "sino" ? "¿Pide que le devuelvan el dinero?" : q.tipo === "nivel" ? "¿Qué urgencia tiene?" : "¿Qué departamento debe llevarlo?"} value={q.texto} onChange={(e) => cambiar(i, { ...q, texto: e.target.value })} />
              {q.tipo !== "sino" && (
                <div className="sb-opciones-pregunta">
                  {q.tipo === "nivel" && <small className="tenue">De menos a más</small>}
                  {(q.opciones ?? []).map((o, k) => (
                    <div key={k} className="sb-opcion">
                      <input aria-label={`Opción ${k + 1}`} placeholder={q.tipo === "nivel" ? `nivel ${k + 1}` : "nombre"} value={o.clave} maxLength={60} onChange={(e) => cambiar(i, { ...q, opciones: q.opciones!.map((x, j) => (j === k ? { ...x, clave: e.target.value } : x)) }, [o.clave, e.target.value])} />
                      <input aria-label={`Qué quiere decir la opción ${k + 1}`} placeholder="Qué quiere decir (opcional)" value={o.descripcion ?? ""} maxLength={300} onChange={(e) => cambiar(i, { ...q, opciones: q.opciones!.map((x, j) => (j === k ? { ...x, descripcion: e.target.value || undefined } : x)) })} />
                      <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar la opción" disabled={(q.opciones?.length ?? 0) <= 2} onClick={() => cambiar(i, { ...q, opciones: q.opciones!.filter((_, j) => j !== k) })} />
                    </div>
                  ))}
                  <Boton icono={Plus} tipo="fantasma" pequeno onClick={() => cambiar(i, { ...q, opciones: [...(q.opciones ?? []), { clave: "" }] })}>
                    {q.tipo === "nivel" ? "Otro nivel" : "Otra opción"}
                  </Boton>
                </div>
              )}
            </div>
            <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar la pregunta" disabled={preguntas.length <= 1} onClick={() => quitar(i)} />
          </li>
        ))}
      </ul>
    </>
  );
}

/** La respuesta buena de un documento a cada pregunta. Sin ella, esa no se puntúa. */
export function Correctas({ preguntas, correctas, onCorrectas }: { preguntas: PreguntaDecidir[]; correctas: string[]; onCorrectas: (c: string[]) => void }) {
  return (
    <div className="sb-correctas">
      {preguntas.map((q, i) => (
        <label key={i} title={q.texto}>
          <span>
            {i + 1}. {q.texto || "Pregunta sin escribir"}
          </span>
          <select
            value={correctas[i] ?? ""}
            onChange={(e) => {
              const c = preguntas.map((_, k) => correctas[k] ?? "");
              c[i] = e.target.value;
              onCorrectas(c.some(Boolean) ? c : []);
            }}
          >
            <option value="">Sin puntuar</option>
            {clavesDe(q)
              .filter(Boolean)
              .map((c) => (
                <option key={c} value={c}>
                  {leer(q, c)}
                </option>
              ))}
          </select>
        </label>
      ))}
    </div>
  );
}
