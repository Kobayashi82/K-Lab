import { Check } from "lucide-react";
import { useState } from "react";
import type { Pasada, PruebaSandbox } from "../api";
import { memoria, plural } from "../formato";
import { Panel } from "./comunes";
import TablaModelos, { claveDe, dondeVa, type Columna } from "./TablaModelos";

const n1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const n2 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 2, minimumFractionDigits: 2 });
const n0 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 0 });
/** Los que se enseñan de cada modelo: con los que suele trabajar quien busca. */
const PRIMEROS = 3;

interface Props {
  datos: PruebaSandbox;
  pasadas: Pasada[];
  ocultos: string[];
  setOcultos: (f: (l: string[]) => string[]) => void;
  cambiar: () => void;
}

/** Los resultados de una prueba de embeddings: en qué puesto ha dejado cada modelo el documento que responde a cada pregunta. */
export default function ComparacionBusqueda({ datos, pasadas, ocultos, setOcultos, cambiar }: Props) {
  const [soloFallos, setSoloFallos] = useState(false);
  const prueba = pasadas[0].prueba;
  const documentos = prueba.documentos ?? [];
  // Los buenos, los de ahora: si se corrigió alguno, la nota cambia sin repetir nada.
  const textos = datos.huella === pasadas[0].huella ? datos.prueba.textos : prueba.textos;
  const total = textos.length;
  const buenos = textos.map((t) => new Set(t.buenos));
  /** El puesto del primer documento bueno, desde 1. */
  const puesto = (p: Pasada, i: number) => (p.respuestas[i]?.orden ?? []).findIndex(([d]) => buenos[i].has(d)) + 1;
  const entre = (n: number) => (p: Pasada) => textos.filter((_, i) => puesto(p, i) > 0 && puesto(p, i) <= n).length;
  const vistas = pasadas.filter((p) => !ocultos.includes(claveDe(p)));
  const fallada = (i: number) => vistas.some((p) => puesto(p, i) !== 1);
  const falladas = textos.filter((_, i) => fallada(i)).length;

  const columnas: Columna[] = [
    { titulo: "A la primera", ayuda: "Las preguntas en las que el documento bueno ha quedado el primero", de: entre(1), ver: (x) => `${x}/${total}`, mayor: true },
    { titulo: `Entre los ${PRIMEROS}`, ayuda: `Las preguntas en las que el bueno está entre los ${PRIMEROS} primeros`, de: entre(PRIMEROS), ver: (x) => `${x}/${total}`, mayor: true },
    { titulo: "1.ª en frío", ayuda: "Cargar el modelo y leer la primera pregunta", de: (p) => p.frio_s, ver: (x) => `${n1.format(x)} s` },
    { titulo: "Por pregunta", ayuda: "De media, ya cargado", de: (p) => p.caliente_s, ver: (x) => `${n0.format(x * 1000)} ms` },
    { titulo: "Documentos/s", ayuda: "Los que lee al preparar la búsqueda", de: (p) => p.tps, ver: (x) => n0.format(x), mayor: true },
    { titulo: "Vector", ayuda: "Los números que guarda de cada documento", de: (p) => p.dimensiones ?? 0, ver: (x) => (x ? n0.format(x) : "—"), sinMejor: true },
    { titulo: "VRAM", ayuda: "Lo más que ha ocupado", de: (p) => p.vram_mb, ver: (x) => (x ? memoria(x) : "—") },
    { titulo: "RAM", ayuda: "Lo más que ha ocupado", de: (p) => p.ram_mb, ver: (x) => (x ? memoria(x) : "—") },
  ];

  return (
    <>
      <Panel titulo="Modelos" className="sin-relleno">
        <TablaModelos pasadas={pasadas} columnas={columnas} ocultos={ocultos} setOcultos={setOcultos} cambiar={cambiar} />
      </Panel>
      {vistas.length > 0 && (
        <div className="filtros">
          <button type="button" aria-pressed={!soloFallos} className={soloFallos ? "filtro" : "filtro activo"} onClick={() => setSoloFallos(false)}>
            Todas las preguntas
          </button>
          <button type="button" aria-pressed={soloFallos} className={soloFallos ? "filtro activo" : "filtro"} disabled={!falladas} onClick={() => setSoloFallos(true)}>
            {falladas ? `Con algún fallo (${falladas})` : "Ningún fallo"}
          </button>
        </div>
      )}
      {textos.map((t, i) =>
        soloFallos && falladas && !fallada(i) ? null : (
          <section key={i} className="sb-texto">
            <header>
              <span className="sb-numero">{i + 1}</span>
              <p>{t.texto}</p>
            </header>
            {[...buenos[i]].map((d) => (
              <p key={d} className="sb-referencia">
                <small>Responde el documento {d + 1}</small>
                {documentos[d]}
              </p>
            ))}
            <div className="sb-respuestas">
              {vistas.map((p) => {
                const n = puesto(p, i);
                return (
                  <article key={p.id}>
                    <div className="sb-quien">
                      <strong>
                        {p.modelo.nombre}
                        {vistas.some((o) => o !== p && o.modelo.clave === p.modelo.clave) && ` (${dondeVa(p)})`}
                      </strong>
                      <span className={`chip ${n === 1 ? "chip-verde" : n && n <= PRIMEROS ? "chip-ambar" : "chip-rojo"}`}>{n === 1 ? "el primero" : n ? `el ${n}.º` : "no está"}</span>
                    </div>
                    <ol className="sb-orden">
                      {(p.respuestas[i]?.orden ?? []).slice(0, PRIMEROS).map(([d, s]) => (
                        <li key={d} className={buenos[i].has(d) ? "bueno" : undefined} title={documentos[d]}>
                          <span>{buenos[i].has(d) ? <Check size={13} /> : d + 1}</span>
                          <p>{documentos[d]}</p>
                          <small className="num">{n2.format(s)}</small>
                        </li>
                      ))}
                    </ol>
                  </article>
                );
              })}
            </div>
          </section>
        ),
      )}
      <p className="tenue act-nota">La búsqueda es entre {plural(documentos.length, "documento", "documentos")}. El número de cada uno es cuánto se parece a la pregunta según ese modelo: no se puede comparar de un modelo a otro.</p>
    </>
  );
}
