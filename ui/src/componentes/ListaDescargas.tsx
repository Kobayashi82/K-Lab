import { Globe, Loader2, PauseCircle, Play, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { EstadoModelos } from "../api";
import { esDescarga } from "../descargas";
import { useKLab } from "../estado";
import { bytes } from "../formato";
import { ir } from "../ruta";
import ComoVa from "./ComoVa";
import { Avatar, Barra, Boton, Confirmar, Panel } from "./comunes";

type Parada = EstadoModelos["descargas"][number];

/** Lo que se está bajando y lo que se quedó a medias. `conProgramas`: todo, también las actualizaciones; sin él, solo modelos nuevos. */
export default function ListaDescargas({ conProgramas, className }: { conProgramas?: boolean; className?: string }) {
  const { foto, hacer, refrescar } = useKLab();
  const [quitando, setQuitando] = useState<Parada | null>(null);
  if (!foto) return null;
  const orden = (titulo: string, f: () => Promise<unknown>) => hacer(titulo, f).then(refrescar);
  const enMarcha = Object.entries(foto.modelos.trabajos)
    .filter(([, t]) => t.fin === null && (conProgramas || esDescarga(t)))
    .sort((a, b) => a[1].inicio - b[1].inicio);
  // Las de los programas las baja su actualizador, que no dice cuánto falta.
  const programas = conProgramas ? foto.programas.filter((p) => p.trabajo?.fin === null) : [];
  const paradas = foto.modelos.descargas;
  const pagina = (url: string) => url && <Boton icono={Globe} tipo="fantasma" pequeno title="Su página" onClick={() => window.open(url, "_blank", "noopener")} />;
  return (
    <>
      {(enMarcha.length > 0 || programas.length > 0) && (
        <Panel titulo={conProgramas ? "En marcha" : "Descargando"} className={className}>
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
        <Panel titulo={conProgramas ? "A medias" : "Descargas a medias"} className={className}>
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
    </>
  );
}
