import { Copy, FileCode2, FolderTree, Globe, Power, RefreshCcw } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import { Boton, Panel } from "../componentes/comunes";
import { useKLab } from "../estado";

function Interruptor({ encendido, onClick, disabled }: { encendido: boolean; onClick: () => void; disabled?: boolean }) {
  return <button type="button" role="switch" aria-checked={encendido} className={encendido ? "interruptor si" : "interruptor"} onClick={onClick} disabled={disabled} />;
}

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
        <Linea icono={Globe} titulo="Web en la red de casa" texto="La misma interfaz, con el mismo control, desde cualquier equipo o móvil de la red.">
          {foto.web_lan && (
            <div className="url">
              <code>{foto.web_lan}</code>
              <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={() => copiar(foto.web_lan!)} title="Copiar">
                <Copy size={13} />
              </button>
            </div>
          )}
        </Linea>
      </Panel>

      <Panel titulo="Programas">
        <Linea icono={FileCode2} titulo="Manifiestos" texto={<>Cada programa es un archivo <code>programas\&lt;id&gt;.toml</code>. Tras editarlos, recárgalos.</>}>
          <Boton icono={RefreshCcw} onClick={() => hacer("No se pudieron recargar", api.recargar, "Manifiestos recargados")}>
            Recargar
          </Boton>
        </Linea>
        <Linea icono={FolderTree} titulo="Carpetas" texto={<>Todo vive en <code>{foto.raiz}</code>; el programa, en <code>{foto.repo}</code>.</>} />
      </Panel>

      <p className="pie-version">
        K-Lab {foto.version} · {foto.programas.length} programas · {api.enVentana ? "ventana del PC" : `desde ${location.host}`}
      </p>
    </div>
  );
}
