import { AlertTriangle, Boxes, Check, CheckCircle2, Download, ExternalLink, Info, Loader2, Sparkles, Square, Undo2, X, XCircle } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { EstadoModelos, Foto, ModeloAnterior, ModeloNuevo } from "../api";
import { useKLab } from "../estado";
import { bytes, hace, plural } from "../formato";
import { Confirmar } from "./comunes";

const pagina = (repo: string) => `https://huggingface.co/${repo}`;
const abrir = (url: string) => window.open(url, "_blank", "noopener");
const dia = (f: string) => (f ? new Date(f).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" }) : "");

/** Cuántos modelos tienen algo que hacer: bajarlo o decir si el nuevo funciona. */
export const modelosPendientes = (m: EstadoModelos) => m.nuevas.length;

/** Si hay algo de los modelos que enseñar. */
export const hayModelos = (m: EstadoModelos) => !!(m.nuevas.length || m.anteriores.length || m.sustitutos.length || m.fallos.length || Object.keys(m.trabajos).length);

interface Pendiente { titulo: string; texto: React.ReactNode; aceptar: string; peligro?: boolean; hacer: () => Promise<unknown> }

/** Los programas en marcha que hay que cerrar para cambiar un modelo. */
function NotaCerrar({ foto, usan }: { foto: Foto; usan: string[] }) {
  const l = foto.programas.filter((p) => usan.includes(p.id) && p.ahora.encendido).map((p) => p.nombre);
  if (!l.length) return null;
  return <strong> {l.length === 1 ? `${l[0]} está en marcha: se cierra` : `${l.join(" y ")} están en marcha: se cierran`} al hacer el cambio y se vuelve a arrancar.</strong>;
}

function Icono({ titulo, icono: I, onClick, disabled, clase = "" }: { titulo: string; icono: typeof X; onClick: () => void; disabled?: boolean; clase?: string }) {
  return (
    <button type="button" className={`btn btn-fantasma btn-icono btn-peq ${clase}`} onClick={onClick} disabled={disabled} title={titulo} aria-label={titulo}>
      <I size={15} />
    </button>
  );
}

/**
 * Una fila por modelo: los que han cambiado en su página, el que se está bajando, los de antes que se guardan hasta ver que
 * el nuevo funciona, los que tienen un sustituto (solo un aviso) y los que no se pueden comprobar.
 */
export default function FilasModelos({ m }: { m: EstadoModelos }) {
  const { foto, hacer, refrescar } = useKLab();
  const [pendiente, setPendiente] = useState<Pendiente | null>(null);
  if (!foto) return null;
  const orden = (titulo: string, f: () => Promise<unknown>) => hacer(titulo, f).then(refrescar);
  const enMarcha = (repo: string) => m.trabajos[repo]?.fin === null;

  const pedirActualizar = (n: ModeloNuevo) =>
    setPendiente({
      titulo: `Actualizar ${n.nombre}`,
      texto: (
        <>
          Se descargan {bytes(n.bytes)} ({plural(n.archivos, "archivo", "archivos")}). Es el mismo modelo, con los archivos que ha cambiado su autor. El de ahora se guarda hasta que digas que el nuevo funciona.
          <NotaCerrar foto={foto} usan={n.usan} />
          {n.avisos.length > 0 && (
            <span className="act-avisos">
              {n.avisos.map((a) => (
                <span key={a} className="act-aviso">
                  <AlertTriangle size={14} />
                  <span>{a}.</span>
                </span>
              ))}
            </span>
          )}
          {n.cambios.length > 0 && <span className="act-lista-nombres">{n.cambios.map((c) => `${dia(c.fecha)} · ${c.titulo}`).join("\n")}</span>}
        </>
      ),
      aceptar: `Descargar ${bytes(n.bytes)}`,
      hacer: () => api.modelosActualizar(n.repo),
    });
  const pedirConfirmar = (a: ModeloAnterior) =>
    setPendiente({
      titulo: `¿${a.nombre} funciona bien?`,
      texto: <>Se borra el de antes y se liberan {bytes(a.bytes)}. Después ya no se puede volver a él desde aquí.</>,
      aceptar: "Sí, borrar el de antes",
      hacer: () => api.modelosConfirmar(a.repo),
    });
  const pedirVolver = (a: ModeloAnterior) =>
    setPendiente({
      titulo: `Volver al ${a.nombre} de antes`,
      texto: (
        <>
          Se recupera el modelo como estaba hace {hace(a.cuando)} y se borra el nuevo. K-Lab no volverá a ofrecerlo hasta que su autor lo cambie otra vez.
          <NotaCerrar foto={foto} usan={a.usan} />
        </>
      ),
      aceptar: "Volver",
      hacer: () => api.modelosVolver(a.repo),
    });

  const fila = (clave: string, icono: React.ReactNode, nombre: string, texto: string, url: string | null, derecha?: React.ReactNode, detalle?: string) => (
    <li key={clave} className="nov-fila">
      <button type="button" className="nov-abrir" onClick={() => url && abrir(url)} title={detalle ?? texto}>
        {icono}
        <strong>{nombre}</strong>
        <span className="tenue" data-cortable>
          {texto}
        </span>
      </button>
      {derecha}
    </li>
  );

  return (
    <>
      {Object.entries(m.trabajos).map(([repo, t]) => {
        if (t.fin === null)
          return fila(`t|${repo}`, <Loader2 size={15} className="girar" />, t.nombre, t.paso, pagina(repo), <Icono titulo="Parar (lo bajado se guarda para seguir)" icono={Square} onClick={() => orden("No se pudo parar", () => api.actualizarParar(`modelo:${repo}`))} />);
        return fila(
          `t|${repo}`,
          t.bien ? <CheckCircle2 size={15} className="verde" /> : <XCircle size={15} className="rojo" />,
          t.nombre,
          t.bien ? t.mensaje : `No ha podido ser: ${t.mensaje}`,
          pagina(repo),
          <Icono titulo="Quitar de la lista" icono={X} onClick={() => orden("No se pudo quitar", () => api.actualizarVisto(`modelo:${repo}`))} />,
        );
      })}
      {m.nuevas
        .filter((n) => !enMarcha(n.repo))
        .map((n) =>
          fila(
            `n|${n.repo}`,
            <Boxes size={15} className="tenue-icono" />,
            n.nombre,
            n.a_mano ?? `modelo con archivos nuevos · ${bytes(n.bytes)}`,
            pagina(n.repo),
            <>
              <Icono titulo="No lo quiero: no avisar hasta que cambie otra vez" icono={X} onClick={() => orden("No se pudo quitar", () => api.modelosDescartar(n.repo))} />
              {!n.a_mano && <Icono titulo={`Actualizar ${n.nombre} (${bytes(n.bytes)})`} icono={Download} clase="nov-actualizar" onClick={() => pedirActualizar(n)} />}
            </>,
            [n.repo, `cambiado el ${dia(n.fecha)}`, n.a_mano].filter(Boolean).join("\n"),
          ),
        )}
      {m.anteriores
        .filter((a) => !enMarcha(a.repo))
        .map((a) =>
          fila(
            `a|${a.repo}`,
            <Info size={15} className="tenue-icono" />,
            a.nombre,
            `¿funciona? El de antes ocupa ${bytes(a.bytes)}`,
            pagina(a.repo),
            <>
              <Icono titulo="Va mal: volver al de antes" icono={Undo2} onClick={() => pedirVolver(a)} />
              <Icono titulo="Funciona: borrar el de antes" icono={Check} clase="nov-actualizar" onClick={() => pedirConfirmar(a)} />
            </>,
            `Actualizado hace ${hace(a.cuando)}. ${a.probado ? "K-Lab ha comprobado que carga y responde." : "K-Lab no sabe probarlo: úsalo y dilo aquí."}`,
          ),
        )}
      {m.sustitutos.map((s) =>
        fila(
          `s|${s.url}`,
          <Sparkles size={15} className="tenue-icono" />,
          s.de,
          `ha salido ${s.nuevo}`,
          s.url,
          <>
            <Icono titulo="No avisar más de este" icono={X} onClick={() => orden("No se pudo quitar", () => api.modelosDescartar(s.url))} />
            <Icono titulo="Ver en su página" icono={ExternalLink} onClick={() => abrir(s.url)} />
          </>,
          `${s.nuevo}${s.fecha ? ` · ${dia(s.fecha)}` : ""}\nParece que sustituye al que tienes. Es solo un aviso: K-Lab no lo baja.`,
        ),
      )}
      {m.fallos.map((f) => fila(`f|${f.repo}`, <AlertTriangle size={15} className="ambar" />, f.nombre, `no se puede comprobar desde hace ${hace(f.desde)}`, pagina(f.repo), undefined, f.motivo))}
      {pendiente && (
        <Confirmar
          titulo={pendiente.titulo}
          texto={pendiente.texto}
          aceptar={pendiente.aceptar}
          onCancelar={() => setPendiente(null)}
          onAceptar={() => {
            setPendiente(null);
            orden("No se pudo hacer", pendiente.hacer);
          }}
        />
      )}
    </>
  );
}
