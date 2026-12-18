import { Activity, AlertTriangle, CircleCheck, Cpu, Gauge, MemoryStick, MonitorCog, PauseCircle, Power, ShieldAlert } from "lucide-react";
import Actividad from "../componentes/Actividad";
import { Avatar, Barra, BotonMarcha, EstadoPill, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";
import { hace, memoria, porcentaje } from "../formato";
import { ir } from "../ruta";

function Indicador({ icono: Icono, titulo, valor, detalle, barra, onClick, color }: { icono: React.ComponentType<{ size?: number }>; titulo: string; valor: React.ReactNode; detalle?: React.ReactNode; barra?: React.ReactNode; onClick?: () => void; color?: string }) {
  return (
    <button type="button" className={onClick ? "indicador pulsable" : "indicador"} onClick={onClick} style={color ? ({ "--c": color } as React.CSSProperties) : undefined}>
      <div className="indicador-cabeza">
        <span className="indicador-icono">
          <Icono size={16} />
        </span>
        {titulo}
      </div>
      <div className="indicador-valor">{valor}</div>
      {barra}
      {detalle && <div className="indicador-detalle">{detalle}</div>}
    </button>
  );
}

export default function Resumen() {
  const { foto } = useKLab();
  if (!foto) return null;
  const marcha = foto.programas.filter((p) => p.ahora.encendido);
  const g = foto.gpu?.medidor?.gpu;
  const sis = foto.sistema;
  const entornoMal = foto.entorno.filter((c) => c.resultado === "Mal");
  const avisosProg = foto.programas.filter((p) => p.avisos.length);
  const turnos = [...(foto.gpu?.activos ?? []), ...(foto.gpu?.avisando ?? []), ...(foto.gpu?.cola ?? [])];

  return (
    <div className="pagina">
      <div className="indicadores">
        <Indicador icono={Power} titulo="En marcha" valor={<>{marcha.length}<small> de {foto.programas.length}</small></>} detalle={marcha.length ? marcha.map((p) => p.nombre).join(", ") : "Nada en marcha"} color="#34d399" />
        <Indicador icono={Cpu} titulo="CPU" valor={porcentaje(sis.cpu)} barra={<Barra valor={sis.cpu} total={100} />} detalle={`${sis.cpu_nombre || "CPU"} · ${sis.nucleos} hilos`} color="#38bdf8" />
        <Indicador icono={MemoryStick} titulo="RAM" valor={<>{memoria(sis.ram_usada_mb)}<small> / {memoria(sis.ram_total_mb)}</small></>} barra={<Barra valor={sis.ram_usada_mb} total={sis.ram_total_mb} />} detalle={`Archivo de paginación: ${memoria(sis.swap_usada_mb)}`} onClick={() => ir({ pagina: "grafica" })} color="#22d3ee" />
        <Indicador
          icono={Gauge}
          titulo="VRAM"
          valor={g ? <>{memoria(g.usada)}<small> / {memoria(g.total)}</small></> : "—"}
          barra={g && <Barra valor={g.usada} total={g.total} />}
          detalle={foto.gpu ? (foto.gpu.bloqueo ? <span className="ambar">Turnos en pausa</span> : `${foto.gpu.activos.length} turnos activos · ${foto.gpu.cola.length} en cola`) : "GPU Swap no responde"}
          onClick={() => ir({ pagina: "grafica" })}
          color="#8b7cf6"
        />
        <Indicador icono={MonitorCog} titulo="Gráfica" valor={g ? porcentaje(g.uso) : "—"} barra={g && <Barra valor={g.uso} total={100} />} detalle={g ? `${g.temp} °C · ${Math.round(g.w)} de ${Math.round(g.w_max)} W` : "—"} onClick={() => ir({ pagina: "grafica" })} color="#f59e5b" />
        <Indicador
          icono={entornoMal.length ? ShieldAlert : CircleCheck}
          titulo="Entorno"
          valor={entornoMal.length ? <span className="rojo">{entornoMal.length} mal</span> : "En orden"}
          detalle={`${foto.entorno.length} comprobaciones`}
          onClick={() => ir({ pagina: "entorno" })}
          color={entornoMal.length ? "#f87171" : "#34d399"}
        />
      </div>

      <div className="columnas">
        <Panel titulo="En marcha" className="ancho">
          {marcha.length === 0 ? (
            <Vacio icono={Power} titulo="Nada en marcha" texto="Arranca un programa desde su categoría." />
          ) : (
            <div className="lista-marcha">
              <div className="marcha cabeza">
                <span />
                <span>Programa</span>
                <span className="num">CPU</span>
                <span className="num">RAM</span>
                <span className="num">GPU</span>
                <span className="num">VRAM</span>
                <span />
              </div>
              {marcha.map((p) => (
                <div key={p.id} className="marcha" onClick={() => ir({ pagina: "resumen" }, p.id)} role="button" tabIndex={0} onKeyDown={(e) => e.key === "Enter" && ir({ pagina: "resumen" }, p.id)}>
                  <Avatar p={p} />
                  <div className="marcha-nombre">
                    <strong>
                      {p.nombre} <EstadoPill p={p} compacto />
                    </strong>
                    <small>
                      {p.categoria} · {hace(p.ahora.desde)}
                      {p.ahora.puertos.length ? ` · :${p.ahora.puertos.join(" :")}` : ""}
                    </small>
                  </div>
                  <span className="num">{porcentaje(p.ahora.cpu, 1)}</span>
                  <span className="num">{memoria(p.ahora.memoria_mb)}</span>
                  <span className={p.ahora.vram_mb ? "num" : "num tenue"}>{p.ahora.vram_mb ? porcentaje(p.ahora.gpu) : "—"}</span>
                  <span className={p.ahora.vram_mb ? "num" : "num tenue"}>{p.ahora.vram_mb ? memoria(p.ahora.vram_mb) : "—"}</span>
                  <div className="marcha-acciones" onClick={(e) => e.stopPropagation()}>
                    <BotonMarcha p={p} pequeno />
                  </div>
                </div>
              ))}
            </div>
          )}
        </Panel>

        <Panel
          titulo="Turnos de la gráfica"
          accion={
            <button type="button" className="enlace" onClick={() => ir({ pagina: "grafica" })}>
              Ver la gráfica
            </button>
          }
        >
          {!foto.gpu ? (
            <Vacio icono={Cpu} titulo="GPU Swap no responde" texto="Sin él, los programas cargan sin turno." />
          ) : foto.gpu.bloqueo ? (
            <Vacio icono={PauseCircle} titulo="En pausa" texto={foto.gpu.juego_exe ? `Juego abierto: ${foto.gpu.juego_exe}` : "Nadie puede cargar en la gráfica."} />
          ) : turnos.length === 0 ? (
            <Vacio icono={Gauge} titulo="Gráfica libre" texto="Nadie tiene turno ni espera." />
          ) : (
            <div className="turnos">
              {turnos.map((t) => (
                <div key={t.id} className="turno">
                  <span className={`chip ${t.estado === "esperando" ? "chip-ambar" : "chip-verde"}`}>{t.estado}</span>
                  <strong>{t.cliente}</strong>
                  {t.necesita.map((r) => (
                    <code key={r} className="etiqueta">
                      {r}
                    </code>
                  ))}
                </div>
              ))}
            </div>
          )}
        </Panel>

        <Panel titulo="Actividad de la gráfica">{foto.gpu?.historial.length ? <Actividad historial={foto.gpu.historial} max={7} /> : <Vacio icono={Activity} titulo="Sin actividad" />}</Panel>

        {(avisosProg.length > 0 || entornoMal.length > 0 || foto.errores.length > 0) && (
          <Panel titulo="Avisos" className="ancho">
            <ul className="lista-avisos">
              {foto.errores.map((x) => (
                <li key={x}>
                  <AlertTriangle size={14} /> {x}
                </li>
              ))}
              {entornoMal.map((c) => (
                <li key={c.que}>
                  <AlertTriangle size={14} />
                  <span>
                    <button type="button" className="enlace" onClick={() => ir({ pagina: "entorno" })}>
                      Entorno
                    </button>
                    : {c.que}: {c.detalle}
                  </span>
                </li>
              ))}
              {avisosProg.map((p) =>
                p.avisos.map((x) => (
                  <li key={p.id + x}>
                    <AlertTriangle size={14} />
                    <span>
                      <button type="button" className="enlace" onClick={() => ir({ pagina: "resumen" }, p.id)}>
                        {p.nombre}
                      </button>
                      : {x}
                    </span>
                  </li>
                )),
              )}
            </ul>
          </Panel>
        )}
      </div>
    </div>
  );
}
