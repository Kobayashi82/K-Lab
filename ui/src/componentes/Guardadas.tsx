import { Check, Pencil, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../api";
import type { Partida, QuePartida } from "../api";
import { urlAudio } from "../audioPartida";
import { useKLab } from "../estado";
import { urlPartida } from "../imagenPartida";
import { recordarPartida, usePartidas } from "../partidas";
import { Boton, Confirmar } from "./comunes";
import Sonido from "./Sonido";

const TEXTOS = {
  voces: { titulo: "Voces ya usadas", nada: "Todavía no has usado ninguna voz." },
  imagenes: { titulo: "Imágenes ya usadas", nada: "Todavía no has usado ninguna imagen." },
};
const nombreDe = (p: Partida) => p.nombre || (p.usan[0] || p.era ? `La de «${p.usan[0] ?? p.era}»` : "Sin nombre");
const enLista = (l: string[]) => l.map((x) => `«${x}»`).join(", ");

/** Las voces o las imágenes que ya se han usado en alguna prueba, para usarlas en otra. Las guardadas no se borran nunca solas. */
export default function Guardadas({ que, puestas = [], onElegir, onCerrar }: { que: QuePartida; /** Las que ya están puestas en lo que se está editando: no se pueden borrar. */ puestas?: string[]; onElegir: (p: Partida) => void; onCerrar: () => void }) {
  const { hacer } = useKLab();
  const lista = usePartidas(que);
  const [borrando, setBorrando] = useState<Partida | null>(null);
  const [nombrando, setNombrando] = useState<{ archivo: string; nombre: string } | null>(null);
  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && !borrando && (nombrando ? setNombrando(null) : onCerrar());
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [nombrando, borrando, onCerrar]);
  const cambiar = (p: Partida) =>
    hacer("No se pudo guardar", async () => {
      await api.sandboxPartida(que, p);
      await recordarPartida(que);
    });
  // A la que le pone nombre es porque la quiere: se guarda.
  const nombrar = (p: Partida) => {
    const nombre = nombrando?.nombre.trim();
    setNombrando(null);
    if (nombre && nombre !== p.nombre) cambiar({ ...p, nombre, guardada: true });
  };

  /** Por qué no se puede borrar una. */
  const enUso = (p: Partida) => (p.usan.length ? `No se puede borrar: la usa ${enLista(p.usan)}` : p.era ? `No se puede borrar: la usan los resultados de una versión anterior de «${p.era}»` : puestas.includes(p.archivo) ? "No se puede borrar: la acabas de poner en esta prueba" : "");

  return createPortal(
    <>
    <div className="velo" onMouseDown={onCerrar}>
      <div className="dialogo sb-guardadas" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-modal aria-label={TEXTOS[que].titulo}>
        <h3>{TEXTOS[que].titulo}</h3>
        <p className="tenue act-nota">K-Lab tiene su copia de cada una. Las de «Guardar siempre» se quedan aunque no las use ninguna prueba; las demás se borran un día después de que dejen de usarse.</p>
        {lista?.length === 0 && <p className="tenue">{TEXTOS[que].nada}</p>}
        <ul>
          {lista?.map((p) => {
            const nombre = nombreDe(p);
            return (
              <li key={p.archivo} className={que === "imagenes" ? "con-foto" : undefined}>
                {que === "imagenes" && <img src={urlPartida(p.archivo)} alt={nombre} loading="lazy" />}
                <div className="sb-nombre">
                  {nombrando?.archivo === p.archivo ? (
                    <input autoFocus aria-label="Nombre" maxLength={80} value={nombrando.nombre} onChange={(e) => setNombrando({ archivo: p.archivo, nombre: e.target.value })} onKeyDown={(e) => e.key === "Enter" && nombrar(p)} onBlur={() => nombrar(p)} />
                  ) : (
                    <strong title={p.texto || nombre}>{nombre}</strong>
                  )}
                  <label className="sb-siempre">
                    <input type="checkbox" checked={p.guardada} onChange={() => cambiar({ ...p, guardada: !p.guardada })} />
                    Guardar siempre
                  </label>
                  <small title={enLista(p.usan)}>{p.usan.length ? `En ${enLista(p.usan)}` : p.era ? `En resultados de «${p.era}»` : "Sin usar"}</small>
                </div>
                {que === "voces" && <Sonido src={urlAudio(p.archivo)} />}
                <div className="sb-hace">
                  <Boton icono={Pencil} tipo="fantasma" pequeno title="Cambiarle el nombre" onClick={() => setNombrando({ archivo: p.archivo, nombre: p.nombre })} />
                  <Boton icono={Trash2} tipo="fantasma" pequeno disabled={!!enUso(p)} title={enUso(p) || "Borrarla"} onClick={() => setBorrando(p)} />
                  <Boton icono={Check} pequeno onClick={() => onElegir(p)}>
                    Usar
                  </Boton>
                </div>
              </li>
            );
          })}
        </ul>
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cerrar
          </Boton>
        </div>
      </div>
    </div>
    {borrando && (
      <Confirmar
        titulo={`Borrar «${nombreDe(borrando)}»`}
        texto="Se borra la copia de K-Lab. El archivo original, si lo tienes, no se toca."
        aceptar="Borrar"
        peligro
        onCancelar={() => setBorrando(null)}
        onAceptar={() => {
          const p = borrando;
          setBorrando(null);
          hacer("No se pudo borrar", async () => {
            await api.sandboxPartidaBorrar(que, p.archivo);
            await recordarPartida(que);
          });
        }}
      />
    )}
    </>,
    document.body,
  );
}
