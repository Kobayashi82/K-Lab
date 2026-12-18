import { AlertTriangle, AppWindow, ChevronDown, Download, ExternalLink, FolderOpen, Info, MoreHorizontal, PanelRight } from "lucide-react";
import { useState } from "react";
import { urlWeb, type Ficha } from "../api";
import { useKLab } from "../estado";
import { hace, memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Avatar, Boton, BotonMarcha, Confirmar, EstadoPill, FormasArranque, Menu, OpcionMenu, Procesos } from "./comunes";

/**
 * Los programas en filas, como una tabla: estado, recursos y acciones. Al pulsar una fila se despliega lo que se hace
 * a menudo (forma de arrancar, web, carpetas, procesos); la ficha completa se abre desde ahí.
 */
export default function ListaProgramas({ programas, ruta, conCategoria = false }: { programas: Ficha[]; ruta: Ruta; conCategoria?: boolean }) {
  const [abiertas, setAbiertas] = useState<Set<string>>(new Set());
  const alternar = (id: string) =>
    setAbiertas((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  return (
    <div className="tabla-programas">
      <div className="fila cabeza-tabla">
        <span />
        <span>Programa</span>
        <span>Estado</span>
        <span className="num">CPU</span>
        <span className="num">RAM</span>
        <span className="num">GPU</span>
        <span className="num">VRAM</span>
        <span />
      </div>
      {programas.map((p) => (
        <Fila key={p.id} p={p} ruta={ruta} conCategoria={conCategoria} abierta={abiertas.has(p.id)} alternar={() => alternar(p.id)} />
      ))}
    </div>
  );
}

function Fila({ p, ruta, conCategoria, abierta, alternar }: { p: Ficha; ruta: Ruta; conCategoria: boolean; abierta: boolean; alternar: () => void }) {
  const { abrirWeb, abrirCarpeta, abrirPestana, actualizar } = useKLab();
  const [confirmar, setConfirmar] = useState(false);
  const a = p.ahora;
  const fuera = p.ruta.toLowerCase().includes("\\projectai\\");
  const web = urlWeb(p);
  const cifra = (v: string | null) => <span className={v ? "num" : "num tenue"}>{v ?? "—"}</span>;

  return (
    <div className={`bloque-programa${abierta ? " abierta" : ""}${a.encendido ? " encendido" : ""}`}>
      <div className="fila programa" onClick={alternar} role="button" tabIndex={0} aria-expanded={abierta} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), alternar())}>
        <Avatar p={p} />
        <div className="nombre">
          <div className="nombre-linea">
            <strong>{p.nombre}</strong>
            {p.propio && <span className="chip">propio</span>}
            {fuera && (
              <span className="chip chip-ambar" title={p.ruta}>
                en ProjectAI
              </span>
            )}
            {p.avisos.length > 0 && (
              <span className="chip chip-ambar" title={p.avisos.join("\n")}>
                <AlertTriangle size={11} /> {p.avisos.length}
              </span>
            )}
          </div>
          <small>
            {conCategoria ? `${p.categoria} · ` : ""}
            {p.descripcion}
          </small>
        </div>
        <div className="estado-col">
          <EstadoPill p={p} />
          <small className="tenue">{a.encendido ? [a.puertos.length ? `:${a.puertos.join(" :")}` : null, hace(a.desde)].filter(Boolean).join(" · ") : p.arrancar.length > 1 ? `Arranca: ${p.arrancar[p.elegido]?.nombre ?? ""}` : ""}</small>
        </div>
        {cifra(a.encendido ? porcentaje(a.cpu, a.cpu < 10 ? 1 : 0) : null)}
        {cifra(a.encendido && a.memoria_mb ? memoria(a.memoria_mb) : null)}
        {cifra(a.encendido && (a.gpu >= 0.5 || a.vram_mb) ? porcentaje(a.gpu) : null)}
        {cifra(a.vram_mb ? memoria(a.vram_mb) : null)}
        <div className="acciones" onClick={(e) => e.stopPropagation()}>
          <BotonMarcha p={p} pequeno />
          {p.web && (
            <button type="button" className="btn btn-fantasma btn-icono btn-peq" title={web ? "Abrir en una pestaña de K-Lab" : "Su web no se ve desde fuera de casa"} onClick={() => abrirPestana(p)} disabled={!a.encendido || !web}>
              <AppWindow size={15} />
            </button>
          )}
          <Menu
            derecha
            boton={(abrirMenu) => (
              <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={abrirMenu} title="Más">
                <MoreHorizontal size={16} />
              </button>
            )}
          >
            {(cerrar) => (
              <>
                {p.web && (
                  <OpcionMenu icono={ExternalLink} onClick={() => (cerrar(), abrirWeb(p))} detalle={web ?? "no se ve desde fuera de casa"}>
                    Abrir en el navegador
                  </OpcionMenu>
                )}
                <OpcionMenu icono={FolderOpen} onClick={() => (cerrar(), abrirCarpeta(p))} detalle={p.ruta}>
                  Abrir la carpeta
                </OpcionMenu>
                {p.actualizar && (
                  <OpcionMenu icono={Download} onClick={() => (cerrar(), setConfirmar(true))} detalle={p.actualizar.lanzador}>
                    Actualizar…
                  </OpcionMenu>
                )}
                <OpcionMenu icono={PanelRight} onClick={() => (cerrar(), ir(ruta, p.id))}>
                  Ficha completa
                </OpcionMenu>
              </>
            )}
          </Menu>
          <button type="button" className={`btn btn-fantasma btn-icono btn-peq desplegar${abierta ? " girado" : ""}`} onClick={alternar} title={abierta ? "Plegar" : "Desplegar"}>
            <ChevronDown size={16} />
          </button>
        </div>
      </div>

      {abierta && <Detalle p={p} ruta={ruta} />}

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
    </div>
  );
}

/** Lo que se despliega bajo la fila. */
function Detalle({ p, ruta }: { p: Ficha; ruta: Ruta }) {
  const { abrirWeb, abrirCarpeta, abrirPestana } = useKLab();
  const a = p.ahora;
  const web = urlWeb(p);
  return (
    <div className="detalle-fila">
      {p.arrancar.length > 1 && (
        <section>
          <h4>Forma de arrancar</h4>
          <FormasArranque p={p} />
        </section>
      )}

      <section>
        <h4>Abrir</h4>
        <div className="botones-abrir">
          {p.web && (
            <>
              <Boton icono={AppWindow} pequeno onClick={() => abrirPestana(p)} disabled={!a.encendido || !web} title={web ?? "Su web no se ve desde fuera de casa"}>
                En una pestaña
              </Boton>
              <Boton icono={ExternalLink} pequeno onClick={() => abrirWeb(p)} disabled={!a.encendido || !web} title={web ?? ""}>
                En el navegador
              </Boton>
            </>
          )}
          <Boton icono={FolderOpen} pequeno onClick={() => abrirCarpeta(p)} title={p.ruta}>
            Carpeta
          </Boton>
          {p.carpetas.map((c, i) => (
            <Boton key={c.ruta} icono={FolderOpen} pequeno onClick={() => abrirCarpeta(p, i)} title={c.ruta}>
              {c.nombre}
            </Boton>
          ))}
        </div>
      </section>

      <section className="detalle-procesos">
        <h4>Procesos</h4>
        {a.procesos.length ? <Procesos procesos={a.procesos} /> : <p className="tenue">Ninguno en marcha.</p>}
      </section>

      <div className="detalle-pie">
        <button type="button" className="enlace" onClick={() => ir(ruta, p.id)}>
          <Info size={13} /> Ficha completa
        </button>
      </div>
    </div>
  );
}
