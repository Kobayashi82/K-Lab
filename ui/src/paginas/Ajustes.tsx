import { Bell, Check, CircleAlert, Hourglass, Copy, Download, PowerOff, Unplug, FileCode2, FlaskConical, Globe, Monitor, Network, DatabaseBackup, Pencil, Power, RefreshCcw, ScrollText, Smartphone, Sparkles } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import AjustesGrafica from "../componentes/AjustesGrafica";
import Rato from "../componentes/Rato";
import Cuentas from "../componentes/Cuentas";
import CajaTexto from "../componentes/CajaTexto";
import Registros from "../componentes/Registro";
import { Interruptor, Boton, Panel } from "../componentes/comunes";
import { useKLab } from "../estado";
import { bytes, dia } from "../formato";
import { masNueva, versionApp } from "../movil";

function Linea({ icono: Icono, titulo, texto, children }: { icono: React.ComponentType<{ size?: number }>; titulo: string; texto: React.ReactNode; children?: React.ReactNode }) {
  return (
    <div className="ajuste">
      <span className="ajuste-icono">
        <Icono size={17} />
      </span>
      <div className="ajuste-texto">
        <strong>{titulo}</strong>
        <span>{texto}</span>
      </div>
      <div className="ajuste-control">{children}</div>
    </div>
  );
}

function Remota({ actual }: { actual: string }) {
  const { hacer, refrescar } = useKLab();
  const [editando, setEditando] = useState(false);
  const [url, setUrl] = useState(actual);
  if (!editando)
    return (
      <Boton icono={Pencil} pequeno tipo="fantasma" onClick={() => (setUrl(actual), setEditando(true))}>
        {actual ? "Cambiar" : "Poner"}
      </Boton>
    );
  return (
    <form
      className="url-editar"
      onSubmit={async (e) => {
        e.preventDefault();
        if (await hacer("No se pudo guardar", () => api.remota(url), url ? "Dirección guardada" : "Dirección quitada")) {
          setEditando(false);
          refrescar();
        }
      }}
    >
      <CajaTexto valor={url} onValor={setUrl} placeholder="https://klab.ejemplo.net" spellCheck={false} autoFocus />
      <button type="submit" className="btn btn-primario btn-icono btn-peq" title="Guardar">
        <Check size={14} />
      </button>
    </form>
  );
}

/** La app de Android, para descargarla desde el móvil. */
function AppAndroid() {
  const [app, setApp] = useState<Awaited<ReturnType<typeof api.appAndroid>>>(null);
  useEffect(() => {
    api.appAndroid().then(setApp, () => {});
  }, []);
  if (!app) return null;
  const alDia = versionApp !== null && !masNueva(app.version, versionApp);
  return (
    <Linea icono={Smartphone} titulo="App de Android" texto={alDia ? `Tienes la última, la ${versionApp}.` : `Versión ${app.version}, ${bytes(app.bytes)}. En casa entra directa; fuera, por KobaNet.`}>
      {!alDia && (
        <a className="btn" href="/app/K-Lab.apk" download="K-Lab.apk">
          <Download size={15} /> {versionApp ? "Actualizar" : "Descargar"}
        </a>
      )}
    </Linea>
  );
}

const NOTIFICACIONES = [
  { clave: "acaban", icono: Download, titulo: "Descargas y actualizaciones", texto: "Cuando acaba una, o si falla." },
  { clave: "nuevo", icono: Sparkles, titulo: "Lo que sale nuevo", texto: "Modelos nuevos y actualizaciones que hay, en una sola al día." },
  { clave: "sandbox", icono: FlaskConical, titulo: "Pruebas del Sandbox", texto: "Cuando termina una que ha durado un rato." },
  { clave: "arranque", icono: CircleAlert, titulo: "Programas que no arrancan", texto: "Si uno se cierra nada más abrirse, con lo último que dice su consola." },
  { clave: "turnos", icono: Hourglass, titulo: "Esperas de la gráfica", texto: "Cuando un programa lleva 3 minutos esperando su turno." },
] as const;

function Notificaciones() {
  const { hacer } = useKLab();
  const [n, setN] = useState<api.Notificaciones | null>(null);
  useEffect(() => {
    api.notificaciones().then(setN, () => {});
  }, []);
  return (
    <Panel titulo="Notificaciones de Windows">
      <p className="panel-texto">Salen en el PC cuando no tienes K-Lab delante. Con un juego abierto esperan a que lo cierres.</p>
      {NOTIFICACIONES.map((x) => (
        <Linea key={x.clave} icono={x.icono} titulo={x.titulo} texto={x.texto}>
          <Interruptor encendido={!!n?.[x.clave]} disabled={!n} onClick={() => n && hacer("No se pudo guardar", async () => setN(await api.notificaciones({ ...n, [x.clave]: !n[x.clave] })))} />
        </Linea>
      ))}
      <Linea icono={Bell} titulo="Probar" texto="Si no sale ninguna, mira si Windows tiene puesto «No molestar».">
        <Boton onClick={() => hacer("No se pudo enviar", api.notificacionProbar)}>Enviar una</Boton>
      </Linea>
    </Panel>
  );
}

/** Lo del propio K-Lab: su registro y la copia de sus datos. */
function DeKLab() {
  const [k, setK] = useState<Awaited<ReturnType<typeof api.klab>> | null>(null);
  const [ver, setVer] = useState(false);
  useEffect(() => {
    api.klab().then(setK, () => {});
  }, [ver]);
  return (
    <Panel titulo="K-Lab">
      <Linea icono={DatabaseBackup} titulo="Copia de sus datos" texto="Ajustes, orígenes de los modelos y pruebas del Sandbox. Una al día, y se guardan las 10 últimas. Si un archivo se daña, se recupera solo.">
        <span className="tenue">{k?.respaldo ? `Hecha ${dia(new Date(`${k.respaldo}T12:00`))}` : "Sin hacer"}</span>
      </Linea>
      <Linea icono={ScrollText} titulo="Registro" texto="Lo que falla por dentro: descargas, copias, la web, la interfaz.">
        <Boton onClick={() => setVer(!ver)} disabled={!k?.registros.length}>
          {ver ? "Ocultar" : "Ver"}
        </Boton>
      </Linea>
      {ver && k && <Registros p={{ id: "k-lab", registros: k.registros, trabajo: null }} />}
    </Panel>
  );
}

export default function Ajustes() {
  const { foto, hacer, copiar, refrescar } = useKLab();
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => {
    api.autostart().then(setAuto, () => setAuto(null));
  }, []);
  if (!foto) return null;
  const general = (c: Partial<api.SinUso>) => hacer("No se pudo cambiar", () => api.sinUso(c)).then(refrescar);

  return (
    <div className="pagina estrecha">
      <Panel titulo="General">
        <Linea icono={Power} titulo="Arrancar con Windows" texto="Se abre oculto, solo con el icono de la bandeja, y revisa el entorno al empezar.">
          <Interruptor
            encendido={!!auto}
            disabled={auto === null}
            onClick={async () => {
              const nuevo = !auto;
              if (await hacer("No se pudo cambiar el arranque con Windows", () => api.autostart(nuevo), nuevo ? "K-Lab arrancará con Windows" : "K-Lab ya no arrancará con Windows")) setAuto(nuevo);
            }}
          />
        </Linea>
      </Panel>

      <Notificaciones />

      <Panel titulo="Acceso">
        <p className="panel-texto">La misma interfaz y el mismo control desde cualquier equipo o móvil. En casa entra sin contraseña; desde fuera, por KobaNet, con su inicio de sesión.</p>
        {foto.direcciones.map((d) => {
          const fuera = d.nombre === "Desde fuera";
          return (
            <Linea key={d.url} icono={fuera ? Globe : d.nombre === "Este PC" ? Monitor : Network} titulo={d.nombre} texto={fuera ? "Por KobaNet, a través del VPS" : d.nombre === "Este PC" ? "Solo desde este PC" : "Desde los equipos de esa red"}>
              <div className="url">
                <code>{d.url}</code>
                <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => copiar(d.url)} title="Copiar">
                  <Copy size={13} />
                </button>
              </div>
            </Linea>
          );
        })}
        <Linea icono={Globe} titulo="Dirección desde fuera" texto={foto.direcciones.some((d) => d.nombre === "Desde fuera") ? "Se enseña arriba. Cámbiala si cambia en KobaNet." : "Su dirección en KobaNet, para tenerla a mano."}>
          <Remota actual={foto.direcciones.find((d) => d.nombre === "Desde fuera")?.url ?? ""} />
        </Linea>
        {!api.enVentana && <AppAndroid />}
      </Panel>

      <Panel titulo="Cuentas">
        <p className="panel-texto">Cada clave se comprueba antes de guardarla y solo se manda a su web. Una vez puesta, no se vuelve a enseñar.</p>
        <Cuentas />
      </Panel>

      <Panel titulo="Sin usar">
        <p className="panel-texto">Lo general. Cada programa y cada modelo puede tener el suyo en su ficha.</p>
        <Linea icono={Unplug} titulo="Descargar un modelo" texto="Los de lenguaje y los de voz, para dejar libre la gráfica o la RAM.">
          <Rato valor={foto.sin_uso.descargar_min} poner={(v) => general({ descargar_min: v ?? 0 })} titulo="Descargar un modelo" />
        </Linea>
        <Linea icono={PowerOff} titulo="Cerrar un motor" texto="Solo los que ha abierto K-Lab porque los pidió un programa. Lo que abres tú no se cierra.">
          <Rato valor={foto.sin_uso.cerrar_min} poner={(v) => general({ cerrar_min: v ?? 0 })} titulo="Cerrar un motor" />
        </Linea>
      </Panel>

      <Panel titulo="Turnos de la gráfica">
        <p className="panel-texto">Los programas piden turno para que sus modelos no se estorben en la VRAM.</p>
        <AjustesGrafica />
      </Panel>

      <Panel titulo="Programas">
        <Linea icono={FileCode2} titulo="Manifiestos" texto={<>Cada programa es un archivo <code>programas\&lt;id&gt;.toml</code>. Tras editarlos, recárgalos.</>}>
          <Boton icono={RefreshCcw} onClick={() => hacer("No se pudieron recargar", api.recargar, "Manifiestos recargados")}>
            Recargar
          </Boton>
        </Linea>
      </Panel>

      <DeKLab />

      <p className="pie-version">
        K-Lab {foto.version} · {foto.programas.length} programas · {api.enVentana ? "aplicación de escritorio" : `desde ${location.host}`}
      </p>
    </div>
  );
}
