import { ListPlus, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import type { TextoPrueba } from "../api";
import { plural } from "../formato";
import { Boton } from "./comunes";

interface Props {
  documentos: string[];
  textos: TextoPrueba[];
  /** Las preguntas cambian con ellos: guardan los números de los que las responden. */
  onCambio: (documentos: string[], textos: TextoPrueba[]) => void;
}

/** Los documentos entre los que se busca, en las pruebas de embeddings. */
export default function EditorDocumentos({ documentos, textos, onCambio }: Props) {
  const [pegar, setPegar] = useState<string | null>(null);
  const varios = (pegar ?? "").split("\n").map((l) => l.trim()).filter(Boolean);
  const anadir = (l: string[]) => onCambio([...documentos, ...l], textos);
  const quitar = (i: number) =>
    onCambio(
      documentos.filter((_, k) => k !== i),
      textos.map((t) => ({ ...t, buenos: t.buenos?.filter((b) => b !== i).map((b) => (b > i ? b - 1 : b)) })),
    );
  return (
    <>
      <div className="sb-textos-cabeza">
        <h4>{plural(documentos.filter((d) => d.trim()).length, "documento", "documentos")}</h4>
        <Boton icono={ListPlus} tipo="fantasma" pequeno onClick={() => setPegar(pegar === null ? "" : null)}>
          Pegar varios
        </Boton>
        <Boton icono={Plus} pequeno onClick={() => anadir([""])}>
          Añadir
        </Boton>
      </div>
      {pegar !== null && (
        <div className="sb-pegar">
          <textarea rows={5} autoFocus placeholder="Uno por línea" value={pegar} onChange={(e) => setPegar(e.target.value)} />
          <Boton
            icono={Plus}
            pequeno
            disabled={!varios.length}
            onClick={() => {
              anadir(varios);
              setPegar(null);
            }}
          >
            Añadir {varios.length || ""}
          </Boton>
        </div>
      )}
      <ul className="sb-textos sb-documentos">
        {documentos.map((d, i) => (
          <li key={i} className="sin-referencia">
            <span className="sb-numero">{i + 1}</span>
            <textarea rows={2} aria-label={`Documento ${i + 1}`} placeholder="Un párrafo, una nota…" value={d} onChange={(e) => onCambio(documentos.map((x, k) => (k === i ? e.target.value : x)), textos)} />
            <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar" onClick={() => quitar(i)} />
          </li>
        ))}
      </ul>
    </>
  );
}

/** Los números que se han escrito, sin los que no existen. */
export const numeros = (s: string, n: number) => [...new Set((s.match(/\d+/g) ?? []).map((x) => Number(x) - 1).filter((x) => x >= 0 && x < n))];

/** Qué documentos responden a una pregunta: sus números, y debajo cómo empiezan. */
export function Responden({ documentos, buenos, onBuenos }: { documentos: string[]; buenos: number[]; onBuenos: (b: number[]) => void }) {
  const [escrito, setEscrito] = useState<string | null>(null);
  return (
    <label className="sb-responden">
      <span>Lo responde el documento</span>
      <input
        inputMode="numeric"
        placeholder="3"
        value={escrito ?? buenos.map((b) => b + 1).join(", ")}
        onChange={(e) => {
          setEscrito(e.target.value);
          onBuenos(numeros(e.target.value, documentos.length));
        }}
        onBlur={() => setEscrito(null)}
      />
      {buenos.map((b) => (
        <small key={b}>
          {b + 1}. {documentos[b]}
        </small>
      ))}
    </label>
  );
}
