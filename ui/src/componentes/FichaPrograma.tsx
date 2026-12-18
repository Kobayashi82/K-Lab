import { AlertTriangle, Copy, Download, ExternalLink, FileCode2, FolderOpen, Play, StickyNote, X } from "lucide-react";
import { useEffect, useState } from "react";
import { enVentana, urlWeb, vramDe } from "../api";
import { categoria } from "../categorias";
import { estadoVisible, useKLab } from "../estado";
import { hace, memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Avatar, Boton, BotonMarcha, Confirmar, EstadoPill } from "./comunes";

function Dato({ titulo, children }: { titulo: string; children: React.ReactNode }) {
  return (
    <div className="dato">
      <span>{titulo}</span>
      <strong>{children}</strong>
    </div>
  );
}

export default function FichaPrograma({ id, ruta }: { id: string; ruta: Ruta }) {
  const { foto, enCurso, abrir, actualizar, arrancar, avisar } = useKLab();
  const [confirmar, setConfirmar] = useState(false);
  const cerrarFicha = () => ir(ruta, null);

  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && !confirmar && cerrarFicha();
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  });

  const p = foto?.programas.find((x) => x.id === id);
  if (!foto) return null;
  if (!p)
    return (
      <div className="velo-ficha" onMouseDown={cerrarFicha}>
        <aside className="ficha" onMouseDown={(e) => e.stopPropagation()}>
          <p className="tenue">No hay ningún programa «{id}».</p>
        </aside>
      </div>
    );

  const a = p.ahora;
  const vram = vramDe(p, foto.gpu);
  const e = estadoVisible(p, enCurso[p.id]);
  const meta = categoria(p.categoria);
  const cargados = foto.gpu?.cargados.filter((c) => p.gpu.includes(c.recurso)) ?? [];
  const turnos = [...(foto.gpu?.activos ?? []), ...(foto.gpu?.cola ?? [])].filter((t) => t.necesita.some((n) => p.gpu.includes(n)));
  const copiar = (t: string) => navigator.clipboard?.writeText(t).then(() => avisar("info", "Copiado", t));

  return (
    <div className="velo-ficha" onMouseDown={cerrarFicha}>
      <aside className="ficha" onMouseDown={(ev) => ev.stopPropagation()} style={{ "--c": meta.color } as React.CSSProperties}>
        <header className="ficha-cabeza">
          <Avatar p={p} grande />
          <div className="ficha-titulo">
            <h2>{p.nombre}</h2>
            <div className="ficha-sub">
              <button type="button" className="enlace" onClick={() => ir({ pagina: "categoria", categoria: p.categoria })}>
                {p.categoria}
              </button>
              <span>·</span>
              <span>{p.propio ? "Proyecto propio" : "De terceros"}</span>
            </div>
          </div>
          <button type="button" className="btn btn-fantasma btn-icono" onClick={cerrarFicha} title="Cerrar (Esc)">
            <X size={18} />
          </button>
        </header>

        {p.descripcion && <p className="ficha-desc">{p.descripcion}</p>}

        <div className="ficha-acciones">
          <BotonMarcha p={p} />
          {p.web && (
            <Boton icono={ExternalLink} onClick={() => abrir(p, "web")} disabled={!a.encendido} title={urlWeb(p.web)}>
              Web
            </Boton>
          )}
          <Boton icono={FolderOpen} onClick={() => abrir(p, "carpeta")} title={enVentana ? p.ruta : "Se abre en el PC"}>
            Carpeta
          </Boton>
          {p.actualizar && (
            <Boton icono={Download} tipo="fantasma" onClick={() => setConfirmar(true)}>
              Actualizar
            </Boton>
          )}
        </div>

        <div className="ficha-cuerpo">
          <section>
            <h4>Ahora</h4>
            <div className="datos-rejilla">
              <Dato titulo="Estado">
                <EstadoPill p={p} />
              </Dato>
              <Dato titulo="En marcha desde">{a.encendido ? hace(a.desde) : "—"}</Dato>
              <Dato titulo="CPU">{a.encendido ? porcentaje(a.cpu, 1) : "—"}</Dato>
              <Dato titulo="Memoria">{a.encendido && a.memoria_mb ? memoria(a.memoria_mb) : "—"}</Dato>
              <Dato titulo="VRAM">{vram ? memoria(vram) : "—"}</Dato>
              <Dato titulo="Procesos">{a.procesos.length || "—"}</Dato>
            </div>
          </section>

          {(p.estado.puertos.length > 0 || p.web) && (
            <section>
              <h4>Puertos</h4>
              <div className="puertos-lista">
                {p.estado.puertos.map((n) => {
                  const vivo = a.puertos.includes(n);
                  return (
                    <span key={n} className={vivo ? "puerto vivo" : "puerto"} title={vivo ? "Responde" : "No responde"}>
                      <span className="punto" />:{n}
                    </span>
                  );
                })}
                {p.web && <code className="tenue">{p.web}</code>}
              </div>
            </section>
          )}

          {a.procesos.length > 0 && (
            <section>
              <h4>Procesos</h4>
              <table className="mini-tabla">
                <tbody>
                  {a.procesos.map((x) => (
                    <tr key={x.pid}>
                      <td className="num">{x.pid}</td>
                      <td className="ruta" title={x.exe}>{x.exe}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}

          {p.gpu.length > 0 && (
            <section>
              <h4>Gráfica</h4>
              <div className="gpu-recursos">
                {p.gpu.map((r) => {
                  const c = cargados.find((x) => x.recurso === r);
                  const t = turnos.find((x) => x.necesita.includes(r));
                  return (
                    <div key={r} className="recurso">
                      <code>{r}</code>
                      <span className="tenue">{c ? `cargado · ${memoria(c.mib)}` : "sin cargar"}</span>
                      {t && <span className={`chip ${t.estado === "esperando" ? "chip-ambar" : "chip-verde"}`}>{t.estado === "esperando" ? `en cola (${t.posicion ?? "?"})` : `turno de ${t.cliente}`}</span>}
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {p.arrancar.length > 1 && (
            <section>
              <h4>Formas de arrancarlo</h4>
              <div className="variantes">
                {p.arrancar.map((v, i) => (
                  <button key={i} type="button" className="variante" disabled={e !== "apagado"} onClick={() => arrancar(p, i)}>
                    <Play size={14} />
                    <span>
                      <strong>{v.nombre ?? v.lanzador}</strong>
                      <small>{v.lanzador}</small>
                    </span>
                  </button>
                ))}
              </div>
            </section>
          )}

          {p.avisos.length > 0 && (
            <section>
              <h4>Avisos</h4>
              <ul className="lista-avisos">
                {p.avisos.map((x) => (
                  <li key={x}>
                    <AlertTriangle size={14} /> {x}
                  </li>
                ))}
              </ul>
            </section>
          )}

          {p.notas.length > 0 && (
            <section>
              <h4>Notas</h4>
              <ul className="lista-notas">
                {p.notas.map((x) => (
                  <li key={x}>
                    <StickyNote size={14} /> {x}
                  </li>
                ))}
              </ul>
            </section>
          )}

          <section>
            <h4>Dónde está</h4>
            <div className="ubicacion">
              <FolderOpen size={14} />
              <code title={p.ruta}>{p.ruta}</code>
              <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => copiar(p.ruta)} title="Copiar">
                <Copy size={13} />
              </button>
            </div>
            <div className="ubicacion">
              <FileCode2 size={14} />
              <code>{p.manifiesto}</code>
              <span className="tenue">manifiesto</span>
            </div>
          </section>
        </div>

        {confirmar && (
          <Confirmar
            titulo={`Actualizar ${p.nombre}`}
            texto={<>Se abrirá en el PC su actualizador (<code>{p.actualizar!.lanzador}</code>), en una ventana que dice qué baja y cuánto. {a.encendido && <strong>Está en marcha: ciérralo antes si el actualizador lo pide.</strong>}</>}
            aceptar="Actualizar"
            onCancelar={() => setConfirmar(false)}
            onAceptar={() => {
              setConfirmar(false);
              actualizar(p);
            }}
          />
        )}
      </aside>
    </div>
  );
}
