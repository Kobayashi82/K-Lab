import { Cpu, Fan, Gamepad2, Gauge, MemoryStick, Pause, Play, RotateCcw, Thermometer, Zap } from "lucide-react";
import * as api from "../api";
import type { Ficha, Gpu } from "../api";
import Actividad from "../componentes/Actividad";
import { GraficaApilada, MiniLinea, useHistoria } from "../componentes/Historia";
import { Avatar, Barra, Boton, Menu, OpcionMenu, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";
import { duracion, hora, memoria, porcentaje } from "../formato";
import { ir } from "../ruta";

const COLORES = ["#8b7cf6", "#ec6fa8", "#f59e5b", "#38bdf8", "#34d399", "#facc15", "#a78bfa", "#fb7185", "#22d3ee", "#f97316"];
const RESTO = "#3a4152";

/** Un color fijo para cada programa, el mismo en todas las barras. */
function colorDe(id: string): string {
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return COLORES[h % COLORES.length];
}

/** Una barra repartida por programa, con su leyenda. Lo que no es de ningún programa de K-Lab va en gris. */
function Reparto({ usada, total, programas, valor, unidad, resto }: { usada: number; total: number; programas: Ficha[]; valor: (p: Ficha) => number; unidad: string; resto: string }) {
  const con = programas.filter((p) => valor(p) > 0).sort((a, b) => valor(b) - valor(a));
  const suma = con.reduce((s, p) => s + valor(p), 0);
  const otros = Math.max(0, usada - suma);
  return (
    <div className="reparto">
      <div className="reparto-cifras">
        <strong>{memoria(usada)}</strong>
        <span>
          de {memoria(total)} de {unidad} · {porcentaje((usada / Math.max(1, total)) * 100)}
        </span>
      </div>
      <Barra valor={usada} total={total} alto={14} partes={[...con.map((p) => ({ valor: valor(p), color: colorDe(p.id), titulo: `${p.nombre}: ${memoria(valor(p))}` })), { valor: otros, color: RESTO, titulo: `${resto}: ${memoria(otros)}` }]} />
      <div className="leyenda">
        {con.map((p) => (
          <button key={p.id} type="button" onClick={() => ir({ pagina: "rendimiento" }, p.id)}>
            <i style={{ background: colorDe(p.id) }} /> {p.nombre} <b>{memoria(valor(p))}</b>
          </button>
        ))}
        <span>
          <i style={{ background: RESTO }} /> {resto} <b>{memoria(otros)}</b>
        </span>
        <span className="leyenda-libre">
          libre <b>{memoria(Math.max(0, total - usada))}</b>
        </span>
      </div>
    </div>
  );
}

function BotonPausa({ gpu }: { gpu: Gpu }) {
  const { hacer } = useKLab();
  if (gpu.bloqueo === "juego") {
    const exe = gpu.juego_exe;
    return exe ? (
      <Boton icono={Gamepad2} pequeno title={`Los turnos no se volverán a parar con ${exe}`} onClick={() => hacer("No se pudo cambiar", () => api.noEsJuego(exe), `${exe} ya no cuenta como juego`)}>
        No es un juego
      </Boton>
    ) : null;
  }
  if (gpu.bloqueo)
    return (
      <Boton icono={Play} tipo="primario" pequeno onClick={() => hacer("No se pudo reanudar", () => api.gpuPausa(false), "Turnos reanudados")}>
        Reanudar
      </Boton>
    );
  return (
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
  );
}

export default function Rendimiento() {
  const { foto, hacer } = useKLab();
  const historia = useHistoria();
  if (!foto) return null;
  const series = foto.programas.map((p) => ({ id: p.id, nombre: p.nombre, color: colorDe(p.id) }));
  const gpu = foto.gpu;
  const m = gpu?.medidor;
  const g = m?.gpu;
  const sis = foto.sistema;
  const marcha = foto.programas.filter((p) => p.ahora.encendido);
  const nombres = new Set(foto.programas.map((p) => p.nombre.toLowerCase()));
  const ajenos = (m?.grupos ?? []).filter((x) => !nombres.has(x.nombre.toLowerCase()) && (x.vram >= 50 || x.ram >= 500)).sort((a, b) => b.vram - a.vram || b.ram - a.ram);
  const turnos = gpu ? [...gpu.activos, ...gpu.avisando, ...gpu.cola] : [];
  // Un programa abierto ocupa algo de la gráfica aunque no tenga ningún modelo dentro, y los que se abren a mano no piden turno.
  const sinModelo = marcha.filter((p) => p.ahora.vram_mb >= 50 && !gpu?.cargados.some((c) => c.cliente === p.id || p.gpu.includes(c.recurso)));
  const usoOrden = [...marcha].sort((a, b) => b.ahora.vram_mb - a.ahora.vram_mb || b.ahora.memoria_mb - a.ahora.memoria_mb);

  return (
    <div className="pagina">
      <div className="columnas">
        <Panel titulo={g ? `Gráfica · ${g.nombre}` : "Gráfica"} className="ancho" accion={
            <span className="panel-acciones">
              <button type="button" className="enlace" onClick={() => ir({ pagina: "ajustes" })}>
                Ajustes
              </button>
              {gpu && <BotonPausa gpu={gpu} />}
            </span>
          }
        >
          {gpu?.bloqueo && (
            <div className="banda-aviso">
              {gpu.bloqueo === "juego" ? <Gamepad2 size={15} /> : <Pause size={15} />}
              {gpu.bloqueo === "juego" ? `Turnos en pausa por un juego${gpu.juego_exe ? `: ${gpu.juego_exe}` : ""}` : `Turnos en pausa${gpu.pausa_hasta ? ` hasta las ${hora(gpu.pausa_hasta)}` : ""}`}
            </div>
          )}
          {g ? (
            <>
              <Reparto usada={g.usada} total={g.total} programas={marcha} valor={(p) => p.ahora.vram_mb} unidad="VRAM" resto="Windows y otras apps" />
              <GraficaApilada puntos={historia} total={(p) => p.vram} capacidad={g.total} indice={0} series={series} resto="Windows y otras apps" colorResto={RESTO} />
              <div className="sensores">
                <div>
                  <Gauge size={15} /> <span>Uso</span> <strong>{g.uso_suave} %</strong>
                  <MiniLinea puntos={historia} valor={(p) => p.uso} max={100} />
                </div>
                <div>
                  <Thermometer size={15} /> <span>Temperatura</span> <strong>{g.temp} °C</strong>
                  <MiniLinea puntos={historia} valor={(p) => p.temp} />
                </div>
                <div>
                  <Zap size={15} /> <span>Consumo</span>{" "}
                  <strong>
                    {Math.round(g.w)} / {Math.round(g.w_max)} W
                  </strong>
                  <MiniLinea puntos={historia} valor={(p) => p.w} margen={40} />
                </div>
                <div>
                  <Cpu size={15} /> <span>Reloj</span> <strong>{g.reloj} MHz</strong>
                </div>
                <div>
                  <Fan size={15} /> <span>Ventilador</span> <strong>{g.ventilador} %</strong>
                </div>
                <div>
                  <MemoryStick size={15} /> <span>Memoria compartida</span> <strong>{memoria(g.compartida)}</strong>
                </div>
              </div>
            </>
          ) : (
            <Vacio icono={Cpu} titulo="Sin datos de la gráfica" texto={gpu ? "El controlador de NVIDIA no responde." : "Otro programa tiene el puerto 8095, el de los turnos: K-Lab espera a que quede libre."} />
          )}
        </Panel>

        <Panel titulo={`Memoria del sistema${sis.cpu_nombre ? ` · ${sis.cpu_nombre}` : ""}`} className="ancho">
          <Reparto usada={sis.ram_usada_mb} total={sis.ram_total_mb} programas={marcha} valor={(p) => p.ahora.memoria_mb} unidad="RAM" resto="Windows y otras apps" />
          <GraficaApilada puntos={historia} total={(p) => p.ram} capacidad={sis.ram_total_mb} indice={1} series={series} resto="Windows y otras apps" colorResto={RESTO} />
          <div className="sensores tres">
            <div>
              <Cpu size={15} /> <span>CPU</span> <strong>{porcentaje(sis.cpu_suave)}</strong>
              <MiniLinea puntos={historia} valor={(p) => p.cpu} max={100} />
            </div>
            <div>
              <MemoryStick size={15} /> <span>Archivo de paginación</span>{" "}
              <strong>
                {memoria(sis.swap_usada_mb)} / {memoria(sis.swap_total_mb)}
              </strong>
            </div>
            <div>
              <Gauge size={15} /> <span>Hilos</span> <strong>{sis.nucleos}</strong>
            </div>
          </div>
        </Panel>

        <Panel titulo="Uso por programa" className="ancho">
          {usoOrden.length === 0 ? (
            <Vacio icono={Gauge} titulo="Nada en marcha" />
          ) : (
            <table className="tabla-uso">
              <thead>
                <tr>
                  <th>Programa</th>
                  <th className="num">CPU</th>
                  <th className="num">RAM</th>
                  <th className="num">GPU</th>
                  <th className="num">VRAM</th>
                  <th className="barra-col">de la VRAM total</th>
                </tr>
              </thead>
              <tbody>
                {usoOrden.map((p) => (
                  <tr key={p.id} className="pulsable" onClick={() => ir({ pagina: "rendimiento" }, p.id)}>
                    <td>
                      <span className="celda-programa">
                        <Avatar p={p} /> {p.nombre}
                      </span>
                    </td>
                    <td className="num">{porcentaje(p.ahora.cpu, 1)}</td>
                    <td className="num">{memoria(p.ahora.memoria_mb)}</td>
                    <td className="num">{p.ahora.vram_mb ? porcentaje(p.ahora.gpu) : "—"}</td>
                    <td className="num">{p.ahora.vram_mb ? memoria(p.ahora.vram_mb) : "—"}</td>
                    <td className="barra-col">{g && p.ahora.vram_mb > 0 && <Barra valor={p.ahora.vram_mb} total={g.total} alto={5} color={colorDe(p.id)} />}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {ajenos.length > 0 && (
            <>
              <h4 className="subtitulo-panel">Fuera de K-Lab</h4>
              <table className="tabla-uso ajenos">
                <tbody>
                  {ajenos.map((x) => (
                    <tr key={x.nombre}>
                      <td>{x.nombre}</td>
                      <td className="num">{porcentaje(x.cpu, 1)}</td>
                      <td className="num">{memoria(x.ram)}</td>
                      <td className="num">{x.gpu ? porcentaje(x.gpu, 1) : "—"}</td>
                      <td className="num">{x.vram ? memoria(x.vram) : "—"}</td>
                      <td className="barra-col">{g && x.vram > 0 && <Barra valor={x.vram} total={g.total} alto={5} color={RESTO} />}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </Panel>

        {gpu && (
          <>
            <Panel titulo="Turnos">
              <div className="dato-linea">
                <span>Presupuesto para turnos</span>
                <strong>{memoria(gpu.presupuesto_mib)}</strong>
              </div>
              <div className="dato-linea">
                <span>En uso por turnos</span>
                <strong>{memoria(gpu.en_uso_mib)}</strong>
              </div>
              <div className="dato-linea">
                <span>Fuera de los turnos (Windows y otros)</span>
                <strong>{memoria(gpu.ajena_mib)}</strong>
              </div>
              {turnos.length ? (
                <div className="turnos">
                  {turnos.map((t) => (
                    <div key={t.id} className="turno">
                      <span className={`chip ${t.estado === "esperando" ? "chip-ambar" : "chip-verde"}`}>
                        {t.estado}
                        {t.posicion ? ` ${t.posicion}` : ""}
                      </span>
                      <strong>{t.cliente}</strong>
                      {t.necesita.map((r) => (
                        <code key={r} className="etiqueta">
                          {r}
                        </code>
                      ))}
                      {t.lleva != null && <span className="tenue">{duracion(t.lleva)}</span>}
                    </div>
                  ))}
                </div>
              ) : (
                <p className="tenue">Nadie tiene turno ni espera.</p>
              )}
            </Panel>

            <Panel titulo="Cargado en la gráfica">
              {gpu.cargados.length || sinModelo.length ? (
                <table className="mini-tabla">
                  <tbody>
                    {gpu.cargados.map((c) => (
                      <tr key={c.recurso + (c.cliente ?? "")}>
                        <td>
                          <code className="etiqueta">{c.recurso}</code>
                        </td>
                        <td className="tenue">{c.cliente ?? "compartido"}</td>
                        <td className="num">{memoria(c.mib)}</td>
                        <td className="num tenue">sin usar {duracion(c.sin_usar_s)}</td>
                      </tr>
                    ))}
                    {sinModelo.map((p) => (
                      <tr key={p.id}>
                        <td>{p.nombre}</td>
                        <td className="tenue">abierto, sin turno</td>
                        <td className="num">{memoria(p.ahora.vram_mb)}</td>
                        <td />
                      </tr>
                    ))}
                  </tbody>
                </table>
              ) : (
                <p className="tenue">No hay nada cargado.</p>
              )}
            </Panel>

            <Panel titulo="Lo que ocupa cada recurso" className="ancho">
              <table className="tabla-uso tabla-tamanos">
                <thead>
                  <tr>
                    <th>Recurso</th>
                    <th className="num">Cuenta</th>
                    <th className="num">Ahora</th>
                    <th>Últimas cargas</th>
                    <th />
                  </tr>
                </thead>
                <tbody>
                  {Object.entries(gpu.tamanos)
                    .sort((a, b) => b[1].mib - a[1].mib)
                    .map(([r, t]) => (
                      <tr key={r}>
                        <td>
                          <code className="etiqueta">{r}</code>
                        </td>
                        <td className="num">{memoria(t.mib)}</td>
                        <td className="num">{t.ahora ? memoria(t.ahora) : "—"}</td>
                        <td className="tenue">{t.picos?.length ? [...t.picos].reverse().map((x) => memoria(x)).join(" · ") : "sin medir: el de partida"}</td>
                        <td className="num">
                          {t.medido != null && (
                            <Boton icono={RotateCcw} pequeno tipo="fantasma" title="Olvidar lo medido: vuelve al de partida hasta medirlo otra vez" onClick={() => hacer("No se pudo olvidar", () => api.gpuOlvidar(r), `Se volverá a medir ${r}`)} />
                          )}
                        </td>
                      </tr>
                    ))}
                </tbody>
              </table>
            </Panel>

            <Panel titulo="Historial" className="ancho">
              {gpu.historial.length ? <Actividad historial={gpu.historial} columnas /> : <p className="tenue">Sin actividad.</p>}
            </Panel>
          </>
        )}
      </div>
    </div>
  );
}
