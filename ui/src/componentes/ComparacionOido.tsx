import { useMemo, useState } from "react";
import type { Pasada, PruebaSandbox } from "../api";
import { urlAudio } from "../audioPartida";
import { memoria, plural } from "../formato";
import { corregir, type Nota } from "../palabras";
import { Panel } from "./comunes";
import Sonido from "./Sonido";
import TablaModelos, { claveDe, nombreEntre, type Columna } from "./TablaModelos";

const n1 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const n0 = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 0 });

interface Props {
  datos: PruebaSandbox;
  pasadas: Pasada[];
  ocultos: string[];
  setOcultos: (f: (l: string[]) => string[]) => void;
  cambiar: () => void;
}

/** Lo que ha escrito un modelo, con lo que falla a la vista. */
function Escrito({ nota }: { nota: Nota }) {
  if (!nota.palabras.some((p) => p.oida)) return <p className="sb-oido tenue">No ha oído nada</p>;
  return (
    <p className="sb-oido">
      {nota.palabras.map((p, i) => (
        <span key={i}>
          {p.que === "bien" ? p.oida : p.que === "falta" ? <del title="Falta">{p.era}</del> : <mark title={p.que === "sobra" ? "Sobra" : `Era «${p.era}»`}>{p.oida}</mark>}{" "}
        </span>
      ))}
    </p>
  );
}

/** Los resultados de una prueba de oír: qué palabras ha fallado cada modelo. */
export default function ComparacionOido({ datos, pasadas, ocultos, setOcultos, cambiar }: Props) {
  const [soloFallos, setSoloFallos] = useState(false);
  const prueba = pasadas[0].prueba;
  // Lo que dicen los audios, como está ahora: si se corrigió, la nota cambia sin repetir nada.
  const textos = datos.huella === pasadas[0].huella ? datos.prueba.textos : prueba.textos;
  const notas = useMemo(() => new Map(pasadas.map((p) => [p.id, textos.map((t, i) => corregir(p.respuestas[i]?.error ? "" : (p.respuestas[i]?.texto ?? ""), t.texto, t.referencia))])), [pasadas, textos]);
  const suma = (p: Pasada, de: (n: Nota) => number) => notas.get(p.id)!.reduce((s, n) => s + de(n), 0);
  const vistas = pasadas.filter((p) => !ocultos.includes(claveDe(p)));
  const fallado = (i: number) => vistas.some((p) => notas.get(p.id)![i].fallos > 0);
  const fallados = textos.filter((_, i) => fallado(i)).length;
  const total = textos.length;

  const columnas: Columna[] = [
    { titulo: "Palabras falladas", ayuda: "De cada 100 palabras, las que cambia, se come o se inventa", de: (p) => (100 * suma(p, (n) => n.fallos)) / Math.max(1, suma(p, (n) => n.total)), ver: (x) => `${n1.format(x)} %`, vale0: true },
    { titulo: "Sin fallos", ayuda: "Los audios que ha escrito enteros bien", de: (p) => notas.get(p.id)!.filter((n) => !n.fallos).length, ver: (x) => `${x}/${total}`, mayor: true },
    { titulo: "Carga", ayuda: "Desde el disco hasta estar listo", de: (p) => p.carga_s, ver: (x) => `${n1.format(x)} s` },
    { titulo: "1.º en frío", ayuda: "Cargar y escribir el primer audio", de: (p) => p.frio_s, ver: (x) => `${n1.format(x)} s` },
    { titulo: "Velocidad", ayuda: "Cuántas veces más rápido que escucharlo", de: (p) => p.tps, ver: (x) => `${n0.format(x)}×`, mayor: true },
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
            Todos los audios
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
              <p>{t.texto}</p>
            </header>
            {t.referencia && (
              <p className="sb-referencia">
                <small>También vale</small>
                {t.referencia}
              </p>
            )}
            {prueba.textos[i].audio && <Sonido src={urlAudio(prueba.textos[i].audio!)} />}
            <div className="sb-respuestas">
              {vistas.map((p) => {
                const [r, n] = [p.respuestas[i], notas.get(p.id)![i]];
                return (
                  <article key={p.id}>
                    <div className="sb-quien">
                      <strong>{nombreEntre(p, vistas)}</strong>
                      <span className={`chip ${r?.error ? "chip-rojo" : !n.fallos ? "chip-verde" : n.fallos * 5 <= n.total ? "chip-ambar" : "chip-rojo"}`}>{r?.error ? "error" : n.fallos ? plural(n.fallos, "fallo", "fallos") : "bien"}</span>
                    </div>
                    {r?.error ? <div className="sb-salida rojo">{r.error}</div> : <Escrito nota={n} />}
                  </article>
                );
              })}
            </div>
          </section>
        ),
      )}
      <p className="tenue act-nota">No cuentan las mayúsculas ni la puntuación; las tildes, sí. Si un modelo acierta pero lo escribe de otra manera (20 por veinte), edita la prueba y añádela como otra forma válida: la nota cambia sin repetir nada.</p>
    </>
  );
}
