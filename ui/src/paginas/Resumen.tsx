import { Activity, AlertTriangle, CircleCheck, Cpu, Gauge, MemoryStick, PauseCircle, Power, ShieldAlert, Thermometer } from "lucide-react";
import { vramDe } from "../api";
import { categoria } from "../categorias";
import { Avatar, Barra, BotonMarcha, EstadoPill, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";
import { hace, hora, memoria, porcentaje } from "../formato";
import { ir } from "../ruta";
import { textoEvento } from "./Grafica";

function Indicador({ icono: Icono, titulo, valor, detalle, barra, onClick, color }: { icono: React.ComponentType<{ size?: number }>; titulo: string; valor: React.ReactNode; detalle?: React.ReactNode; barra?: React.ReactNode; onClick?: () => void; color?: string }) {
  return (
    <button type="button" className="indicador" onClick={onClick} style={color ? ({ "--c": color } as React.CSSProperties) : undefined}>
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
  const m = foto.gpu?.medidor;
  const g = m?.gpu;
  const ram = m?.ram;
  const entornoMal = foto.entorno.filter((c) => c.resultado === "Mal");
  const avisosProg = foto.programas.filter((p) => p.avisos.length);
  const turnos = [...(foto.gpu?.activos ?? []), ...(foto.gpu?.avisando ?? []), ...(foto.gpu?.cola ?? [])];

  return (
    <div className="pagina">
      <div className="indicadores">
        <Indicador icono={Power} titulo="En marcha" valor={<>{marcha.length}<small> / {foto.programas.length}</small></>} detalle={marcha.length ? marcha.map((p) => p.nombre).join(", ") : "Nada en marcha"} color="#34d399" />
        <Indicador
          icono={Gauge}
          titulo="VRAM"
          valor={g ? <>{memoria(g.usada)}<small> / {memoria(g.total)}</small></> : "—"}
          barra={g && <Barra valor={g.usada} total={g.total} />}
          detalle={foto.gpu ? (foto.gpu.bloqueo ? <span className="ambar">Turnos en pausa ({foto.gpu.bloqueo})</span> : `${foto.gpu.activos.length} turnos activos · ${foto.gpu.cola.length} en cola`) : "GPU Swap no responde"}
          onClick={() => ir({ pagina: "grafica" })}
          color="#8b7cf6"
        />
        <Indicador icono={Thermometer} titulo="Gráfica" valor={g ? <>{g.uso}<small> %</small></> : "—"} detalle={g ? `${g.temp} °C · ${Math.round(g.w)} W de ${Math.round(g.w_max)} · ${g.reloj} MHz` : "—"} onClick={() => ir({ pagina: "grafica" })} color="#f59e5b" />
        <Indicador icono={MemoryStick} titulo="RAM" valor={ram ? <>{memoria(ram.usada)}<small> / {memoria(ram.total)}</small></> : "—"} barra={ram && <Barra valor={ram.usada} total={ram.total} />} detalle={ram ? `CPU ${porcentaje(ram.cpu)}` : "—"} color="#38bdf8" />
        <Indicador
          icono={entornoMal.length ? ShieldAlert : CircleCheck}
          titulo="Entorno"
          valor={entornoMal.length ? <span className="rojo">{entornoMal.length} sin cuadrar</span> : "En orden"}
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
              {marcha.map((p) => {
                const vram = vramDe(p, foto.gpu);
                return (
                  <div key={p.id} className="marcha" onClick={() => ir({ pagina: "resumen" }, p.id)} role="button" tabIndex={0}>
                    <Avatar p={p} />
                    <div className="marcha-nombre">
                      <strong>{p.nombre}</strong>
                      <small>
                        {p.categoria} · {hace(p.ahora.desde)}
                      </small>
                    </div>
                    <div className="marcha-datos">
                      <span>{porcentaje(p.ahora.cpu, 1)} CPU</span>
                      <span>{memoria(p.ahora.memoria_mb)}</span>
                      {vram > 0 && <span>{memoria(vram)} VRAM</span>}
                    </div>
                    <EstadoPill p={p} compacto />
                    <div onClick={(e) => e.stopPropagation()}>
                      <BotonMarcha p={p} pequeno />
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </Panel>

        <Panel titulo="Turnos de la gráfica" accion={<button type="button" className="enlace" onClick={() => ir({ pagina: "grafica" })}>Ver la gráfica</button>}>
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
                  <span className="tenue">{t.necesita.join(", ")}</span>
                </div>
              ))}
            </div>
          )}
        </Panel>

        <Panel titulo="Actividad de la gráfica">
          {foto.gpu?.historial.length ? (
            <ul className="actividad">
              {foto.gpu.historial.slice(0, 8).map((ev, i) => (
                <li key={i}>
                  <span className="tenue">{hora(ev.t)}</span>
                  <span>{textoEvento(ev)}</span>
                </li>
              ))}
            </ul>
          ) : (
            <Vacio icono={Activity} titulo="Sin actividad" />
          )}
        </Panel>

        {(avisosProg.length > 0 || entornoMal.length > 0 || foto.errores.length > 0) && (
          <Panel titulo="Avisos" className="ancho">
            <ul className="lista-avisos">
              {foto.errores.map((x) => (
                <li key={x}><AlertTriangle size={14} /> {x}</li>
              ))}
              {entornoMal.map((c) => (
                <li key={c.que}><AlertTriangle size={14} /> {c.que}: {c.detalle}</li>
              ))}
              {avisosProg.map((p) =>
                p.avisos.map((x) => (
                  <li key={p.id + x}>
                    <AlertTriangle size={14} /> <button type="button" className="enlace" onClick={() => ir({ pagina: "resumen" }, p.id)}>{p.nombre}</button>: {x}
                  </li>
                )),
              )}
            </ul>
          </Panel>
        )}

        <Panel titulo="Categorías" className="ancho">
          <div className="categorias-resumen">
            {foto.categorias.map((c) => {
              const de = foto.programas.filter((p) => p.categoria === c);
              const meta = categoria(c);
              const Icono = meta.icono;
              const n = de.filter((p) => p.ahora.encendido).length;
              return (
                <button key={c} type="button" className="cat-tarjeta" style={{ "--c": meta.color } as React.CSSProperties} onClick={() => ir({ pagina: "categoria", categoria: c })}>
                  <span className="cat-icono"><Icono size={18} /></span>
                  <strong>{c}</strong>
                  <small>{de.length ? `${de.length} ${de.length === 1 ? "programa" : "programas"} · ${n} en marcha` : "Vacía por ahora"}</small>
                </button>
              );
            })}
          </div>
        </Panel>
      </div>
    </div>
  );
}
