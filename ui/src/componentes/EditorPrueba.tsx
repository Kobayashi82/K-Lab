import { ListPlus, Plus, Save, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import * as api from "../api";
import type { Prueba, TextoPrueba } from "../api";
import { useKLab } from "../estado";
import { plural } from "../formato";
import CajaTexto from "./CajaTexto";
import CampoNumero from "./CampoNumero";
import { Boton, Interruptor } from "./comunes";

const VACIA: Prueba = { id: "", nombre: "", descripcion: "", prompt: "{texto}", sistema: "", ajustes: { temperatura: 0, semilla: 1, max_tokens: 1024, contexto: 8192, pensar: false }, textos: [{ texto: "" }] };

/** Crear o cambiar una prueba: su prompt, sus textos y cómo se pregunta. */
export default function EditorPrueba({ prueba, conResultados, onCerrar, onGuardada }: { prueba?: Prueba; conResultados?: boolean; onCerrar: () => void; onGuardada: (id: string) => void }) {
  const { hacer } = useKLab();
  const [p, setP] = useState<Prueba>(() => structuredClone(prueba ?? VACIA));
  const [pegar, setPegar] = useState<string | null>(null);
  const [guardando, setGuardando] = useState(false);
  const siguiente = useRef(p.textos.length);
  const [claves, setClaves] = useState(() => p.textos.map((_, i) => i));

  const poner = (c: Partial<Prueba>) => setP((x) => ({ ...x, ...c }));
  const ajuste = (c: Partial<Prueba["ajustes"]>) => setP((x) => ({ ...x, ajustes: { ...x.ajustes, ...c } }));
  const texto = (i: number, c: Partial<TextoPrueba>) => setP((x) => ({ ...x, textos: x.textos.map((t, k) => (k === i ? { ...t, ...c } : t)) }));
  const anadir = (l: TextoPrueba[]) => {
    setP((x) => ({ ...x, textos: [...x.textos, ...l] }));
    setClaves((k) => [...k, ...l.map(() => siguiente.current++)]);
  };
  const quitar = (i: number) => {
    setP((x) => ({ ...x, textos: x.textos.filter((_, k) => k !== i) }));
    setClaves((k) => k.filter((_, x) => x !== i));
  };

  const buenos = p.textos.filter((t) => t.texto.trim());
  const falta = !p.nombre.trim() ? "Ponle un nombre" : !p.prompt.includes("{texto}") ? "Al prompt le falta {texto}" : !buenos.length ? "Escribe algún texto" : null;
  const varios = (pegar ?? "").split("\n").map((l) => l.trim()).filter(Boolean);

  const guardar = async () => {
    setGuardando(true);
    let id = "";
    const bien = await hacer("No se pudo guardar", async () => {
      id = await api.sandboxGuardar({ ...p, textos: buenos });
    });
    setGuardando(false);
    if (bien) onGuardada(id);
  };

  // Un clic fuera no lo cierra: se perdería lo escrito.
  return (
    <div className="velo">
      <div className="dialogo ancho sb-editor" role="dialog" aria-modal aria-label={prueba ? "Editar la prueba" : "Nueva prueba"}>
        <h3>{prueba ? "Editar la prueba" : "Nueva prueba"}</h3>
        <div className="sb-editor-cuerpo">
          <label className="campo">
            <span>Nombre</span>
            <CajaTexto valor={p.nombre} onValor={(nombre) => poner({ nombre })} autoFocus={!prueba} maxLength={80} />
          </label>
          <label className="campo">
            <span>Descripción</span>
            <CajaTexto valor={p.descripcion} onValor={(descripcion) => poner({ descripcion })} placeholder="Para qué es (opcional)" maxLength={300} />
          </label>
          <label className="campo">
            <span>Prompt</span>
            <textarea rows={4} value={p.prompt} onChange={(e) => poner({ prompt: e.target.value })} spellCheck={false} />
            <small>
              <code>{"{texto}"}</code> se cambia por cada uno de los textos de abajo. Para preguntar los textos tal cual, deja solo <code>{"{texto}"}</code>.
            </small>
          </label>

          <div className="sb-textos-cabeza">
            <h4>{plural(buenos.length, "texto", "textos")}</h4>
            <Boton icono={ListPlus} tipo="fantasma" pequeno onClick={() => setPegar(pegar === null ? "" : null)}>
              Pegar varios
            </Boton>
            <Boton icono={Plus} pequeno onClick={() => anadir([{ texto: "" }])}>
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
                  anadir(varios.map((t) => ({ texto: t })));
                  setPegar(null);
                }}
              >
                Añadir {varios.length || ""}
              </Boton>
            </div>
          )}
          <ul className="sb-textos">
            {p.textos.map((t, i) => (
              <li key={claves[i]}>
                <span className="sb-numero">{i + 1}</span>
                <textarea rows={2} aria-label={`Texto ${i + 1}`} placeholder="Texto" value={t.texto} onChange={(e) => texto(i, { texto: e.target.value })} />
                <textarea rows={2} aria-label={`Referencia del texto ${i + 1}`} placeholder="Respuesta de referencia (opcional)" value={t.referencia ?? ""} onChange={(e) => texto(i, { referencia: e.target.value })} />
                <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar" onClick={() => quitar(i)} />
              </li>
            ))}
          </ul>

          <details className="sb-ajustes">
            <summary>Cómo se pregunta</summary>
            <label className="campo">
              <span>Instrucciones de sistema</span>
              <textarea rows={2} placeholder="Ninguna" value={p.sistema} onChange={(e) => poner({ sistema: e.target.value })} />
            </label>
            <div className="sb-ajustes-fila">
              <label className="campo">
                <span>Temperatura</span>
                <CampoNumero valor={String(p.ajustes.temperatura)} onValor={(v) => ajuste({ temperatura: Number(v) })} min={0} max={2} />
                <small>0: siempre responde lo mismo</small>
              </label>
              <label className="campo">
                <span>Respuesta como mucho</span>
                <CampoNumero valor={String(p.ajustes.max_tokens)} onValor={(v) => ajuste({ max_tokens: Math.round(Number(v)) })} min={1} max={32768} unidad="tokens" />
              </label>
              <label className="campo">
                <span>Contexto</span>
                <CampoNumero valor={String(p.ajustes.contexto)} onValor={(v) => ajuste({ contexto: Math.round(Number(v)) })} min={1024} max={262144} unidad="tokens" />
                <small>Los de Llama-Swap llevan el suyo</small>
              </label>
            </div>
            <div className="sb-pensar">
              <Interruptor encendido={p.ajustes.pensar} onClick={() => ajuste({ pensar: !p.ajustes.pensar })} />
              <span>Dejar que piensen antes de responder los que sepan</span>
            </div>
          </details>
        </div>
        {conResultados && <p className="tenue act-nota">Si cambias el prompt, los textos o los ajustes, los resultados de antes se guardan aparte. El nombre, la descripción y las referencias se pueden cambiar sin más.</p>}
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cancelar
          </Boton>
          <Boton icono={Save} tipo="primario" disabled={!!falta || guardando} onClick={guardar}>
            {falta ?? "Guardar"}
          </Boton>
        </div>
      </div>
    </div>
  );
}
