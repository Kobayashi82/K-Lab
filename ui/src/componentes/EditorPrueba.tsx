import { AudioLines, CopyPlus, ListPlus, Plus, Save, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import * as api from "../api";
import type { Prueba, TextoPrueba, TipoPrueba } from "../api";
import { useKLab } from "../estado";
import { plural } from "../formato";
import { TIPOS } from "../tiposPrueba";
import { subirAudio } from "../audioPartida";
import AudioCaso, { esAudio } from "./AudioCaso";
import CajaTexto from "./CajaTexto";
import CampoNumero from "./CampoNumero";
import { Boton, Interruptor } from "./comunes";
import EditorDocumentos, { Responden } from "./EditorDocumentos";
import ImagenesCaso from "./ImagenesCaso";
import Transcribir from "./Transcribir";

const VACIA: Prueba = { id: "", tipo: "texto", nombre: "", descripcion: "", prompt: "{texto}", sistema: "", ajustes: { temperatura: 0, semilla: 1, max_tokens: 1024, contexto: 8192, pensar: false }, textos: [{ texto: "" }] };

/** Crear o cambiar una prueba: su prompt, sus textos y cómo se pregunta. */
const TAMANOS = [
  { nombre: "Cuadrada", ancho: 1024, alto: 1024 },
  { nombre: "Horizontal", ancho: 1344, alto: 768 },
  { nombre: "Vertical", ancho: 768, alto: 1344 },
];
const TAMANOS_VIDEO = [
  { nombre: "Horizontal", ancho: 1344, alto: 768 },
  { nombre: "Vertical", ancho: 768, alto: 1344 },
  { nombre: "Pequeño", ancho: 896, alto: 512 },
];
const IDIOMAS = [
  { nombre: "El que reconozca", id: undefined },
  { nombre: "Español", id: "es" },
  { nombre: "Inglés", id: "en" },
];
/** De qué puede partir un vídeo: el número de imágenes de cada caso. */
const PARTIDAS = [
  { nombre: "Solo el prompt", imagenes: [] },
  { nombre: "Una imagen", imagenes: ["Principio"] },
  { nombre: "Principio y final", imagenes: ["Principio", "Final"] },
];

export default function EditorPrueba({ prueba, tipo: deTipo = "texto", conResultados, copia, onCerrar, onGuardada }: { prueba?: Prueba; tipo?: TipoPrueba; conResultados?: boolean; /** Es una copia de otra: se guarda como nueva. */ copia?: boolean; onCerrar: () => void; onGuardada: (id: string) => void }) {
  const { hacer } = useKLab();
  const [p, setP] = useState<Prueba>(() => structuredClone(copia && prueba ? { ...prueba, id: "", nombre: `${prueba.nombre.slice(0, 70)} (copia)` } : prueba ?? { ...VACIA, tipo: deTipo, ...(deTipo === "imagen" ? { imagen: { ancho: 1024, alto: 1024 } } : {}), ...(deTipo === "video" ? { imagen: { ancho: 1344, alto: 768 }, segundos: 5 } : {}), ...(deTipo === "hablar" || deTipo === "oir" ? { idioma: "es" } : {}), ...(deTipo === "embeddings" ? { documentos: ["", ""], ajustes: { ...VACIA.ajustes, contexto: 2048 } } : {}) }));
  const { uno, varios: losTextos, nombre: suTipo } = TIPOS[p.tipo];
  const img = p.imagen;
  const edicion = p.tipo === "edicion";
  const documentos = p.documentos;
  /** Las que lanzan flujos de ComfyUI: sin referencia ni ajustes de texto. */
  const visual = p.tipo === "imagen" || p.tipo === "video" || edicion;
  const video = p.tipo === "video";
  const oir = p.tipo === "oir";
  const voz = oir || p.tipo === "hablar";
  const [partida, setPartida] = useState(() => (video ? (p.textos[0]?.imagenes?.length ?? 0) : 0));
  const tamanos = video ? TAMANOS_VIDEO : TAMANOS;
  const partirDe = (n: number) => {
    setPartida(n);
    // Con una imagen, el tamaño lo da ella.
    setP((x) => ({ ...x, imagen: n ? undefined : (x.imagen ?? { ancho: 1344, alto: 768 }), textos: x.textos.map((t) => ({ ...t, imagenes: t.imagenes?.slice(0, n) })) }));
  };
  const semilla = (
    <label className="campo">
      <span>Semilla</span>
      <CampoNumero valor={String(p.ajustes.semilla)} onValor={(v) => ajuste({ semilla: Math.max(0, Math.round(Number(v))) })} min={0} max={4294967295} />
    </label>
  );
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
  const audioDe = (clave: number, audio?: string) => setP((x) => ({ ...x, textos: x.textos.map((t, k) => (orden.current[k] === clave ? { ...t, audio } : t)) }));
  const anadir = (l: TextoPrueba[]) => {
    setP((x) => ({ ...x, textos: [...x.textos, ...l] }));
    setClaves((k) => [...k, ...l.map(() => siguiente.current++)]);
  };
  const quitar = (i: number) => {
    setP((x) => ({ ...x, textos: x.textos.filter((_, k) => k !== i) }));
    setClaves((k) => k.filter((_, x) => x !== i));
  };

  const losAudios = useRef<HTMLInputElement>(null);
  const [subiendo, setSubiendo] = useState(0);
  const anadirAudios = async (l: File[]) => {
    const audios = l.filter(esAudio);
    setSubiendo(audios.length);
    // De uno en uno, y cada uno en su caso.
    for (const f of audios) {
      await hacer(`No se pudo añadir ${f.name}`, async () => anadir([{ texto: "", audio: await subirAudio(f) }]));
      setSubiendo((n) => n - 1);
    }
  };

  const buenos = p.textos.filter((t) => t.texto.trim() || t.imagenes?.length || t.audio);
  const sinSusImagenes = video && buenos.some((t) => (t.imagenes?.length ?? 0) !== partida);
  const aMedias = edicion && buenos.findIndex((t) => !t.texto.trim() || !t.imagenes?.length);
  const falta = !p.nombre.trim() ? "Ponle un nombre" : subiendo ? "Preparando los audios" : !p.prompt.includes("{texto}") ? "Al prompt le falta {texto}" : !buenos.length ? (edicion ? "Añade algún caso" : `Escribe algún ${uno}`) : typeof aMedias === "number" && aMedias >= 0 ? (buenos[aMedias].texto.trim() ? "Hay un caso sin imagen" : "Hay un caso sin instrucción") : p.muestra && !p.muestra.audio ? "Falta la voz que hay que clonar" : oir && buenos.some((t) => !t.audio) ? "Hay un caso sin audio" : oir && buenos.some((t) => !t.texto.trim()) ? "Falta lo que dice algún audio" : sinSusImagenes ? (partida > 1 ? "Faltan imágenes del principio o del final" : "Falta alguna imagen") : video && buenos.some((t) => !t.texto.trim()) ? "Hay un vídeo sin prompt" : video && img && (img.ancho % 64 || img.alto % 64) ? "El tamaño va de 64 en 64" : !documentos ? null : documentos.length < 2 ? "Hacen falta dos documentos" : documentos.some((d) => !d.trim()) ? "Hay un documento vacío" : buenos.some((t) => !t.buenos?.length) ? "Falta decir qué documento responde" : null;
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
      <div className="dialogo ancho sb-editor" role="dialog" aria-modal aria-label={copia ? "Duplicar la prueba" : prueba ? "Editar la prueba" : "Nueva prueba"}>
        <h3>{copia ? "Duplicar la prueba" : prueba ? "Editar la prueba" : `Nueva prueba de ${suTipo.toLowerCase()}`}</h3>
        <div className="sb-editor-cuerpo">
          <label className="campo">
            <span>Nombre</span>
            <CajaTexto valor={p.nombre} onValor={(nombre) => poner({ nombre })} autoFocus={!prueba || copia} maxLength={80} />
          </label>
          <label className="campo">
            <span>Descripción</span>
            <CajaTexto valor={p.descripcion} onValor={(descripcion) => poner({ descripcion })} placeholder="Para qué es (opcional)" maxLength={300} />
          </label>
          {!voz && <label className="campo">
            <span>{img || video ? "Para todos los prompts" : edicion ? "Para todas las instrucciones" : documentos ? "Para todas las preguntas" : "Prompt"}</span>
            <textarea rows={visual || documentos ? 2 : 4} value={p.prompt} onChange={(e) => poner({ prompt: e.target.value })} spellCheck={false} />
            <small>
              <code>{"{texto}"}</code> se cambia por {edicion ? "la instrucción de cada caso" : video ? "el prompt de cada vídeo" : `cada uno de los ${losTextos} de abajo`}. {visual ? "Alrededor se puede poner algo común, como un estilo." : documentos ? "Lo que cada modelo necesita delante lo pone K-Lab solo." : "Para preguntar los textos tal cual, deja solo {texto}."}
            </small>
          </label>}

          {voz && (
            <div className="sb-voz">
              <div className="campo">
                <span>Idioma</span>
                <span className="segmentos">
                  {[...IDIOMAS, ...(IDIOMAS.some((x) => x.id === p.idioma) ? [] : [{ nombre: p.idioma!, id: p.idioma }])].map((x) => (
                    <button key={x.nombre} type="button" aria-pressed={p.idioma === x.id} className={p.idioma === x.id ? "activo" : undefined} onClick={() => poner({ idioma: x.id })}>
                      {x.nombre}
                    </button>
                  ))}
                </span>
              </div>
              {!oir && (
                <div className="campo">
                  <span>Voz</span>
                  <span className="segmentos">
                    <button type="button" aria-pressed={!p.muestra} className={p.muestra ? undefined : "activo"} onClick={() => poner({ muestra: undefined })}>
                      La de cada modelo
                    </button>
                    <button type="button" aria-pressed={!!p.muestra} className={p.muestra ? "activo" : undefined} onClick={() => poner({ muestra: p.muestra ?? { audio: "", texto: "" } })}>
                      Clonar una
                    </button>
                  </span>
                </div>
              )}
              {!oir && semilla}
            </div>
          )}
          {p.muestra && (
            <div className="campo">
              <span>La voz que hay que clonar</span>
              <div className="sb-muestra">
                <AudioCaso muestra audio={p.muestra.audio || undefined} onAudio={(audio = "", texto) =>
                    // Lo escrito era de la voz de antes; si aún no había ninguna, es de esta.
                    setP((x) => (x.muestra ? { ...x, muestra: { audio, texto: texto || (x.muestra.audio && x.muestra.audio !== audio ? "" : x.muestra.texto) } } : x))
                  } />
                <textarea rows={2} aria-label="Lo que dice la muestra" placeholder="Lo que dice (opcional: algunos modelos clonan mejor si lo saben)" value={p.muestra.texto} onChange={(e) => setP((x) => (x.muestra ? { ...x, muestra: { ...x.muestra, texto: e.target.value } } : x))} />
              </div>
              {p.muestra.audio && <Transcribir key={p.muestra.audio} audio={p.muestra.audio} onTexto={(de, texto) => setP((x) => (x.muestra?.audio === de ? { ...x, muestra: { ...x.muestra, texto } } : x))} />}
              <small>De 3 a 30 segundos de una sola persona, sin música ni ruido. Entre 10 y 15 suele ser lo mejor.</small>
            </div>
          )}

          {video && (
            <div className="sb-video">
              <div className="campo">
                <span>Parte de</span>
                <span className="segmentos">
                  {PARTIDAS.map((x, n) => (
                    <button key={x.nombre} type="button" aria-pressed={partida === n} className={partida === n ? "activo" : undefined} onClick={() => partirDe(n)}>
                      {x.nombre}
                    </button>
                  ))}
                </span>
              </div>
              <label className="campo">
                <span>Duración</span>
                <CampoNumero valor={String(p.segundos ?? 5)} onValor={(v) => poner({ segundos: Math.round(Number(v)) })} min={1} max={15} unidad="s" />
              </label>
              {!img && semilla}
            </div>
          )}
          {img && (
            <div className="sb-tamano">
              <div className="campo">
                <span>Tamaño</span>
                <span className="segmentos">
                  {tamanos.map((t) => (
                    <button key={t.nombre} type="button" className={img.ancho === t.ancho && img.alto === t.alto ? "activo" : undefined} onClick={() => poner({ imagen: { ancho: t.ancho, alto: t.alto } })}>
                      {t.nombre}
                    </button>
                  ))}
                </span>
              </div>
              {(["ancho", "alto"] as const).map((k) => (
                <label key={k} className="campo">
                  <span>{k === "ancho" ? "Ancho" : "Alto"}</span>
                  <CampoNumero valor={String(img[k])} onValor={(v) => poner({ imagen: { ...img, [k]: Math.round(Number(v)) } })} min={256} max={video ? 1920 : 2048} unidad="px" />
                </label>
              ))}
              {semilla}
            </div>
          )}

          {edicion && <div className="sb-semilla">{semilla}</div>}

          {documentos && <EditorDocumentos documentos={documentos} textos={p.textos} onCambio={(d, t) => poner({ documentos: d, textos: t })} />}

          <div className="sb-textos-cabeza">
            <h4>{plural(buenos.length, uno, losTextos)}</h4>
            {oir && (
              <Boton icono={AudioLines} tipo="fantasma" pequeno disabled={subiendo > 0} onClick={() => losAudios.current?.click()}>
                {subiendo ? `Preparando ${plural(subiendo, "audio", "audios")}` : "Elegir varios"}
              </Boton>
            )}
            <input ref={losAudios} type="file" accept="audio/*,video/*" multiple hidden onChange={(e) => (anadirAudios([...(e.target.files ?? [])]), (e.target.value = ""))} />
            {!edicion && !partida && !oir && (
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
          {video && partida > 0 && <p className="tenue act-nota">El vídeo toma el tamaño de la imagen del principio, que se reduce a un megapíxel.</p>}
          {oir && <p className="tenue act-nota">Cada caso es un audio y lo que dice, palabra por palabra. También puedes escribir primero una frase y grabarte leyéndola.</p>}
          <ul className="sb-textos">
            {p.textos.map((t, i) => (
              <li key={claves[i]} className={oir ? "con-audio" : edicion || partida ? "con-imagenes" : visual || voz ? "sin-referencia" : undefined}>
                <span className="sb-numero">{i + 1}</span>
                {edicion && <ImagenesCaso imagenes={t.imagenes ?? []} onImagenes={(f) => imagenes(claves[i], f)} />}
                {partida > 0 && <ImagenesCaso imagenes={t.imagenes ?? []} onImagenes={(f) => imagenes(claves[i], f)} nombres={PARTIDAS[partida].imagenes} multiplo={64} />}
                {oir && <AudioCaso audio={t.audio} onAudio={(audio) => audioDe(claves[i], audio)} />}
                <textarea rows={edicion || partida ? 3 : 2} aria-label={`${i + 1}`} placeholder={oir ? "Lo que dice" : voz ? "Lo que tienen que leer" : documentos ? "¿…?" : edicion ? "Change the jacket to red, keep everything else unchanged" : video ? "A red fox wakes up, stretches and walks towards the camera. Birds singing, wind in the trees" : visual ? "A red fox sleeping in the snow, morning light" : "Texto"} value={t.texto} onChange={(e) => texto(i, { texto: e.target.value })} />
                {documentos && <Responden documentos={documentos} buenos={t.buenos ?? []} onBuenos={(b) => texto(i, { buenos: b })} />}
                {!visual && !documentos && (!voz || oir) && <textarea rows={2} aria-label={`Referencia del texto ${i + 1}`} placeholder={oir ? "Otra forma válida de escribirlo (opcional): 20 por veinte" : "Respuesta de referencia (opcional)"} value={t.referencia ?? ""} onChange={(e) => texto(i, { referencia: e.target.value })} />}
                <span className="sb-caso-botones">
                  {(edicion || partida > 0) && <Boton icono={CopyPlus} tipo="fantasma" pequeno title="Otro caso con la misma imagen" disabled={!t.imagenes?.length} onClick={() => anadir([{ texto: "", imagenes: t.imagenes }])} />}
                  <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar" onClick={() => quitar(i)} />
                </span>
              </li>
            ))}
          </ul>

          {!visual && !documentos && !voz && <details className="sb-ajustes">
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
        {copia && <p className="tenue act-nota">La original y sus resultados se quedan como están. La copia empieza sin resultados.</p>}
        {conResultados && <p className="tenue act-nota">{oir ? "Si cambias los audios o el idioma" : voz ? "Si cambias los textos, el idioma, la voz que se clona o la semilla" : edicion ? "Si cambias las imágenes, las instrucciones o la semilla" : documentos ? "Si cambias los documentos o las preguntas" : video ? "Si cambias los prompts, las imágenes, el tamaño, la duración o la semilla" : visual ? "Si cambias los prompts, el tamaño o la semilla" : "Si cambias el prompt, los textos o los ajustes"}, los resultados de antes se guardan aparte. {oir ? "El nombre, la descripción y lo que dice cada audio" : documentos ? "El nombre, la descripción y qué documento responde" : voz ? "El nombre y la descripción" : "El nombre, la descripción y las referencias"} se pueden cambiar sin más.</p>}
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
