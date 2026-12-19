import { Bookmark, BookmarkCheck, Check, Pencil } from "lucide-react";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../api";
import type { Partida, QuePartida } from "../api";
import { urlAudio } from "../audioPartida";
import { useKLab } from "../estado";
import { urlPartida } from "../imagenPartida";
import { Boton } from "./comunes";
import Sonido from "./Sonido";

const TEXTOS = {
  voces: { titulo: "Voces ya usadas", nada: "Todavía no has usado ninguna voz." },
  imagenes: { titulo: "Imágenes ya usadas", nada: "Todavía no has usado ninguna imagen." },
};
const enLista = (l: string[]) => l.map((x) => `«${x}»`).join(", ");

/** Las voces o las imágenes que ya se han usado en alguna prueba, para usarlas en otra. Las guardadas no se borran nunca solas. */
export default function Guardadas({ que, onElegir, onCerrar }: { que: QuePartida; onElegir: (p: Partida) => void; onCerrar: () => void }) {
  const { hacer } = useKLab();
  const [lista, setLista] = useState<Partida[] | null>(null);
  const [nombrando, setNombrando] = useState<{ archivo: string; nombre: string } | null>(null);
  useEffect(() => {
    hacer("No se pudo abrir la lista", async () => setLista(await api.sandboxPartidas(que)));
  }, [que, hacer]);
  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && (nombrando ? setNombrando(null) : onCerrar());
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [nombrando, onCerrar]);
  const cambiar = (p: Partida) =>
    hacer("No se pudo guardar", async () => {
      await api.sandboxPartida(que, p);
      setLista((l) => l && l.map((x) => (x.archivo === p.archivo ? p : x)));
    });
  // A la que le pone nombre es porque la quiere: se guarda.
  const nombrar = (p: Partida) => {
    const nombre = nombrando?.nombre.trim();
    setNombrando(null);
    if (nombre && nombre !== p.nombre) cambiar({ ...p, nombre, guardada: true });
  };

  return createPortal(
    <div className="velo" onMouseDown={onCerrar}>
      <div className="dialogo sb-guardadas" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-modal aria-label={TEXTOS[que].titulo}>
        <h3>{TEXTOS[que].titulo}</h3>
        <p className="tenue act-nota">K-Lab tiene su copia de cada una. Las que guardes se quedan aunque no las use ninguna prueba; las demás se borran cuando dejan de usarse.</p>
        {lista?.length === 0 && <p className="tenue">{TEXTOS[que].nada}</p>}
        <ul>
          {lista?.map((p) => {
            const nombre = p.nombre || (p.usan[0] || p.era ? `La de «${p.usan[0] ?? p.era}»` : "Sin nombre");
            return (
              <li key={p.archivo} className={que === "imagenes" ? "con-foto" : undefined}>
                {que === "imagenes" && <img src={urlPartida(p.archivo)} alt={nombre} loading="lazy" />}
                <div className="sb-nombre">
                  {nombrando?.archivo === p.archivo ? (
                    <input autoFocus aria-label="Nombre" maxLength={80} value={nombrando.nombre} onChange={(e) => setNombrando({ archivo: p.archivo, nombre: e.target.value })} onKeyDown={(e) => e.key === "Enter" && nombrar(p)} onBlur={() => nombrar(p)} />
                  ) : (
                    <strong title={p.texto || nombre}>{nombre}</strong>
                  )}
                  <small title={enLista(p.usan)}>{p.usan.length ? `En ${enLista(p.usan)}` : p.era ? `En resultados de «${p.era}»` : p.guardada ? "Guardada, sin usar" : "Sin usar"}</small>
                </div>
                {que === "voces" && <Sonido src={urlAudio(p.archivo)} />}
                <div className="sb-hace">
                  <Boton icono={Pencil} tipo="fantasma" pequeno title="Cambiarle el nombre" onClick={() => setNombrando({ archivo: p.archivo, nombre: p.nombre })} />
                  <Boton icono={p.guardada ? BookmarkCheck : Bookmark} tipo="fantasma" pequeno title={p.guardada ? "Guardada: pulsa para dejar de guardarla" : "Guardarla siempre"} onClick={() => cambiar({ ...p, guardada: !p.guardada })} />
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
    </div>,
    document.body,
  );
}
