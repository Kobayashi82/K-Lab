import { Menu as MenuIcono, RefreshCw, Search, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useKLab } from "../estado";
import { ir, type Ruta } from "../ruta";

export default function Cabecera({ titulo, subtitulo, icono, ruta, abrirLateral, acciones }: { titulo: string; subtitulo?: ReactNode; icono?: ReactNode; ruta: Ruta; abrirLateral: () => void; acciones?: ReactNode }) {
  const { refrescar } = useKLab();
  const [texto, setTexto] = useState(ruta.pagina === "buscar" ? ruta.texto : "");
  const [girando, setGirando] = useState(false);
  const campo = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (ruta.pagina !== "buscar") setTexto("");
  }, [ruta]);

  // Ctrl+F (o «/») para buscar programas, en vez de la búsqueda en la página
  useEffect(() => {
    const f = (e: KeyboardEvent) => {
      const escribiendo = (e.target as HTMLElement)?.closest("input, textarea, select");
      if ((e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "f") || (e.key === "/" && !escribiendo)) {
        e.preventDefault();
        campo.current?.focus();
        campo.current?.select();
      }
    };
    document.addEventListener("keydown", f);
    return () => document.removeEventListener("keydown", f);
  }, []);

  const buscar = (t: string) => {
    setTexto(t);
    if (t.trim()) ir({ pagina: "buscar", texto: t }, null, ruta.pagina === "buscar");
    else if (ruta.pagina === "buscar") ir({ pagina: "resumen" });
  };

  return (
    <header className="cabecera">
      <button type="button" className="btn btn-fantasma btn-icono solo-movil" onClick={abrirLateral} title="Menú">
        <MenuIcono size={18} />
      </button>
      <div className="titulo">
        {icono}
        <div>
          <h1>{titulo}</h1>
          {subtitulo && <p>{subtitulo}</p>}
        </div>
      </div>
      {acciones && <div className="cabecera-acciones">{acciones}</div>}
      <div className="buscador">
        <Search size={15} />
        <input ref={campo} value={texto} onChange={(e) => buscar(e.target.value)} onKeyDown={(e) => e.key === "Escape" && buscar("")} placeholder="Buscar programa…" spellCheck={false} />
        {texto ? (
          <button type="button" onClick={() => buscar("")} title="Borrar">
            <X size={14} />
          </button>
        ) : (
          <kbd>Ctrl F</kbd>
        )}
      </div>
      <button
        type="button"
        className="btn btn-fantasma btn-icono"
        title="Actualizar ahora"
        onClick={async () => {
          setGirando(true);
          await refrescar();
          setTimeout(() => setGirando(false), 400);
        }}
      >
        <RefreshCw size={16} className={girando ? "girar" : ""} />
      </button>
    </header>
  );
}
