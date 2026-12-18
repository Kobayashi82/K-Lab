import { AlertTriangle, AppWindow, Copy, Download, ExternalLink, FileCode2, FolderOpen, ImagePlus, StickyNote, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import * as api from "../api";
import { enVentana, urlWeb } from "../api";
import { categoria } from "../categorias";
import { useKLab } from "../estado";
import { hace, memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Avatar, Boton, BotonMarcha, Confirmar, EstadoPill, FormasArranque, Menu, OpcionMenu, Procesos } from "./comunes";

function Dato({ titulo, children }: { titulo: string; children: React.ReactNode }) {
  return (
    <div className="dato">
      <span>{titulo}</span>
      <strong>{children}</strong>
    </div>
  );
}

/** Lee un archivo de imagen elegido como `data:` URL. */
function leerImagen(f: File): Promise<string> {
  return new Promise((ok, mal) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result));
    r.onerror = () => mal(r.error);
    r.readAsDataURL(f);
  });
}

export default function FichaPrograma({ id, ruta }: { id: string; ruta: Ruta }) {
  const { foto, abrirWeb, abrirCarpeta, abrirPestana, actualizar, avisar, hacer, imagenes } = useKLab();
  const [confirmar, setConfirmar] = useState(false);
  const archivo = useRef<HTMLInputElement>(null);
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
          <p className="tenue" style={{ padding: 20 }}>
            No hay ningún programa «{id}».
          </p>
        </aside>
      </div>
    );

  const a = p.ahora;
  const meta = categoria(p.categoria);
  const web = urlWeb(p);
  const cargados = foto.gpu?.cargados.filter((c) => p.gpu.includes(c.recurso)) ?? [];
  const turnos = [...(foto.gpu?.activos ?? []), ...(foto.gpu?.cola ?? [])].filter((t) => t.necesita.some((n) => p.gpu.includes(n)));
  const copiar = (t: string) => navigator.clipboard?.writeText(t).then(() => avisar("info", "Copiado", t));
  const ponerImagen = async (f: File | undefined) => {
    if (!f) return;
    if (f.size > 2 * 1024 * 1024) return avisar("mal", "La imagen pasa de 2 MB");
    const datos = await leerImagen(f);
    await hacer("No se pudo poner la imagen", () => api.ponerImagen(p.id, datos), "Imagen cambiada");
  };

  return (
    <div className="velo-ficha" onMouseDown={cerrarFicha}>
      <aside className="ficha" onMouseDown={(ev) => ev.stopPropagation()} style={{ "--c": meta.color } as React.CSSProperties}>
        <header className="ficha-cabeza">
          <Menu
            boton={(abrirMenu) => (
              <button type="button" className="avatar-boton" onClick={abrirMenu} title="Cambiar la imagen">
                <Avatar p={p} grande />
                <span className="avatar-editar">
                  <ImagePlus size={13} />
                </span>
              </button>
            )}
          >
            {(cerrar) => (
              <>
                <OpcionMenu icono={ImagePlus} onClick={() => (cerrar(), archivo.current?.click())} detalle="PNG, JPG, WebP, SVG, GIF o ICO; hasta 2 MB">
                  Elegir una imagen…
                </OpcionMenu>
                {imagenes[p.id] && (
                  <OpcionMenu icono={Trash2} onClick={() => (cerrar(), hacer("No se pudo quitar la imagen", () => api.ponerImagen(p.id, null), "Imagen quitada"))} detalle="Vuelve el icono de su carpeta o el de la categoría">
                    Quitar la elegida
                  </OpcionMenu>
                )}
              </>
            )}
          </Menu>
          <input ref={archivo} type="file" accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif,image/x-icon,.ico" hidden onChange={(e) => (ponerImagen(e.target.files?.[0]), (e.target.value = ""))} />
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
            <>
              <Boton icono={AppWindow} onClick={() => abrirPestana(p)} disabled={!a.encendido || !web} title={web ?? "Su web no se ve desde fuera de casa"}>
                Pestaña
              </Boton>
              <Boton icono={ExternalLink} onClick={() => abrirWeb(p)} disabled={!a.encendido || !web} title={web ?? ""}>
                Navegador
              </Boton>
            </>
          )}
          <Boton icono={FolderOpen} onClick={() => abrirCarpeta(p)} title={enVentana ? p.ruta : "Se abre en el PC"}>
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
              <Dato titulo="Procesos">{a.procesos.length || "—"}</Dato>
              <Dato titulo="CPU">{a.encendido ? porcentaje(a.cpu, 1) : "—"}</Dato>
              <Dato titulo="RAM">{a.encendido && a.memoria_mb ? memoria(a.memoria_mb) : "—"}</Dato>
              <Dato titulo="Gráfica">{a.vram_mb ? `${memoria(a.vram_mb)} · ${porcentaje(a.gpu)}` : "—"}</Dato>
            </div>
          </section>

          {p.arrancar.length > 1 && (
            <section>
              <h4>Forma de arrancar</h4>
              <FormasArranque p={p} />
            </section>
          )}

          {(p.estado.puertos.length > 0 || p.web) && (
            <section>
              <h4>Puertos y web</h4>
              <div className="puertos-lista">
                {p.estado.puertos.map((n) => {
                  const vivo = a.puertos.includes(n);
                  return (
                    <span key={n} className={vivo ? "puerto vivo" : "puerto"} title={vivo ? "Escuchando" : "Cerrado"}>
                      <span className="punto" />:{n}
                    </span>
                  );
                })}
                {p.web && <code className="tenue">{web ?? p.web}</code>}
              </div>
              {p.web_remota && <p className="nota-ficha">Desde fuera de casa: <code>{p.web_remota}</code></p>}
            </section>
          )}

          {a.procesos.length > 0 && (
            <section>
              <h4>Procesos</h4>
              <Procesos procesos={a.procesos} />
            </section>
          )}

          {p.carpetas.length > 0 && (
            <section>
              <h4>Carpetas</h4>
              <div className="carpetas">
                {p.carpetas.map((c, i) => (
                  <button key={c.ruta} type="button" className="carpeta" onClick={() => abrirCarpeta(p, i)} title={`Abrir ${c.ruta}`}>
                    <FolderOpen size={15} />
                    <span>
                      <strong>{c.nombre}</strong>
                      <small>{c.ruta}</small>
                    </span>
                  </button>
                ))}
              </div>
            </section>
          )}

          {p.gpu.length > 0 && (
            <section>
              <h4>Turnos de la gráfica (GPU Swap)</h4>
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
            texto={
              <>
                Se abrirá en el PC su actualizador (<code>{p.actualizar!.lanzador}</code>), en una ventana que dice qué baja y cuánto. {a.encendido && <strong>Está en marcha: ciérralo antes si el actualizador lo pide.</strong>}
              </>
            }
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
