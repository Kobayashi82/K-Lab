import { ChevronDown, Plus, Save, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import type { Ficha, ModeloSwap, ModelosSwap as Datos } from "../api";
import { useKLab } from "../estado";
import CampoNumero from "./CampoNumero";
import { Boton, Confirmar, Interruptor } from "./comunes";
import Rato from "./Rato";

const CONTEXTO = { min: 512, max: 1048576 };

/** Un nombre para pedirlo, a partir del de su archivo. */
const nombreDe = (archivo: string) =>
  archivo
    .toLowerCase()
    .replace(/[^a-z0-9.]+/g, "-")
    .replace(/^[-.]+|[-.]+$/g, "")
    .slice(0, 80);

/** Los modelos que sirve Llama-Swap, sin tocar su archivo a mano: cambiar lo básico, añadir uno del disco y quitar los añadidos. */
export default function ModelosSwap({ p, alCambiar }: { p: Ficha; alCambiar: () => void }) {
  const { hacer, foto } = useKLab();
  const general = foto?.sin_uso.descargar_min ?? 10;
  /** Los segundos del archivo, en minutos; `null`, si es el general. */
  const minutos = (s: number) => (s === general * 60 ? null : Math.round(s / 60));
  const segundos = (m: number | null) => String((m ?? general) * 60);
  const [d, setD] = useState<Datos | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [abierto, setAbierto] = useState<string | null>(null);
  const [nuevo, setNuevo] = useState<{ ruta: string; id: string; ver: boolean; contexto: string; ttl: string } | null>(null);
  const [quitando, setQuitando] = useState<ModeloSwap | null>(null);
  const [cambio, setCambio] = useState<{ contexto?: string; ttl?: string }>({});
  const [guardando, setGuardando] = useState(false);

  const cargar = useCallback(() => {
    api.llmModelos().then(
      (x) => {
        setD(x);
        setError(null);
      },
      (e) => setError(String((e as Error).message ?? e)),
    );
  }, []);
  useEffect(cargar, [cargar]);

  if (error) return <p className="rojo">{error}</p>;
  if (!d) return null;

  const guardar = async (que: Parameters<typeof api.llmModelos>[0], hecho: string) => {
    setGuardando(true);
    const bien = await hacer("No se pudo guardar", async () => setD(await api.llmModelos(que)), p.ahora.encendido ? `${hecho}: se usará cuando Llama-Swap se vuelva a abrir` : hecho);
    setGuardando(false);
    if (bien) {
      setAbierto(null);
      setCambio({});
      setNuevo(null);
      alCambiar();
    }
  };
  const abrir = (id: string) => {
    setAbierto(abierto === id ? null : id);
    setCambio({});
  };
  const elegir = (ruta: string) => {
    const s = d.sueltos.find((x) => x.ruta === ruta);
    if (s) setNuevo({ ruta, id: nombreDe(ruta.split("\\").pop()!.replace(/\.gguf$/i, "")), ver: false, contexto: nuevo?.contexto ?? "8192", ttl: nuevo?.ttl ?? segundos(null) });
  };
  const suelto = nuevo && d.sueltos.find((x) => x.ruta === nuevo.ruta);

  return (
    <>
      <ul className="swap-lista">
        {d.modelos.map((m) => {
          const hay = cambio.contexto !== undefined || cambio.ttl !== undefined;
          const fijo = m.contexto === null && m.ttl === null;
          return (
            <li key={m.id} className={abierto === m.id ? "abierto" : undefined}>
              <button type="button" className="swap-cabeza" aria-expanded={abierto === m.id} onClick={() => abrir(m.id)}>
                <span>
                  <strong>{m.id}</strong>
                  <small>{[m.alias.length > 0 && `también «${m.alias.join("», «")}»`, m.archivo, m.grafica === false && "en la CPU"].filter(Boolean).join(" · ")}</small>
                </span>
                <ChevronDown size={15} />
              </button>
              {abierto === m.id && (
                <form
                  className="swap-cuerpo"
                  onSubmit={(e) => {
                    e.preventDefault();
                    guardar({ cambiar: { id: m.id, contexto: cambio.contexto === undefined ? undefined : Number(cambio.contexto), ttl: cambio.ttl === undefined ? undefined : Number(cambio.ttl) } }, "Guardado");
                  }}
                >
                  {m.contexto !== null ? (
                    <div className="ajuste-fila campo">
                      <span>
                        Contexto<small>{m.grafica === false ? "Más contexto, más RAM." : "Más contexto, más VRAM."}</small>
                      </span>
                      <CampoNumero valor={cambio.contexto ?? String(m.contexto)} onValor={(v) => setCambio((c) => ({ ...c, contexto: v === String(m.contexto) ? undefined : v }))} {...CONTEXTO} unidad="tokens" aria-label="Contexto" />
                    </div>
                  ) : (
                    !fijo && <p className="tenue act-nota">Su contexto va en su propio perfil, no en este archivo.</p>
                  )}
                  {m.ttl !== null && (
                    <div className="ajuste-fila campo">
                      <span>
                        Descargarlo sin usar tras
                      </span>
                      <Rato
                        valor={minutos(Number(cambio.ttl ?? m.ttl))}
                        general={general}
                        poner={(v) => setCambio((c) => ({ ...c, ttl: segundos(v) === String(m.ttl) ? undefined : segundos(v) }))}
                        titulo="Descargarlo sin usar tras"
                      />
                    </div>
                  )}
                  {fijo && <p className="tenue act-nota">Este solo se cambia en el archivo.</p>}
                  {(hay || m.nuestro) && (
                    <div className="ajustes-pie">
                      <span />
                      {m.nuestro && (
                        <Boton icono={Trash2} pequeno tipo="fantasma" onClick={() => setQuitando(m)}>
                          Quitar de la lista
                        </Boton>
                      )}
                      {hay && (
                        <button type="submit" className="btn btn-primario btn-peq" disabled={guardando}>
                          <Save size={14} /> Guardar
                        </button>
                      )}
                    </div>
                  )}
                </form>
              )}
            </li>
          );
        })}
      </ul>
      {!nuevo && d.sueltos.length > 0 && (
        <Boton icono={Plus} pequeno onClick={() => elegir(d.sueltos[0].ruta)}>
          Añadir un modelo
        </Boton>
      )}
      {nuevo && (
        <form
          className="ajustes-form"
          onSubmit={(e) => {
            e.preventDefault();
            guardar({ poner: { id: nuevo.id, ruta: nuevo.ruta, ver: nuevo.ver, contexto: Number(nuevo.contexto), ttl: Number(nuevo.ttl) } }, "Añadido");
          }}
        >
          <div className="ajuste-fila ajuste-lista campo">
            <span>Archivo</span>
            <select value={nuevo.ruta} onChange={(e) => elegir(e.target.value)} aria-label="Archivo">
              {d.sueltos.map((s) => (
                <option key={s.ruta} value={s.ruta}>
                  {s.ruta.split("\\").pop()}
                </option>
              ))}
            </select>
          </div>
          <div className="ajuste-fila ajuste-lista campo">
            <span>
              Nombre<small>Con el que lo piden los programas.</small>
            </span>
            <span className="caja-texto">
              <input value={nuevo.id} onChange={(e) => setNuevo({ ...nuevo, id: e.target.value })} spellCheck={false} aria-label="Nombre" />
            </span>
          </div>
          <div className="ajuste-fila campo">
            <span>Contexto</span>
            <CampoNumero valor={nuevo.contexto} onValor={(v) => setNuevo({ ...nuevo, contexto: v })} {...CONTEXTO} unidad="tokens" aria-label="Contexto" />
          </div>
          <div className="ajuste-fila campo">
            <span>Descargarlo sin usar tras</span>
            <Rato valor={minutos(Number(nuevo.ttl))} general={general} poner={(v) => setNuevo({ ...nuevo, ttl: segundos(v) })} titulo="Descargarlo sin usar tras" />
          </div>
          {suelto?.ve && (
            <div className="ajuste-fila campo">
              <span>
                Que vea imágenes<small>Ocupa algo más.</small>
              </span>
              <Interruptor encendido={nuevo.ver} onClick={() => setNuevo({ ...nuevo, ver: !nuevo.ver })} />
            </div>
          )}
          <div className="ajustes-pie">
            <span>Va en la gráfica, con turno</span>
            <Boton pequeno tipo="fantasma" onClick={() => setNuevo(null)}>
              Cancelar
            </Boton>
            <button type="submit" className="btn btn-primario btn-peq" disabled={guardando || !nuevo.id}>
              <Plus size={14} /> Añadir
            </button>
          </div>
        </form>
      )}
      {quitando && (
        <Confirmar
          titulo={`Quitar ${quitando.id}`}
          texto="Deja de estar en Llama-Swap: los programas ya no podrán pedirlo. Su archivo se queda en el disco."
          aceptar="Quitar"
          onCancelar={() => setQuitando(null)}
          onAceptar={() => {
            const m = quitando;
            setQuitando(null);
            guardar({ quitar: m.id }, "Quitado");
          }}
        />
      )}
    </>
  );
}
