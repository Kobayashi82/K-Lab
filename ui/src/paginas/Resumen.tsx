import { Activity, AlertTriangle, ArrowRight, CircleCheck, Gauge, PauseCircle, Power, RefreshCw } from "lucide-react";
import Actividad from "../componentes/Actividad";
import { Avatar, Barra, Panel, Vacio } from "../componentes/comunes";
import FilasModelos, { hayModelos, ModelosNuevos } from "../componentes/ActModelos";
import { conFallos, conNovedades, PanelNovedades } from "../componentes/Actualizaciones";
import ListaProgramas from "../componentes/ListaProgramas";
import { useKLab } from "../estado";
import * as api from "../api";
import { hace, memoria, porcentaje } from "../formato";
import { ir } from "../ruta";

export default function Resumen() {
  const { foto, hacer } = useKLab();
  if (!foto) return null;
  const marcha = foto.programas.filter((p) => p.ahora.encendido);
  const g = foto.gpu?.medidor?.gpu;
  const avisosProg = foto.programas.filter((p) => p.avisos.length);
  const mirando = foto.programas.some((p) => p.mirando) || foto.modelos.mirando;
  const conModelos = hayModelos(foto.modelos);
  const ultima = Math.min(...foto.programas.map((p) => p.nuevo?.cuando ?? 0));
  const turnos = [...(foto.gpu?.activos ?? []), ...(foto.gpu?.avisando ?? []), ...(foto.gpu?.cola ?? [])];
  // Quien usa la gráfica de verdad (la VRAM medida), pida turno o no (la web de ACE Step no lo pide).
  const usando = marcha.filter((p) => p.ahora.vram_mb >= 200).sort((a, b) => b.ahora.vram_mb - a.ahora.vram_mb);

  return (
    <div className="pagina">
      <div className="columnas">
        <Panel titulo="En marcha" className="ancho sin-relleno">
          {marcha.length === 0 ? <Vacio icono={Power} titulo="Nada en marcha" texto="Arranca un programa desde su categoría." /> : <ListaProgramas programas={marcha} ruta={{ pagina: "resumen" }} conCategoria />}
        </Panel>

        <Panel
          titulo="La gráfica ahora"
          accion={
            <button type="button" className="btn btn-fantasma btn-icono btn-peq nov-mirar" onClick={() => ir({ pagina: "rendimiento" })} title="Ver más en Rendimiento">
              <ArrowRight size={14} />
            </button>
          }
        >
          {foto.gpu?.bloqueo && (
            <div className="banda-aviso">
              <PauseCircle size={15} /> Turnos en pausa{foto.gpu.juego_exe ? ` (juego abierto: ${foto.gpu.juego_exe})` : ""}
            </div>
          )}
          {usando.length === 0 && turnos.length === 0 ? (
            <Vacio icono={Gauge} titulo="Libre" texto="Ningún programa usando la gráfica" />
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
              onClick={() => hacer("No se pudo comprobar", () => Promise.all([api.novedadesMirar(), api.modelosMirar()]))}
              title={mirando ? "Comprobando…" : `Comprobar ahora si hay versiones nuevas${ultima ? ` (comprobado hace ${hace(ultima)})` : ""}`}
              aria-label="Comprobar si hay versiones nuevas"
            >
              <RefreshCw size={15} className={mirando ? "girar" : undefined} />
            </button>
          }
        >
          {conNovedades(foto.programas) || conFallos(foto.programas) || foto.programas.some((p) => p.trabajo) || conModelos ? (
            <>
              <PanelNovedades programas={foto.programas} abrirFicha={(id) => ir({ pagina: "resumen" }, id)} />
              {conModelos && (
                <ul className="nov-lista">
                  <FilasModelos m={foto.modelos} />
                </ul>
              )}
            </>
          ) : (
            <Vacio icono={CircleCheck} titulo="Todo al día" texto={ultima ? `Comprobado hace ${hace(ultima)}` : "Aún no se ha comprobado."} />
          )}
        </Panel>

        <Panel titulo="Actividad de la gráfica">{foto.gpu?.historial.length ? <Actividad historial={foto.gpu.historial} max={7} /> : <Vacio icono={Activity} titulo="Sin actividad" />}</Panel>

        <ModelosNuevos m={foto.modelos} siempre />

        {(avisosProg.length > 0 || foto.errores.length > 0) && (
          <Panel titulo="Avisos" className="ancho">
            <ul className="lista-avisos">
              {foto.errores.map((x) => (
                <li key={x}>
                  <AlertTriangle size={14} /> {x}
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
