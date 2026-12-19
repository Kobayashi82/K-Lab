import { CopyPlus, ListPlus, Plus, Save, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import * as api from "../api";
import type { Prueba, TextoPrueba, TipoPrueba } from "../api";
import { useKLab } from "../estado";
import { plural } from "../formato";
import { TIPOS } from "../tiposPrueba";
import CajaTexto from "./CajaTexto";
import CampoNumero from "./CampoNumero";
import { Boton, Interruptor } from "./comunes";
import EditorDocumentos, { Responden } from "./EditorDocumentos";
import ImagenesCaso from "./ImagenesCaso";

const VACIA: Prueba = { id: "", tipo: "texto", nombre: "", descripcion: "", prompt: "{texto}", sistema: "", ajustes: { temperatura: 0, semilla: 1, max_tokens: 1024, contexto: 8192, pensar: false }, textos: [{ texto: "" }] };

/** Crear o cambiar una prueba: su prompt, sus textos y cómo se pregunta. */
const TAMANOS = [
  { nombre: "Cuadrada", ancho: 1024, alto: 1024 },
  { nombre: "Horizontal", ancho: 1344, alto: 768 },
  { nombre: "Vertical", ancho: 768, alto: 1344 },
];

export default function EditorPrueba({ prueba, tipo: deTipo = "texto", conResultados, onCerrar, onGuardada }: { prueba?: Prueba; tipo?: TipoPrueba; conResultados?: boolean; onCerrar: () => void; onGuardada: (id: string) => void }) {
  const { hacer } = useKLab();
  const [p, setP] = useState<Prueba>(() => structuredClone(prueba ?? { ...VACIA, tipo: deTipo, ...(deTipo === "imagen" ? { imagen: { ancho: 1024, alto: 1024 } } : {}), ...(deTipo === "embeddings" ? { documentos: ["", ""], ajustes: { ...VACIA.ajustes, contexto: 2048 } } : {}) }));
  const { uno, varios: losTextos, nombre: suTipo } = TIPOS[p.tipo];
  const img = p.imagen;
  const edicion = p.tipo === "edicion";
  const documentos = p.documentos;
  /** Las que lanzan flujos de ComfyUI: sin referencia ni ajustes de texto. */
  const visual = !!img || edicion;
  const [pegar, setPegar] = useState<string | null>(null);
  const [guardando, setGuardando] = useState(false);
  const siguiente = useRef(p.textos.length);
  const [claves, setClaves] = useState(() => p.textos.map((_, i) => i));

  const poner = (c: Partial<Prueba>) => setP((x) => ({ ...x, ...c }));
  const ajuste = (c: Partial<Prueba["ajustes"]>) => setP((x) => ({ ...x, ajustes: { ...x.ajustes, ...c } }));
  const texto = (i: number, c: Partial<TextoPrueba>) => setP((x) => ({ ...x, textos: x.textos.map((t, k) => (k === i ? { ...t, ...c } : t)) }));
  // Por su clave y no por su sitio: mientras se prepara una imagen se puede quitar otro caso.
  const orden = useRef(claves);
  orden.current = claves;
  const imagenes = (clave: number, f: (l: string[]) => string[]) => setP((x) => ({ ...x, textos: x.textos.map((t, k) => (orden.current[k] === clave ? { ...t, imagenes: f(t.imagenes ?? []) } : t)) }));
  const anadir = (l: TextoPrueba[]) => {
    setP((x) => ({ ...x, textos: [...x.textos, ...l] }));
    setClaves((k) => [...k, ...l.map(() => siguiente.current++)]);
  };
  const quitar = (i: number) => {
    setP((x) => ({ ...x, textos: x.textos.filter((_, k) => k !== i) }));
    setClaves((k) => k.filter((_, x) => x !== i));
  };

  const buenos = p.textos.filter((t) => t.texto.trim() || t.imagenes?.length);
  const aMedias = edicion && buenos.findIndex((t) => !t.texto.trim() || !t.imagenes?.length);
  const falta = !p.nombre.trim() ? "Ponle un nombre" : !p.prompt.includes("{texto}") ? "Al prompt le falta {texto}" : !buenos.length ? (edicion ? "Añade algún caso" : `Escribe algún ${uno}`) : typeof aMedias === "number" && aMedias >= 0 ? (buenos[aMedias].texto.trim() ? "Hay un caso sin imagen" : "Hay un caso sin instrucción") : !documentos ? null : documentos.length < 2 ? "Hacen falta dos documentos" : documentos.some((d) => !d.trim()) ? "Hay un documento vacío" : buenos.some((t) => !t.buenos?.length) ? "Falta decir qué documento responde" : null;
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
        <h3>{prueba ? "Editar la prueba" : `Nueva prueba de ${suTipo.toLowerCase()}`}</h3>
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
            <span>{img ? "Para todos los prompts" : edicion ? "Para todas las instrucciones" : documentos ? "Para todas las preguntas" : "Prompt"}</span>
            <textarea rows={visual || documentos ? 2 : 4} value={p.prompt} onChange={(e) => poner({ prompt: e.target.value })} spellCheck={false} />
            <small>
              <code>{"{texto}"}</code> se cambia por {edicion ? "la instrucción de cada caso" : `cada uno de los ${losTextos} de abajo`}. {visual ? "Alrededor se puede poner algo común, como un estilo." : documentos ? "Lo que cada modelo necesita delante lo pone K-Lab solo." : "Para preguntar los textos tal cual, deja solo {texto}."}
            </small>
          </label>

          {img && (
            <div className="sb-tamano">
              <div className="campo">
                <span>Tamaño</span>
                <span className="segmentos">
                  {TAMANOS.map((t) => (
                    <button key={t.nombre} type="button" className={img.ancho === t.ancho && img.alto === t.alto ? "activo" : undefined} onClick={() => poner({ imagen: { ancho: t.ancho, alto: t.alto } })}>
                      {t.nombre}
                    </button>
                  ))}
                </span>
              </div>
              {(["ancho", "alto"] as const).map((k) => (
                <label key={k} className="campo">
                  <span>{k === "ancho" ? "Ancho" : "Alto"}</span>
                  <CampoNumero valor={String(img[k])} onValor={(v) => poner({ imagen: { ...img, [k]: Math.round(Number(v)) } })} min={256} max={2048} unidad="px" />
                </label>
              ))}
              <label className="campo">
                <span>Semilla</span>
                <CampoNumero valor={String(p.ajustes.semilla)} onValor={(v) => ajuste({ semilla: Math.max(0, Math.round(Number(v))) })} min={0} max={4294967295} />
              </label>
            </div>
          )}

          {edicion && (
            <label className="campo sb-semilla">
              <span>Semilla</span>
              <CampoNumero valor={String(p.ajustes.semilla)} onValor={(v) => ajuste({ semilla: Math.max(0, Math.round(Number(v))) })} min={0} max={4294967295} />
            </label>
          )}

          {documentos && <EditorDocumentos documentos={documentos} textos={p.textos} onCambio={(d, t) => poner({ documentos: d, textos: t })} />}

          <div className="sb-textos-cabeza">
            <h4>{plural(buenos.length, uno, losTextos)}</h4>
            {!edicion && (
              <Boton icono={ListPlus} tipo="fantasma" pequeno onClick={() => setPegar(pegar === null ? "" : null)}>
                Pegar varios
              </Boton>
            )}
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
          {edicion && <p className="tenue act-nota">Cada caso es una imagen, o varias, y lo que hay que hacer con ella. Con varias, la instrucción puede nombrarlas por su número (image 1, image 2), y el resultado toma el tamaño de la primera. Las imágenes se reducen a un megapíxel.</p>}
          <ul className="sb-textos">
            {p.textos.map((t, i) => (
              <li key={claves[i]} className={edicion ? "con-imagenes" : visual ? "sin-referencia" : undefined}>
                <span className="sb-numero">{i + 1}</span>
                {edicion && <ImagenesCaso imagenes={t.imagenes ?? []} onImagenes={(f) => imagenes(claves[i], f)} />}
                <textarea rows={edicion ? 3 : 2} aria-label={`${i + 1}`} placeholder={documentos ? "¿…?" : edicion ? "Change the jacket to red, keep everything else unchanged" : visual ? "A red fox sleeping in the snow, morning light" : "Texto"} value={t.texto} onChange={(e) => texto(i, { texto: e.target.value })} />
                {documentos && <Responden documentos={documentos} buenos={t.buenos ?? []} onBuenos={(b) => texto(i, { buenos: b })} />}
                {!visual && !documentos && <textarea rows={2} aria-label={`Referencia del texto ${i + 1}`} placeholder="Respuesta de referencia (opcional)" value={t.referencia ?? ""} onChange={(e) => texto(i, { referencia: e.target.value })} />}
                <span className="sb-caso-botones">
                  {edicion && <Boton icono={CopyPlus} tipo="fantasma" pequeno title="Otro caso con la misma imagen" disabled={!t.imagenes?.length} onClick={() => anadir([{ texto: "", imagenes: t.imagenes }])} />}
                  <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar" onClick={() => quitar(i)} />
                </span>
              </li>
            ))}
          </ul>

          {!visual && !documentos && <details className="sb-ajustes">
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
          </details>}
        </div>
        {conResultados && <p className="tenue act-nota">{edicion ? "Si cambias las imágenes, las instrucciones o la semilla" : documentos ? "Si cambias los documentos o las preguntas" : visual ? "Si cambias los prompts, el tamaño o la semilla" : "Si cambias el prompt, los textos o los ajustes"}, los resultados de antes se guardan aparte. {documentos ? "El nombre, la descripción y qué documento responde" : "El nombre, la descripción y las referencias"} se pueden cambiar sin más.</p>}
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
