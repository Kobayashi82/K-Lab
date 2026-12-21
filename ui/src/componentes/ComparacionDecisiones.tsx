import { useMemo, useState } from "react";
import type { Pasada, PreguntaDecidir, PruebaSandbox } from "../api";
import { memoria, plural } from "../formato";
import { Panel } from "./comunes";
import { clavesDe, leer } from "./EditorPreguntas";
import TablaModelos, { claveDe, nombreEntre, type Columna } from "./TablaModelos";

const n1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const n2 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 2, minimumFractionDigits: 2 });
const n0 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 0 });
/** Lo que tiene que acertar lo que se deja decidir solo. */
const OBJETIVO = 0.95;
/** Desde aquí, una respuesta va «segura». */
const SEGURO = 0.9;

interface Props {
  datos: PruebaSandbox;
  pasadas: Pasada[];
  ocultos: string[];
  setOcultos: (f: (l: string[]) => string[]) => void;
  cambiar: () => void;
}

/** Una respuesta que se puede puntuar: si ha acertado y cuánto se fiaba (sin probabilidades, nada). */
interface Nota {
  bien: boolean;
  seguridad: number | null;
}

/** La seguridad con que ha elegido lo que ha elegido. */
const seguridadDe = (q: PreguntaDecidir, d?: { eleccion: string; probabilidades?: number[] }) => {
  const i = d ? clavesDe(q).indexOf(d.eleccion) : -1;
  return d?.probabilidades?.length && i >= 0 ? d.probabilidades[i] : null;
};

/** La parte de las respuestas que se puede dejar decidir sola, de la más segura a la menos, sin que fallen más del 5 %. Las
 *  que van igual de seguras entran juntas o no entra ninguna. */
function automatiza(notas: Nota[]): number | null {
  const l = notas.filter((n) => n.seguridad !== null).sort((a, b) => b.seguridad! - a.seguridad!);
  if (!l.length || l.length < notas.length) return null;
  let [bien, mejor] = [0, 0];
  for (let i = 0; i < l.length; i++) {
    bien += l[i].bien ? 1 : 0;
    const finDeGrupo = i === l.length - 1 || l[i + 1].seguridad! < l[i].seguridad!;
    if (finDeGrupo && bien / (i + 1) >= OBJETIVO) mejor = i + 1;
  }
  return mejor / l.length;
}

/** Los resultados de una prueba de decidir: qué ha respondido cada modelo a cada pregunta, y si se fía cuando debe. */
export default function ComparacionDecisiones({ datos, pasadas, ocultos, setOcultos, cambiar }: Props) {
  const [soloFallos, setSoloFallos] = useState(false);
  const prueba = pasadas[0].prueba;
  const preguntas = prueba.preguntas ?? [];
  // Las respuestas buenas, las de ahora: si se corrigió alguna, la nota cambia sin repetir nada.
  const textos = datos.huella === pasadas[0].huella ? datos.prueba.textos : prueba.textos;
  const buena = (i: number, q: number) => textos[i]?.correctas?.[q] || "";
  const puntuables = textos.reduce((s, _, i) => s + preguntas.filter((_, q) => buena(i, q)).length, 0);

  const notas = useMemo(
    () =>
      new Map(
        pasadas.map((p) => [
          p.id,
          textos.flatMap((_, i) =>
            preguntas.flatMap((q, k) => {
              const b = buena(i, k);
              if (!b) return [];
              const d = p.respuestas[i]?.error ? undefined : p.respuestas[i]?.decisiones?.[k];
              return [{ bien: d?.eleccion === b, seguridad: seguridadDe(q, d) }];
            }),
          ),
        ]),
      ),
    [pasadas, textos, preguntas],
  );
  const de = (p: Pasada) => notas.get(p.id)!;
  const conSeguridad = (p: Pasada) => de(p).length > 0 && de(p).every((n) => n.seguridad !== null);
  const vistas = pasadas.filter((p) => !ocultos.includes(claveDe(p)));
  const fallado = (i: number) => vistas.some((p) => preguntas.some((_, k) => buena(i, k) && (p.respuestas[i]?.error || p.respuestas[i]?.decisiones?.[k]?.eleccion !== buena(i, k))));
  const fallados = textos.filter((_, i) => fallado(i)).length;

  const columnas: Columna[] = [
    { titulo: "Aciertos", ayuda: "Las respuestas que coinciden con la buena", de: (p) => de(p).filter((n) => n.bien).length, ver: (x) => (puntuables ? `${x}/${puntuables} · ${n0.format((100 * x) / puntuables)} %` : "—"), mayor: true, vale0: true },
    { titulo: "Seguro y mal", ayuda: `Las que ha fallado diciendo que estaba seguro (${n0.format(SEGURO * 100)} % o más): las peores, porque nadie las revisaría`, de: (p) => (conSeguridad(p) ? de(p).filter((n) => !n.bien && n.seguridad! >= SEGURO).length : -1), ver: (x) => (x < 0 ? "—" : String(x)), vale0: true, falta: (x) => x < 0 },
    { titulo: "Se deja solo", ayuda: `La parte de las respuestas, de la más segura a la menos, que podría decidir solo acertando al menos el ${n0.format(OBJETIVO * 100)} %. Las demás irían a una persona`, de: (p) => automatiza(de(p)) ?? -1, ver: (x) => (x < 0 ? "—" : `${n0.format(x * 100)} %`), mayor: true, vale0: true, falta: (x) => x < 0 },
    { titulo: "Calibración", ayuda: "Lo lejos que queda lo seguro que dice estar de lo que acierta (error cuadrático medio): 0 es perfecto", de: (p) => (conSeguridad(p) ? de(p).reduce((s, n) => s + (n.seguridad! - (n.bien ? 1 : 0)) ** 2, 0) / de(p).length : -1), ver: (x) => (x < 0 ? "—" : n2.format(x)), vale0: true, falta: (x) => x < 0 },
    { titulo: "Por documento", ayuda: "Todas sus preguntas, de media, ya cargado", de: (p) => p.caliente_s, ver: (x) => (x >= 1 ? `${n1.format(x)} s` : `${n0.format(x * 1000)} ms`) },
    { titulo: "1.º en frío", ayuda: "Cargar el modelo y responder el primer documento", de: (p) => p.frio_s, ver: (x) => `${n1.format(x)} s` },
    { titulo: "VRAM", ayuda: "Lo más que ha ocupado", de: (p) => p.vram_mb, ver: (x) => (x ? memoria(x) : "—") },
    { titulo: "RAM", ayuda: "Lo más que ha ocupado", de: (p) => p.ram_mb, ver: (x) => (x ? memoria(x) : "—") },
  ];

  return (
    <>
      <Panel titulo="Modelos" className="sin-relleno">
        <TablaModelos pasadas={pasadas} columnas={columnas} ocultos={ocultos} setOcultos={setOcultos} cambiar={cambiar} />
      </Panel>
      {!puntuables && <p className="tenue act-nota">Ningún documento tiene sus respuestas buenas: edita la prueba y dilas, y la nota sale sin repetir nada.</p>}
      {vistas.length > 0 && puntuables > 0 && (
        <div className="filtros">
          <button type="button" aria-pressed={!soloFallos} className={soloFallos ? "filtro" : "filtro activo"} onClick={() => setSoloFallos(false)}>
            Todos los documentos
          </button>
          <button type="button" aria-pressed={soloFallos} className={soloFallos ? "filtro activo" : "filtro"} disabled={!fallados} onClick={() => setSoloFallos(true)}>
            {fallados ? `Con algún fallo (${fallados})` : "Ningún fallo"}
          </button>
        </div>
      )}
      {textos.map((t, i) =>
        soloFallos && fallados && !fallado(i) ? null : (
          <section key={i} className="sb-texto">
            <header>
              <span className="sb-numero">{i + 1}</span>
              <p className="sb-documento">{t.texto}</p>
            </header>
            <div className="sb-tabla sb-decisiones">
              <table className="tabla-uso">
                <thead>
                  <tr>
                    <th>Pregunta</th>
                    <th>Buena</th>
                    {vistas.map((p) => (
                      <th key={p.id}>{nombreEntre(p, vistas)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {preguntas.map((q, k) => {
                    const b = buena(i, k);
                    return (
                      <tr key={k}>
                        <td className="sb-decision-pregunta">{q.texto}</td>
                        <td>{b ? leer(q, b) : <span className="tenue">sin puntuar</span>}</td>
                        {vistas.map((p) => {
                          const r = p.respuestas[i];
                          if (r?.error)
                            return (
                              <td key={p.id} className="rojo" title={r.error}>
                                error
                              </td>
                            );
                          const d = r?.decisiones?.[k];
                          const s = seguridadDe(q, d);
                          const claves = clavesDe(q);
                          // En las de nivel, quedarse a uno es casi acertar.
                          const cerca = q.tipo === "nivel" && b && d?.eleccion && Math.abs(claves.indexOf(d.eleccion) - claves.indexOf(b)) === 1;
                          const clase = !b || !d?.eleccion ? "" : d.eleccion === b ? "verde" : cerca ? "ambar" : "rojo";
                          const detalle = d?.probabilidades?.length ? claves.map((c, j) => `${leer(q, c)}: ${n0.format((d.probabilidades![j] ?? 0) * 100)} %`).join("\n") : undefined;
                          return (
                            <td key={p.id} className={clase} title={detalle}>
                              {d?.eleccion ? leer(q, d.eleccion) : <span className="tenue">no ha respondido</span>}
                              {s !== null && <small className="sb-seguridad"> {n0.format(s * 100)} %</small>}
                            </td>
                          );
                        })}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </section>
        ),
      )}
      <p className="tenue act-nota">
        El porcentaje es lo seguro que dice estar de lo que ha elegido; al pasar por encima salen todas sus opciones. Los modelos de lenguaje responden con la forma obligada y no dicen cuánto se fían: no entran en «Seguro y mal», «Se deja solo» ni «Calibración». Con {plural(puntuables, "respuesta puntuable", "respuestas puntuables")}, una de más o de menos mueve mucho los porcentajes.
      </p>
    </>
  );
}
