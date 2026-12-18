import { Cpu, Fan, Gauge, MemoryStick, Pause, Play, Thermometer, Zap } from "lucide-react";
import * as api from "../api";
import type { Evento, Gpu } from "../api";
import { Barra, Boton, Menu, OpcionMenu, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";
import { duracion, hora, memoria, porcentaje } from "../formato";

const EVENTOS: Record<string, string> = {
  juego: "Juego abierto",
  fin_juego: "Juego cerrado",
  pausa: "Pausa",
  fin_pausa: "Fin de la pausa",
  concedido: "Turno concedido",
  soltado: "Turno soltado",
  caducado: "Turno caducado",
  cancelado: "Turno cancelado",
  descarga: "Descargado",
  pedido: "Turno pedido",
  pide: "Pide turno",
  concede: "Turno concedido",
  terminado: "Turno terminado",
  espera: "Espera turno",
  avisa: "Pide que suelten la gráfica",
  suelta: "Suelta la gráfica",
  renueva: "Renueva el turno",
  caduca: "Turno caducado",
  cancela: "Turno cancelado",
  carga: "Carga un modelo",
  aviso: "Avisa para que suelte",
  avisando: "Avisando para que suelte",
  cancelando: "Cancelando el turno",
  denegado: "Turno denegado",
  arranque: "GPU Swap arranca",
  aviso_fallido: "No se pudo avisar",
  reanuda: "Reanudado",
};

export function textoEvento(e: Evento): string {
  const base = EVENTOS[e.evento] ?? e.evento.replace(/_/g, " ");
  const quien = [e.cliente, e.recurso].filter(Boolean).join(" · ");
  return [base, quien, e.motivo].filter(Boolean).join(" — ");
}

const COLORES = ["#8b7cf6", "#ec6fa8", "#f59e5b", "#38bdf8", "#34d399", "#facc15", "#a78bfa", "#fb7185"];

export default function Grafica() {
  const { foto, hacer } = useKLab();
  const gpu: Gpu | null | undefined = foto?.gpu;
  if (!foto) return null;
  if (!gpu)
    return (
      <div className="pagina">
        <Vacio icono={Cpu} titulo="GPU Swap no responde" texto="Arráncalo desde Mis Proyectos. Sin él no hay turnos ni medidas de la gráfica." />
      </div>
    );
  const m = gpu.medidor;
  const g = m?.gpu;
  const grupos = (m?.grupos ?? []).filter((x) => x.vram > 0 || x.ram > 200).sort((a, b) => b.vram - a.vram || b.ram - a.ram);
  const conVram = grupos.filter((x) => x.vram > 0);
  const turnos = [...gpu.activos, ...gpu.avisando, ...gpu.cola];
  const pausado = gpu.bloqueo;

  return (
    <div className="pagina">
      <div className="columnas">
        <Panel
          titulo={g?.nombre ?? "Gráfica"}
          className="ancho"
          accion={
            pausado ? (
              <Boton icono={Play} tipo="primario" pequeno onClick={() => hacer("No se pudo reanudar", () => api.gpuPausa(false), "Turnos reanudados")}>
                Reanudar
              </Boton>
            ) : (
              <Menu
                derecha
                boton={(abrir) => (
                  <Boton icono={Pause} pequeno onClick={abrir}>
                    Pausar turnos
                  </Boton>
                )}
              >
                {(cerrar) =>
                  [15, 30, 60, 0].map((min) => (
                    <OpcionMenu
                      key={min}
                      icono={Pause}
                      onClick={() => {
                        cerrar();
                        hacer("No se pudo pausar", () => api.gpuPausa(true, min || undefined), "Turnos en pausa");
                      }}
                    >
                      {min ? `${min} minutos` : "Hasta reanudar"}
                    </OpcionMenu>
                  ))
                }
              </Menu>
            )
          }
        >
          {pausado && (
            <div className="banda-aviso">
              <Pause size={15} /> En pausa ({pausado}){gpu.juego_exe ? ` por ${gpu.juego_exe}` : ""}
              {gpu.pausa_hasta ? ` hasta las ${hora(gpu.pausa_hasta)}` : ""}: nadie puede cargar en la gráfica.
            </div>
          )}
          {g ? (
            <>
              <div className="vram-grande">
                <div className="vram-cifras">
                  <strong>{memoria(g.usada)}</strong>
                  <span>de {memoria(g.total)} de VRAM</span>
                </div>
                <Barra
                  valor={g.usada}
                  total={g.total}
                  alto={14}
                  partes={[
                    ...conVram.map((x, i) => ({ valor: x.vram, color: COLORES[i % COLORES.length], titulo: `${x.nombre}: ${memoria(x.vram)}` })),
                    { valor: Math.max(0, g.usada - conVram.reduce((s, x) => s + x.vram, 0)), color: "#3a4152", titulo: "Otros" },
                  ]}
                />
                <div className="leyenda">
                  {conVram.map((x, i) => (
                    <span key={x.id}>
                      <i style={{ background: COLORES[i % COLORES.length] }} /> {x.nombre} <b>{memoria(x.vram)}</b>
                    </span>
                  ))}
                </div>
              </div>
              <div className="sensores">
                <div><Gauge size={15} /> <span>Uso</span> <strong>{g.uso} %</strong></div>
                <div><Thermometer size={15} /> <span>Temperatura</span> <strong>{g.temp} °C</strong></div>
                <div><Zap size={15} /> <span>Consumo</span> <strong>{Math.round(g.w)} / {Math.round(g.w_max)} W</strong></div>
                <div><Cpu size={15} /> <span>Reloj</span> <strong>{g.reloj} MHz</strong></div>
                <div><Fan size={15} /> <span>Ventilador</span> <strong>{g.ventilador} %</strong></div>
                <div><MemoryStick size={15} /> <span>Compartida</span> <strong>{memoria(g.compartida)}</strong></div>
              </div>
            </>
          ) : (
            <p className="tenue">Sin medidas todavía.</p>
          )}
        </Panel>

        <Panel titulo="Turnos">
          <div className="dato-linea">
            <span>Presupuesto</span>
            <strong>{memoria(gpu.presupuesto_mib)}</strong>
          </div>
          <div className="dato-linea">
            <span>En uso por turnos</span>
            <strong>{memoria(gpu.en_uso_mib)}</strong>
          </div>
          <div className="dato-linea">
            <span>Ajena (Windows y otros)</span>
            <strong>{memoria(gpu.ajena_mib)}</strong>
          </div>
          {turnos.length ? (
            <div className="turnos">
              {turnos.map((t) => (
                <div key={t.id} className="turno">
                  <span className={`chip ${t.estado === "esperando" ? "chip-ambar" : "chip-verde"}`}>{t.estado}{t.posicion ? ` ${t.posicion}` : ""}</span>
                  <strong>{t.cliente}</strong>
                  <span className="tenue">{t.necesita.join(", ")}</span>
                  {t.lleva != null && <span className="tenue">{duracion(t.lleva)}</span>}
                </div>
              ))}
            </div>
          ) : (
            <p className="tenue">Nadie tiene turno ni espera.</p>
          )}
        </Panel>

        <Panel titulo="Cargado en la gráfica">
          {gpu.cargados.length ? (
            <table className="mini-tabla">
              <tbody>
                {gpu.cargados.map((c) => (
                  <tr key={c.recurso + (c.cliente ?? "")}>
                    <td><code>{c.recurso}</code></td>
                    <td className="tenue">{c.cliente ?? "compartido"}</td>
                    <td className="num">{memoria(c.mib)}</td>
                    <td className="num tenue">sin usar {duracion(c.sin_usar_s)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <p className="tenue">Ningún modelo cargado.</p>
          )}
        </Panel>

        <Panel titulo="Uso por programa" className="ancho">
          <table className="tabla-uso">
            <thead>
              <tr>
                <th>Programa</th>
                <th className="num">VRAM</th>
                <th className="barra-col" />
                <th className="num">RAM</th>
                <th className="num">CPU</th>
              </tr>
            </thead>
            <tbody>
              {grupos.map((x) => (
                <tr key={x.id}>
                  <td>
                    {x.nombre} {x.recurso && <code className="tenue">{x.recurso}</code>}
                  </td>
                  <td className="num">{x.vram ? memoria(x.vram) : "—"}</td>
                  <td className="barra-col">{g && x.vram > 0 && <Barra valor={x.vram} total={g.total} alto={5} />}</td>
                  <td className="num">{memoria(x.ram)}</td>
                  <td className="num">{porcentaje(x.cpu, 1)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Panel>

        <Panel titulo="Historial" className="ancho">
          <ul className="actividad">
            {gpu.historial.map((ev, i) => (
              <li key={i}>
                <span className="tenue">{hora(ev.t)}</span>
                <span>{textoEvento(ev)}</span>
              </li>
            ))}
          </ul>
        </Panel>
      </div>
    </div>
  );
}
