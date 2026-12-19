import { CheckCircle2, Download, Globe, Loader2, PauseCircle, Play, Square, Trash2, X, XCircle } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { EstadoModelos } from "../api";
import { Avatar, Barra, Boton, Confirmar, Panel, Vacio } from "../componentes/comunes";
import ComoVa from "../componentes/ComoVa";
import DescargarModelo from "../componentes/DescargarModelo";
import { useKLab } from "../estado";
import { bytes, elDia } from "../formato";
import { ir } from "../ruta";

type Parada = EstadoModelos["descargas"][number];

/** Todo lo que K-Lab está bajando, lo que se quedó a medias y lo último que acabó. */
export default function Descargas() {
  const { foto, hacer, refrescar } = useKLab();
  const [quitando, setQuitando] = useState<Parada | null>(null);
  const [bajando, setBajando] = useState(false);
  if (!foto) return null;
  const orden = (titulo: string, f: () => Promise<unknown>) => hacer(titulo, f).then(refrescar);
  const trabajos = Object.entries(foto.modelos.trabajos).sort((a, b) => a[1].inicio - b[1].inicio);
  const enMarcha = trabajos.filter(([, t]) => t.fin === null);
  const acabadas = trabajos.filter(([, t]) => t.fin !== null).reverse();
  // Las de los programas las baja su actualizador, que no dice cuánto falta.
  const programas = foto.programas.filter((p) => p.trabajo?.fin === null);
  const paradas = foto.modelos.descargas;
  const pagina = (url: string) => url && <Boton icono={Globe} tipo="fantasma" pequeno title="Su página" onClick={() => window.open(url, "_blank", "noopener")} />;
  const nada = !enMarcha.length && !programas.length && !paradas.length && !acabadas.length;

  return (
    <div className="pagina">
      <div className="barra-acciones sb-cabeza">
        <p className="sb-titulo-texto tenue">Los modelos que baja K-Lab y las actualizaciones en marcha. Van de una en una. Si se corta la conexión, siguen donde estaban.</p>
        <Boton icono={Download} tipo="primario" onClick={() => setBajando(true)}>
          Descargar modelo
        </Boton>
      </div>
      {nada && <Vacio icono={Download} titulo="No hay ninguna descarga" texto="Cuando bajes un modelo, aquí se ve cómo va." />}
      {(enMarcha.length > 0 || programas.length > 0) && (
        <Panel titulo="En marcha">
          <ul className="baja-lista">
            {enMarcha.map(([repo, t]) => (
              <li key={repo}>
                <Loader2 size={17} className="girar" />
                <div>
                  <span className="baja-nombre">
                    <strong>{t.nombre}</strong>
                    {t.progreso && <b>{Math.floor((100 * t.progreso.hecho) / t.progreso.total)} %</b>}
                  </span>
                  {t.progreso && <Barra valor={t.progreso.hecho} total={t.progreso.total} alto={7} color="var(--acento)" />}
                  <ComoVa t={t} />
                </div>
                {pagina(t.url)}
                <Boton icono={Square} pequeno onClick={() => orden("No se pudo parar", () => api.actualizarParar(`modelo:${repo}`))}>
                  Parar
                </Boton>
              </li>
            ))}
            {programas.map((p) => (
              <li key={p.id}>
                <Avatar p={p} />
                <div>
                  <span className="baja-nombre">
                    <strong>{p.trabajo!.que}</strong>
                  </span>
                  <small>{p.trabajo!.paso}</small>
                </div>
                <Boton pequeno onClick={() => ir({ pagina: "descargas" }, p.id)}>
                  Ver
                </Boton>
              </li>
            ))}
          </ul>
        </Panel>
      )}
      {paradas.length > 0 && (
        <Panel titulo="A medias">
          <ul className="baja-lista">
            {paradas.map((d) => (
              <li key={d.id}>
                <PauseCircle size={17} className="ambar" />
                <div>
                  <span className="baja-nombre">
                    <strong>{d.nombre}</strong>
                    <b>{d.bytes ? Math.floor((100 * d.hecho) / d.bytes) : 0} %</b>
                  </span>
                  <Barra valor={d.hecho} total={d.bytes} alto={7} color="var(--ambar)" />
                  <small className="como-va">
                    <span />
                    <span>
                      {bytes(d.hecho)} de {bytes(d.bytes)}
                    </span>
                  </small>
                </div>
                {pagina(d.url)}
                <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitarla y borrar lo bajado" onClick={() => setQuitando(d)} />
                <Boton icono={Play} pequeno onClick={() => orden("No se pudo seguir", () => api.modeloSeguir(d.id))}>
                  Seguir
                </Boton>
              </li>
            ))}
          </ul>
        </Panel>
      )}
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
      {quitando && (
        <Confirmar
          titulo={`Quitar la descarga de ${quitando.nombre}`}
          texto={`Se borran los ${bytes(quitando.hecho)} que ya se han bajado.`}
          aceptar="Quitar"
          peligro
          onCancelar={() => setQuitando(null)}
          onAceptar={() => {
            const d = quitando;
            setQuitando(null);
            orden("No se pudo quitar", () => api.modeloQuitar(d.id));
          }}
        />
      )}
    </div>
  );
}
