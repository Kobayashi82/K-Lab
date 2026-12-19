import { ChevronLeft, ChevronRight, X, ZoomIn, ZoomOut } from "lucide-react";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { aDonde, estiloLupa } from "./ImagenLupa";

/** Las imágenes de un mismo prompt, en grande y en el mismo sitio: al pasar de una a otra se ve lo que cambia. */
export default function VisorImagenes({ imagenes, inicial, pie, fondo, onCerrar }: { /** Lo que se ve detrás de lo transparente. */ fondo?: string; imagenes: { id: string; url: string; nombre: string }[]; inicial: string; pie: string; onCerrar: () => void }) {
  const [i, setI] = useState(() => Math.max(0, imagenes.findIndex((x) => x.id === inicial)));
  const n = imagenes.length;
  const [cerca, setCerca] = useState(false);
  const [donde, setDonde] = useState({ x: 0.5, y: 0.5 });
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
        <button type="button" aria-pressed={cerca} className="btn btn-fantasma btn-icono" title={cerca ? "Entera" : "De cerca: se mueve con el ratón, y al pasar a otra sigue en el mismo sitio"} onClick={(e) => (e.stopPropagation(), setCerca(!cerca))}>
          {cerca ? <ZoomOut size={18} /> : <ZoomIn size={18} />}
        </button>
        <button type="button" className="btn btn-fantasma btn-icono" title="Cerrar" onClick={onCerrar}>
          <X size={18} />
        </button>
      </header>
      <div className="visor-lienzo" data-fondo={fondo} style={cerca ? { overflow: "hidden", touchAction: "none" } : undefined} onPointerMove={(e) => cerca && setDonde(aDonde(e))}>
        {/* Todas cargadas y una encima de otra: el cambio es al momento. */}
        {imagenes.map((y, k) => (
          <img key={y.id} src={y.url} alt={y.nombre} className={k === i ? "si" : undefined} style={estiloLupa(cerca ? { ...donde, veces: 4 } : null)} />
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
