import { CheckCircle2, Loader2, LogOut, XCircle } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import type { EstadoLlm, Ficha, PeticionLlm } from "../api";
import { useKLab } from "../estado";
import { hace, hora } from "../formato";

const CADA = 2000;
const VISTAS = 12;

const seg = (s: number | null) => (s === null ? "—" : s < 0.1 ? "< 0,1 s" : s < 10 ? `${s.toLocaleString("es-ES", { maximumFractionDigits: 1 })} s` : `${Math.round(s)} s`);
const CARGA: Record<string, string> = { ready: "cargado", starting: "cargando", stopping: "descargando" };
const ESTADO: Record<PeticionLlm["estado"], string> = { turno: "espera la gráfica", motor: "cargando o pensando", responde: "respondiendo", bien: "", mal: "ha fallado", cortada: "cortada" };

/** Los tokens por segundo, desde la primera respuesta. */
function velocidad(p: PeticionLlm): string {
  if (!p.tokens || p.total_s === null || p.primera_s === null || p.total_s - p.primera_s < 0.2) return "—";
  return `${Math.round(p.tokens / (p.total_s - p.primera_s))} tok/s`;
}

function Estado({ p }: { p: PeticionLlm }) {
  if (p.estado === "bien") return <CheckCircle2 size={14} className="verde" />;
  if (p.estado === "mal" || p.estado === "cortada")
    return (
      <span title={p.estado === "mal" ? `Ha respondido con un error (${p.codigo ?? "?"})` : "Quien la pidió dejó de esperar, o el modelo se descargó a mitad"}>
        <XCircle size={14} className={p.estado === "mal" ? "rojo" : "tenue"} />
      </span>
    );
  return (
    <span title={ESTADO[p.estado]}>
      <Loader2 size={14} className="girar" />
    </span>
  );
}

/** Qué modelo hay cargado, quién lo pide y lo que tarda: de los de lenguaje o de los de voz. */
export default function Llm({ p }: { p: Ficha }) {
  const { hacer } = useKLab();
  const [d, setD] = useState<EstadoLlm | null>(null);
  const voz = !!p.voz;
  const cargar = useCallback(() => (voz ? api.voz(p.id) : api.llm()).then(setD, () => {}), [voz, p.id]);
  useEffect(() => {
    cargar();
    const t = setInterval(cargar, CADA);
    return () => clearInterval(t);
  }, [cargar]);
  if (!d) return null;
  return (
    <section>
      <h4>Modelos en uso</h4>
      {!d.escucha && (
        <p className="act-al-dia act-mal">
          K-Lab no tiene el puerto {d.puerto}: lo usa otro programa. Si es {p.nombre} abierto a mano, los modelos funcionan igual, pero aquí no se ve quién los pide.
        </p>
      )}
      {d.cargados.length ? (
        <ul className="llm-cargados">
          {d.cargados.map((m) => (
            <li key={m.modelo}>
              <span>
                <strong>{m.modelo}</strong>
                <small>{[CARGA[m.estado] ?? m.estado, m.fijo && "fijo: no se descarga solo", m.quien && `último: ${m.quien}, hace ${hace(m.cuando)}`].filter(Boolean).join(" · ")}</small>
              </span>
              {p.voz && !p.voz.recurso && <span className="tenue">en la CPU</span>}
                <button type="button" className="btn btn-fantasma btn-icono btn-peq" title={p.voz && !p.voz.recurso ? "Descargarlo de la memoria" : "Descargarlo de la gráfica"} aria-label={`Descargar ${m.modelo}`} onClick={() => hacer("No se pudo descargar", () => (voz ? api.vozDescargar(p.id) : api.llmDescargar(m.modelo))).then(cargar)}>
                  <LogOut size={14} />
                </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="tenue act-nota">{d.encendido ? "Ninguno cargado." : `${p.nombre} está cerrado: se abre solo cuando un programa ${voz ? "lo necesita" : "pide un modelo"}.`}</p>
      )}
      {d.peticiones.length > 0 && (
        <div className="llm-tabla">
          <table>
            <thead>
              <tr>
                <th>Hora</th>
                <th>Quién</th>
                <th title="Hasta que empieza a responder: la espera de la gráfica, la carga del modelo y lo que tarda en leer la petición">Primera respuesta</th>
                <th>Total</th>
                <th>{voz ? "Qué" : "Velocidad"}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {d.peticiones.slice(0, VISTAS).map((x) => (
                <tr key={x.id} title={[x.modelo, x.turno_s !== null && x.turno_s > 1 && `Esperó la gráfica ${seg(x.turno_s)}`].filter(Boolean).join("\n")}>
                  <td className="tenue">{hora(x.cuando)}</td>
                  <td>{x.quien}</td>
                  <td>{seg(x.primera_s)}</td>
                  <td>{seg(x.total_s)}</td>
                  <td>{voz ? x.modelo : velocidad(x)}</td>
                  <td>
                    <Estado p={x} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
