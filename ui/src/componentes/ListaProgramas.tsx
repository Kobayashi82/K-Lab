import { AlertTriangle, AppWindow, Download, ExternalLink, FolderOpen, MoreHorizontal } from "lucide-react";
import { useState } from "react";
import { urlWeb, type Ficha } from "../api";
import { useKLab } from "../estado";
import { hace, memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Avatar, BotonMarcha, Confirmar, EstadoPill, Menu, OpcionMenu } from "./comunes";

/** Los programas en filas, como una tabla: estado, recursos y acciones. Al pulsar una fila se abre su ficha. */
export default function ListaProgramas({ programas, ruta, conCategoria = false }: { programas: Ficha[]; ruta: Ruta; conCategoria?: boolean }) {
  return (
    <div className="tabla-programas">
      <div className="fila cabeza-tabla">
        <span />
        <span>Programa</span>
        <span className="num">Tiempo</span>
        <span>Estado</span>
        <span className="num">CPU</span>
        <span className="num">RAM</span>
        <span className="num">GPU</span>
        <span className="num">VRAM</span>
        <span />
      </div>
      {programas.map((p) => (
        <Fila key={p.id} p={p} ruta={ruta} conCategoria={conCategoria} />
      ))}
    </div>
  );
}

/** Sus puertos, como pastillas: en verde los que escuchan. */
export function Puertos({ p }: { p: Ficha }) {
  if (!p.estado.puertos.length) return null;
  return (
    <span className="puertos-pildoras">
      {p.estado.puertos.map((n) => {
        const vivo = p.ahora.puertos.includes(n);
        return (
          <span key={n} className={vivo ? "pildora-puerto vivo" : "pildora-puerto"} title={vivo ? `Puerto ${n}: escuchando` : `Puerto ${n}: cerrado`}>
            {n}
          </span>
        );
      })}
    </span>
  );
}

function Fila({ p, ruta, conCategoria }: { p: Ficha; ruta: Ruta; conCategoria: boolean }) {
  const { abrirWeb, abrirCarpeta, abrirPestana, actualizar } = useKLab();
  const [confirmar, setConfirmar] = useState(false);
  const a = p.ahora;
  const fuera = p.ruta.toLowerCase().includes("\\projectai\\");
  const web = urlWeb(p);
  const cifra = (v: string | null) => <span className={v ? "num" : "num tenue"}>{v ?? "—"}</span>;
  const abrirFicha = () => ir(ruta, p.id);

  return (
    <div className={a.encendido ? "fila programa encendido" : "fila programa"} onClick={abrirFicha} role="button" tabIndex={0} onKeyDown={(e) => e.key === "Enter" && abrirFicha()}>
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
        <small title={p.descripcion}>
          {conCategoria ? `${p.categoria} · ` : ""}
          {p.descripcion}
        </small>
      </div>
      {cifra(a.encendido && a.desde ? hace(a.desde) : null)}
      <div className="estado-col">
        <EstadoPill p={p} />
        <Puertos p={p} />
      </div>
      {cifra(a.encendido ? porcentaje(a.cpu, a.cpu < 10 ? 1 : 0) : null)}
      {cifra(a.encendido && a.memoria_mb ? memoria(a.memoria_mb) : null)}
      {cifra(a.encendido && a.vram_mb ? porcentaje(a.gpu) : null)}
      {cifra(a.vram_mb ? memoria(a.vram_mb) : null)}
      <div className="acciones" onClick={(e) => e.stopPropagation()}>
        <BotonMarcha p={p} pequeno />
        {p.web ? (
          <button type="button" className="btn btn-fantasma btn-icono btn-peq" title={web ? "Abrir en una pestaña de K-Lab" : "Su web no se ve desde fuera de casa"} onClick={() => abrirPestana(p)} disabled={!a.encendido || !web}>
            <AppWindow size={15} />
          </button>
        ) : (
          <span className="hueco-icono" />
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
              {p.carpetas.map((c, i) => (
                <OpcionMenu key={c.ruta + i} icono={FolderOpen} onClick={() => (cerrar(), abrirCarpeta(p, i))} detalle={c.ruta}>
                  {c.nombre}
                </OpcionMenu>
              ))}
              {p.actualizar && (
                <OpcionMenu icono={Download} onClick={() => (cerrar(), setConfirmar(true))} detalle={p.actualizar.lanzador}>
                  Actualizar…
                </OpcionMenu>
              )}
            </>
          )}
        </Menu>
      </div>

      {confirmar && (
        <div onClick={(e) => e.stopPropagation()}>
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
        </div>
      )}
    </div>
  );
}
