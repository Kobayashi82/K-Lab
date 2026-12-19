import { CheckCircle2, Download, Globe, X, XCircle } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import { Boton, Panel, Vacio } from "../componentes/comunes";
import DescargarModelo from "../componentes/DescargarModelo";
import ListaDescargas from "../componentes/ListaDescargas";
import { useKLab } from "../estado";
import { elDia } from "../formato";

/** Todo lo que K-Lab está bajando, lo que se quedó a medias y lo último que acabó. */
export default function Descargas() {
  const { foto, hacer, refrescar } = useKLab();
  const [bajando, setBajando] = useState(false);
  if (!foto) return null;
  const orden = (titulo: string, f: () => Promise<unknown>) => hacer(titulo, f).then(refrescar);
  const trabajos = Object.entries(foto.modelos.trabajos).sort((a, b) => a[1].inicio - b[1].inicio);
  const enMarcha = trabajos.filter(([, t]) => t.fin === null);
  const acabadas = trabajos.filter(([, t]) => t.fin !== null).reverse();
  const programas = foto.programas.filter((p) => p.trabajo?.fin === null);
  const pagina = (url: string) => url && <Boton icono={Globe} tipo="fantasma" pequeno title="Su página" onClick={() => window.open(url, "_blank", "noopener")} />;
  const nada = !enMarcha.length && !programas.length && !foto.modelos.descargas.length && !acabadas.length;

  return (
    <div className="pagina">
      <div className="barra-acciones sb-cabeza">
        <p className="sb-titulo-texto tenue">Los modelos que baja K-Lab y las actualizaciones en marcha. Van de una en una. Si se corta la conexión o se cierra K-Lab, siguen solas donde estaban.</p>
        <Boton icono={Download} tipo="primario" onClick={() => setBajando(true)}>
          Descargar modelo
        </Boton>
      </div>
      {nada && <Vacio icono={Download} titulo="No hay ninguna descarga" texto="Cuando bajes un modelo, aquí se ve cómo va." />}
      <ListaDescargas conProgramas />
      {acabadas.length > 0 && (
        <Panel titulo="Acabadas">
          <ul className="baja-lista">
            {acabadas.map(([repo, t]) => (
              <li key={repo}>
                {t.bien ? <CheckCircle2 size={17} className="verde" /> : <XCircle size={17} className="rojo" />}
                <div>
                  <span className="baja-nombre">
                    <strong>{t.nombre}</strong>
                  </span>
                  <small>
                    {t.bien ? t.mensaje : `No ha podido ser: ${t.mensaje}`} · {elDia(t.fin!)}
                  </small>
                </div>
                {pagina(t.url)}
                <Boton icono={X} tipo="fantasma" pequeno title="Quitar de la lista" onClick={() => orden("No se pudo quitar", () => api.actualizarVisto(`modelo:${repo}`))} />
              </li>
            ))}
          </ul>
        </Panel>
      )}
      {bajando && <DescargarModelo onCerrar={() => setBajando(false)} />}
    </div>
  );
}
