import { Check, Copy, FileCode2, Globe, Monitor, Network, Pencil, Power, RefreshCcw } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import AjustesGrafica from "../componentes/AjustesGrafica";
import Cuentas from "../componentes/Cuentas";
import CajaTexto from "../componentes/CajaTexto";
import { Interruptor, Boton, Panel } from "../componentes/comunes";
import { useKLab } from "../estado";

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

export default function Ajustes() {
  const { foto, hacer, avisar } = useKLab();
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => {
    api.autostart().then(setAuto, () => setAuto(null));
  }, []);
  if (!foto) return null;
  const copiar = (t: string) => navigator.clipboard?.writeText(t).then(() => avisar("info", "Copiado", t));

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
      </Panel>

      <Panel titulo="Cuentas">
        <p className="panel-texto">Cada clave se comprueba antes de guardarla y solo se manda a su web. Una vez puesta, no se vuelve a enseñar.</p>
        <Cuentas />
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

      <p className="pie-version">
        K-Lab {foto.version} · {foto.programas.length} programas · {api.enVentana ? "aplicación de escritorio" : `desde ${location.host}`}
      </p>
    </div>
  );
}
