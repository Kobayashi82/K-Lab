import { AlertTriangle, Boxes, Check, CheckCircle2, CircleHelp, Download, Info, Link2, Loader2, PauseCircle, Play, Sparkles, Square, Trash2, Undo2, X, XCircle } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { EstadoModelos, Foto, ModeloAnterior, ModeloNuevo } from "../api";
import { useKLab } from "../estado";
import { bytes, hace, plural } from "../formato";
import CajaTexto from "./CajaTexto";
import { Boton, Confirmar, Panel } from "./comunes";
import DescargarModelo from "./DescargarModelo";

const pagina = (repo: string) => `https://huggingface.co/${repo}`;
const abrir = (url: string) => window.open(url, "_blank", "noopener");
const dia = (f: string) => (f ? new Date(f).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" }) : "");

/** Cuántos modelos tienen algo que hacer: bajarlo o decir si el nuevo funciona. */
export const modelosPendientes = (m: EstadoModelos) => m.nuevas.length;

/** Si hay algo de los modelos que enseñar en las actualizaciones. Los que han salido nuevos van aparte. */
export const hayModelos = (m: EstadoModelos) => !!(m.nuevas.length || m.anteriores.length || m.fallos.length || m.perdidos.length || m.descargas.length || Object.keys(m.trabajos).length);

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

/** Preguntar de qué página salió un modelo. K-Lab comprueba que allí está ese mismo archivo. */
function DeQuePagina({ p, onCerrar }: { p: EstadoModelos["perdidos"][number]; onCerrar: () => void }) {
  const { hacer, refrescar } = useKLab();
  const [enlace, setEnlace] = useState("");
  const [mirando, setMirando] = useState(false);
  return (
    <div className="velo" onMouseDown={onCerrar}>
      <form
        className="dialogo"
        onMouseDown={(e) => e.stopPropagation()}
        onSubmit={async (e) => {
          e.preventDefault();
          setMirando(true);
          const bien = await hacer("No se pudo apuntar", () => api.modeloOrigen(p.ruta, enlace), `${p.nombre}, apuntado`);
          setMirando(false);
          if (bien) {
            await refrescar();
            onCerrar();
          }
        }}
      >
        <h3>¿De dónde salió {p.nombre}?</h3>
        <div className="dialogo-texto">
          K-Lab no lo ha encontrado en Hugging Face ni en Civitai. Pega el enlace de su página: si allí está este mismo archivo, se apunta y se avisará cuando cambie.
          <span className="act-lista-nombres">{p.ruta}</span>
        </div>
        <CajaTexto className="de-que-pagina" valor={enlace} onValor={setEnlace} placeholder="Enlace de Hugging Face o de Civitai" spellCheck={false} autoFocus />
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cancelar
          </Boton>
          <button type="submit" className="btn btn-primario" disabled={!enlace.trim() || mirando}>
            {mirando && <Loader2 size={15} className="girar" />} Comprobar
          </button>
        </div>
      </form>
    </div>
  );
}

/**
 * Una fila por modelo: los que han cambiado en su página, el que se está bajando, los de antes que se guardan hasta ver que
 * el nuevo funciona y los que no se pueden comprobar. Con `nuevos`, solo los que han salido y sustituyen a uno de los que hay: no
 * son actualizaciones, sino otro modelo.
 */
export default function FilasModelos({ m: todo, nuevos }: { m: EstadoModelos; nuevos?: boolean }) {
  const m: EstadoModelos = nuevos ? { ...todo, trabajos: {}, descargas: [], nuevas: [], anteriores: [], fallos: [], perdidos: [] } : { ...todo, sustitutos: [] };
  const { foto, hacer, refrescar } = useKLab();
  const [pendiente, setPendiente] = useState<Pendiente | null>(null);
  const [bajar, setBajar] = useState<string | null>(null);
  const [pregunta, setPregunta] = useState<EstadoModelos["perdidos"][number] | null>(null);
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
          return fila(`t|${repo}`, <Loader2 size={15} className="girar" />, t.nombre, t.paso, t.url, <Icono titulo="Parar (lo bajado se guarda para seguir)" icono={Square} onClick={() => orden("No se pudo parar", () => api.actualizarParar(`modelo:${repo}`))} />);
        return fila(
          `t|${repo}`,
          t.bien ? <CheckCircle2 size={15} className="verde" /> : <XCircle size={15} className="rojo" />,
          t.nombre,
          t.bien ? t.mensaje : `No ha podido ser: ${t.mensaje}`,
          t.url,
          <Icono titulo="Quitar de la lista" icono={X} onClick={() => orden("No se pudo quitar", () => api.actualizarVisto(`modelo:${repo}`))} />,
        );
      })}
      {m.descargas.map((d) =>
        fila(
          `d|${d.id}`,
          <PauseCircle size={15} className="ambar" />,
          d.nombre,
          `a medias · ${bytes(d.hecho)} de ${bytes(d.bytes)}`,
          d.url,
          <>
            <Icono
              titulo="Quitarla y borrar lo bajado"
              icono={Trash2}
              onClick={() =>
                setPendiente({ titulo: `Quitar la descarga de ${d.nombre}`, texto: `Se borran los ${bytes(d.hecho)} que ya se han bajado.`, aceptar: "Quitar", peligro: true, hacer: () => api.modeloQuitar(d.id) })
              }
            />
            <Icono titulo="Seguir descargando" icono={Play} clase="nov-actualizar" onClick={() => orden("No se pudo seguir", () => api.modeloSeguir(d.id))} />
          </>,
        ),
      )}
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
          s.nuevo.split("/").pop()!,
          `más nuevo que tu ${s.de}`,
          s.url,
          <>
            <Icono titulo="No avisar más de este" icono={X} onClick={() => orden("No se pudo quitar", () => api.modelosDescartar(s.url))} />
            <Icono titulo="Descargarlo (antes se ve cuánto ocupa)" icono={Download} clase="nov-actualizar" onClick={() => setBajar(s.url)} />
          </>,
          `${s.nuevo}${s.fecha ? ` · ${dia(s.fecha)}` : ""}\nParece que sustituye al que tienes. El tuyo no se toca. Pulsa para ver su página.`,
        ),
      )}
      {m.fallos.map((f) => fila(`f|${f.repo}`, <AlertTriangle size={15} className="ambar" />, f.nombre, `no se puede comprobar desde hace ${hace(f.desde)}`, pagina(f.repo), undefined, f.motivo))}
      {m.perdidos.map((p) =>
        fila(
          `p|${p.ruta}`,
          <CircleHelp size={15} className="tenue-icono" />,
          p.nombre,
          "no se sabe de dónde salió",
          null,
          <>
            <Icono titulo="No lo sé: no preguntar más" icono={X} onClick={() => orden("No se pudo quitar", () => api.modelosDescartar(`origen:${p.ruta}`))} />
            <Icono titulo="Decir de qué página salió" icono={Link2} clase="nov-actualizar" onClick={() => setPregunta(p)} />
          </>,
          `${p.ruta}\nSin saberlo, K-Lab no puede avisar si cambia.`,
        ),
      )}
      {bajar && <DescargarModelo enlace={bajar} onCerrar={() => setBajar(null)} />}
      {pregunta && <DeQuePagina p={pregunta} onCerrar={() => setPregunta(null)} />}
      {pendiente && (
        <Confirmar
          titulo={pendiente.titulo}
          texto={pendiente.texto}
          aceptar={pendiente.aceptar}
          peligro={pendiente.peligro}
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

/** Los modelos que han salido y parece que sustituyen a uno de los que hay. Nada, si no hay ninguno. */
export function ModelosNuevos({ m, className }: { m: EstadoModelos; className?: string }) {
  if (!m.sustitutos.length) return null;
  return (
    <Panel titulo="Modelos nuevos" className={className}>
      <p className="tenue act-nota">No los tienes: han salido después que los tuyos, que siguen funcionando igual.</p>
      <ul className="nov-lista">
        <FilasModelos m={m} nuevos />
      </ul>
    </Panel>
  );
}
