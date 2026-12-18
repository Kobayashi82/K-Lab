import { Activity, AlertTriangle, CircleCheck, Cpu, Gauge, MemoryStick, MonitorCog, PauseCircle, Power, RefreshCw, ShieldAlert } from "lucide-react";
import Actividad from "../componentes/Actividad";
import { Avatar, Barra, Panel, Vacio } from "../componentes/comunes";
import { conNovedades, PanelNovedades } from "../componentes/Actualizaciones";
import ListaProgramas from "../componentes/ListaProgramas";
import { useKLab } from "../estado";
import * as api from "../api";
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
  const { foto, hacer } = useKLab();
  if (!foto) return null;
  const marcha = foto.programas.filter((p) => p.ahora.encendido);
  const g = foto.gpu?.medidor?.gpu;
  const sis = foto.sistema;
  const entornoMal = foto.entorno.filter((c) => c.resultado === "Mal");
  const avisosProg = foto.programas.filter((p) => p.avisos.length);
  const mirando = foto.programas.some((p) => p.mirando);
  const ultima = Math.min(...foto.programas.map((p) => p.nuevo?.cuando ?? 0));
  const turnos = [...(foto.gpu?.activos ?? []), ...(foto.gpu?.avisando ?? []), ...(foto.gpu?.cola ?? [])];
  // Quien usa la gráfica de verdad (la VRAM medida), pida turno a GPU Swap o no (la web de ACE Step no lo pide).
  const usando = marcha.filter((p) => p.ahora.vram_mb >= 200).sort((a, b) => b.ahora.vram_mb - a.ahora.vram_mb);

  return (
    <div className="pagina">
      <div className="indicadores">
        <Indicador icono={Power} titulo="En marcha" valor={<>{marcha.length}<small> de {foto.programas.length}</small></>} detalle={marcha.length ? marcha.map((p) => p.nombre).join(", ") : "Nada en marcha"} color="#34d399" />
        <Indicador icono={Cpu} titulo="CPU" valor={porcentaje(sis.cpu)} barra={<Barra valor={sis.cpu} total={100} />} detalle={`${sis.cpu_nombre || "CPU"} · ${sis.nucleos} hilos`} color="#38bdf8" />
        <Indicador icono={MemoryStick} titulo="RAM" valor={<>{memoria(sis.ram_usada_mb)}<small> / {memoria(sis.ram_total_mb)}</small></>} barra={<Barra valor={sis.ram_usada_mb} total={sis.ram_total_mb} />} detalle={`Archivo de paginación: ${memoria(sis.swap_usada_mb)}`} onClick={() => ir({ pagina: "rendimiento" })} color="#22d3ee" />
        <Indicador
          icono={Gauge}
          titulo="VRAM"
          valor={g ? <>{memoria(g.usada)}<small> / {memoria(g.total)}</small></> : "—"}
          barra={g && <Barra valor={g.usada} total={g.total} />}
          detalle={foto.gpu ? (foto.gpu.bloqueo ? <span className="ambar">Turnos en pausa</span> : `${foto.gpu.activos.length} turnos activos · ${foto.gpu.cola.length} en cola`) : "GPU Swap no responde"}
          onClick={() => ir({ pagina: "rendimiento" })}
          color="#8b7cf6"
        />
        <Indicador icono={MonitorCog} titulo="Gráfica" valor={g ? porcentaje(g.uso) : "—"} barra={g && <Barra valor={g.uso} total={100} />} detalle={g ? `${g.temp} °C · ${Math.round(g.w)} de ${Math.round(g.w_max)} W` : "—"} onClick={() => ir({ pagina: "rendimiento" })} color="#f59e5b" />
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
        <Panel titulo="En marcha" className="ancho sin-relleno">
          {marcha.length === 0 ? <Vacio icono={Power} titulo="Nada en marcha" texto="Arranca un programa desde su categoría." /> : <ListaProgramas programas={marcha} ruta={{ pagina: "resumen" }} conCategoria />}
        </Panel>

        <Panel
          titulo="La gráfica ahora"
          accion={
            <button type="button" className="enlace" onClick={() => ir({ pagina: "rendimiento" })}>
              Ver más
            </button>
          }
        >
          {foto.gpu?.bloqueo && (
            <div className="banda-aviso">
              <PauseCircle size={15} /> Turnos en pausa{foto.gpu.juego_exe ? ` (juego abierto: ${foto.gpu.juego_exe})` : ""}
            </div>
          )}
          {usando.length === 0 && turnos.length === 0 ? (
            <Vacio icono={Gauge} titulo="Libre" texto="Ningún programa de K-Lab está usando la gráfica ni pide turno." />
          ) : (
            <div className="gpu-ahora">
              {usando.map((p) => (
                <button key={p.id} type="button" className="gpu-uso" onClick={() => ir({ pagina: "resumen" }, p.id)}>
                  <Avatar p={p} />
                  <span className="gpu-uso-nombre">
                    <strong>{p.nombre}</strong>
                    <Barra valor={p.ahora.vram_mb} total={g?.total ?? 12282} alto={5} />
                  </span>
                  <span className="num">
                    <strong>{memoria(p.ahora.vram_mb)}</strong>
                    <small>{porcentaje(p.ahora.gpu)} de uso</small>
                  </span>
                </button>
              ))}
              {turnos.length > 0 && (
                <div className="turnos">
                  {turnos.map((t) => (
                    <div key={t.id} className="turno">
                      <span className={`chip ${t.estado === "esperando" ? "chip-ambar" : "chip-verde"}`}>{t.estado === "esperando" ? "en cola" : "con turno"}</span>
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
            </div>
          )}
        </Panel>

        <Panel
          titulo="Actualizaciones"
          accion={
            <button
              type="button"
              className="btn btn-fantasma btn-icono btn-peq nov-mirar"
              disabled={mirando}
              onClick={() => hacer("No se pudo mirar", () => api.novedadesMirar())}
              title={mirando ? "Mirando…" : `Mirar ahora si hay versiones nuevas${ultima ? ` (mirado hace ${hace(ultima)})` : ""}`}
              aria-label="Mirar si hay versiones nuevas"
            >
              <RefreshCw size={15} className={mirando ? "girar" : undefined} />
            </button>
          }
        >
          {conNovedades(foto.programas) || foto.programas.some((p) => p.trabajo) ? (
            <PanelNovedades programas={foto.programas} abrirFicha={(id) => ir({ pagina: "resumen" }, id)} />
          ) : (
            <Vacio icono={CircleCheck} titulo="Todo al día" texto={ultima ? `Mirado hace ${hace(ultima)}` : "Aún no se ha mirado."} />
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
