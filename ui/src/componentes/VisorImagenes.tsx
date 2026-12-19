import { ChevronLeft, ChevronRight, X } from "lucide-react";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";

/** Las imágenes de un mismo prompt, en grande y en el mismo sitio: al pasar de una a otra se ve lo que cambia. */
export default function VisorImagenes({ imagenes, inicial, pie, onCerrar }: { imagenes: { id: string; url: string; nombre: string }[]; inicial: string; pie: string; onCerrar: () => void }) {
  const [i, setI] = useState(() => Math.max(0, imagenes.findIndex((x) => x.id === inicial)));
  const n = imagenes.length;
  useEffect(() => {
    const t = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCerrar();
      else if (e.key === "ArrowLeft") setI((x) => (x - 1 + n) % n);
      else if (e.key === "ArrowRight") setI((x) => (x + 1) % n);
    };
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [n, onCerrar]);
  const x = imagenes[i];
  if (!x) return null;
  return createPortal(
    <div className="velo visor" onClick={onCerrar} role="dialog" aria-modal aria-label={x.nombre}>
      <header>
        <strong>{x.nombre}</strong>
        <button type="button" className="btn btn-fantasma btn-icono" title="Cerrar" onClick={onCerrar}>
          <X size={18} />
        </button>
      </header>
      <div className="visor-lienzo">
        {/* Todas cargadas y una encima de otra: el cambio es al momento. */}
        {imagenes.map((y, k) => (
          <img key={y.id} src={y.url} alt={y.nombre} className={k === i ? "si" : undefined} />
        ))}
        {n > 1 && (
          <>
            <button type="button" className="visor-flecha" title="Anterior" onClick={(e) => (e.stopPropagation(), setI((i - 1 + n) % n))}>
              <ChevronLeft size={26} />
            </button>
            <button type="button" className="visor-flecha derecha" title="Siguiente" onClick={(e) => (e.stopPropagation(), setI((i + 1) % n))}>
              <ChevronRight size={26} />
            </button>
          </>
        )}
      </div>
      <p>{pie}</p>
    </div>,
    document.body,
  );
}
