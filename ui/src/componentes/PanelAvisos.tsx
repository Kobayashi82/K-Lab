import { AlertTriangle, CircleCheck, CircleX, HardDrive, Hourglass, PauseCircle, ShieldAlert, X, type LucideIcon } from "lucide-react";
import * as api from "../api";
import type { Foto } from "../api";
import { useKLab } from "../estado";
import { bytes, hace, plural } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Panel, Vacio } from "./comunes";

/** Los del propio K-Lab, por el principio de su tema. */
const DE_KLAB: Record<string, string> = { datos: "Se ha dañado un archivo de K-Lab", certificado: "El HTTPS de casa necesita atención", https: "No hay HTTPS de casa", web: "La web de K-Lab", respaldo: "La copia de los datos de K-Lab", ventana: "La ventana de K-Lab", error: "K-Lab ha tenido un error interno" };

interface Aviso { clave: string; icono: LucideIcon; grave?: boolean; titulo: string; texto: string; ruta?: Ruta; programa?: string; /** Para los que se pueden quitar sin arreglar nada. */ quitar?: () => Promise<unknown> }

/** Lo que pide que el usuario haga algo; primero, lo que no funciona. */
function avisosDe(foto: Foto): Aviso[] {
  const nombre = (id: string) => foto.programas.find((p) => p.id === id)?.nombre ?? id;
  const mal = foto.entorno.filter((c) => c.resultado === "Mal");
  const aqui: Ruta = { pagina: "resumen" };
  return [
    ...foto.avisos.map((a): Aviso => ({ clave: `klab:${a.tema}`, icono: AlertTriangle, titulo: DE_KLAB[a.tema.split(":")[0]] ?? "K-Lab", texto: a.texto, ruta: { pagina: "ajustes" }, quitar: () => api.avisoVisto(a.tema) })),
    ...foto.caidos.map((c): Aviso => ({ clave: `caido:${c.id}`, icono: CircleX, grave: true, titulo: `${nombre(c.id)} no ha arrancado`, texto: `Hace ${hace(c.cuando)}. ${c.texto}`, ruta: aqui, programa: c.id, quitar: () => api.caidoVisto(c.id) })),
    ...foto.errores.map((e): Aviso => ({ clave: e, icono: CircleX, grave: true, titulo: "Un manifiesto no se puede leer", texto: e.trim() })),
    ...(mal.length ? [{ clave: "entorno", icono: ShieldAlert, grave: true, titulo: plural(mal.length, "cosa del entorno no cuadra", "cosas del entorno no cuadran"), texto: mal.map((c) => c.que).join(", "), ruta: { pagina: "entorno" } } satisfies Aviso] : []),
    ...Object.entries(foto.modelos.trabajos).filter(([, t]) => t.fin !== null && !t.bien).map(([id, t]): Aviso => ({ clave: `trabajo:${id}`, icono: CircleX, grave: true, titulo: `${t.nombre}: no se ha podido`, texto: t.paso, ruta: { pagina: "descargas" } })),
    ...foto.esperas.map((e, i): Aviso => ({ clave: `espera:${i}`, icono: Hourglass, titulo: `${nombre(e.cliente)} lleva un rato esperando la gráfica`, texto: e.motivo, ruta: { pagina: "rendimiento" } })),
    ...(foto.disco.poco ? [{ clave: "disco", icono: HardDrive, titulo: `Quedan ${bytes(foto.disco.libre)} libres en ${foto.disco.unidad}`, texto: "Un modelo grande puede no caber. Mira cuáles no usas.", ruta: { pagina: "modelos" } } satisfies Aviso] : []),
    ...foto.modelos.descargas.map((d): Aviso => ({ clave: `baja:${d.id}`, icono: PauseCircle, titulo: `${d.nombre}, a medias`, texto: `${bytes(d.hecho)} de ${bytes(d.bytes)} bajados`, ruta: { pagina: "descargas" } })),
    ...foto.programas.flatMap((p) => p.avisos.map((x): Aviso => ({ clave: p.id + x, icono: AlertTriangle, titulo: p.nombre, texto: x, ruta: aqui, programa: p.id }))),
  ];
}

export default function PanelAvisos({ foto }: { foto: Foto }) {
  const { hacer, refrescar } = useKLab();
  const avisos = avisosDe(foto);
  return (
    <Panel titulo="Avisos">
      {avisos.length === 0 ? (
        <Vacio icono={CircleCheck} titulo="Todo en orden" texto="Nada necesita que hagas algo" />
      ) : (
        <ul className="avisos">
          {avisos.map(({ clave, icono: Icono, grave, titulo, texto, ruta, programa, quitar }) => {
            const dentro = (
              <>
                <Icono size={16} className={grave ? "rojo" : "ambar"} />
                <span>
                  <strong>{titulo}</strong>
                  <small>{texto}</small>
                </span>
              </>
            );
            return (
              <li key={clave}>
                {ruta ? (
                  <button type="button" className="aviso-fila" onClick={() => ir(ruta, programa)}>
                    {dentro}
                  </button>
                ) : (
                  <div className="aviso-fila">{dentro}</div>
                )}
                {quitar && (
                  <button type="button" className="btn btn-fantasma btn-icono btn-peq" title="Quitar el aviso" onClick={() => hacer("No se pudo quitar", quitar).then(refrescar)}>
                    <X size={14} />
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}
