import { AlertTriangle, ExternalLink, FolderOpen, MoreHorizontal, Download } from "lucide-react";
import { useState } from "react";
import { vramDe, type Ficha } from "../api";
import { useKLab } from "../estado";
import { hace, memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Avatar, BotonMarcha, Confirmar, EstadoPill, Menu, OpcionMenu } from "./comunes";

/** Los programas en filas, como una tabla: estado, nombre, puertos, recursos y acciones. Al pulsar una fila se abre su ficha. */
export default function ListaProgramas({ programas, ruta, conCategoria = false }: { programas: Ficha[]; ruta: Ruta; conCategoria?: boolean }) {
  const { foto } = useKLab();
  return (
    <div className="tabla-programas">
      <div className="fila cabeza-tabla">
        <span />
        <span>Programa</span>
        <span>Estado</span>
        <span className="num">CPU</span>
        <span className="num">Memoria</span>
        <span className="num">VRAM</span>
        <span>En marcha</span>
        <span />
      </div>
      {programas.map((p) => (
        <Fila key={p.id} p={p} ruta={ruta} vram={vramDe(p, foto?.gpu ?? null)} conCategoria={conCategoria} />
      ))}
    </div>
  );
}

function Fila({ p, ruta, vram, conCategoria }: { p: Ficha; ruta: Ruta; vram: number; conCategoria: boolean }) {
  const { abrir, actualizar } = useKLab();
  const [confirmar, setConfirmar] = useState(false);
  const a = p.ahora;
  const fuera = p.ruta.toLowerCase().includes("\\projectai\\");
  return (
    <div className={a.encendido ? "fila programa encendido" : "fila programa"} onClick={() => ir(ruta, p.id)} role="button" tabIndex={0} onKeyDown={(e) => e.key === "Enter" && ir(ruta, p.id)}>
      <Avatar p={p} />
      <div className="nombre">
        <div className="nombre-linea">
          <strong>{p.nombre}</strong>
          {p.propio && <span className="chip">propio</span>}
          {fuera && <span className="chip chip-ambar" title={p.ruta}>en ProjectAI</span>}
          {p.avisos.length > 0 && (
            <span className="chip chip-ambar" title={p.avisos.join("\n")}>
              <AlertTriangle size={11} /> {p.avisos.length}
            </span>
          )}
        </div>
        <small>{conCategoria ? `${p.categoria} · ` : ""}{p.descripcion}</small>
      </div>
      <div className="estado-col">
        <EstadoPill p={p} />
        {a.puertos.length > 0 && <small className="puertos">:{a.puertos.join(" :")}</small>}
      </div>
      <span className="num">{a.encendido ? porcentaje(a.cpu, a.cpu < 10 ? 1 : 0) : "—"}</span>
      <span className="num">{a.encendido && a.memoria_mb ? memoria(a.memoria_mb) : "—"}</span>
      <span className="num">{vram ? memoria(vram) : "—"}</span>
      <span className="tenue">{a.encendido ? hace(a.desde) : "—"}</span>
      <div className="acciones" onClick={(e) => e.stopPropagation()}>
        <BotonMarcha p={p} pequeno />
        {p.web && (
          <button type="button" className="btn btn-fantasma btn-icono btn-peq" title={`Abrir ${p.web}`} onClick={() => abrir(p, "web")} disabled={!a.encendido}>
            <ExternalLink size={15} />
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
              <OpcionMenu icono={FolderOpen} onClick={() => { cerrar(); abrir(p, "carpeta"); }} detalle={p.ruta}>
                Abrir la carpeta
              </OpcionMenu>
              {p.actualizar && (
                <OpcionMenu icono={Download} onClick={() => { cerrar(); setConfirmar(true); }} detalle={p.actualizar.lanzador}>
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
            texto={<>Se abrirá en el PC su actualizador (<code>{p.actualizar!.lanzador}</code>), en una ventana que dice qué baja y cuánto. {a.encendido && <strong>Está en marcha: ciérralo antes si el actualizador lo pide.</strong>}</>}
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
