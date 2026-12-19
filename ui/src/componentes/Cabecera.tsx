import { Menu as MenuIcono, Search } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ir, type Ruta } from "../ruta";
import CajaTexto from "./CajaTexto";

export default function Cabecera({ titulo, subtitulo, icono, ruta, abrirLateral, acciones }: { titulo: string; subtitulo?: ReactNode; icono?: ReactNode; ruta: Ruta; abrirLateral: () => void; acciones?: ReactNode }) {
  const [texto, setTexto] = useState(ruta.pagina === "buscar" ? ruta.texto : "");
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
      <CajaTexto ref={campo} className="buscador" icono={Search} valor={texto} onValor={buscar} onKeyDown={(e) => e.key === "Escape" && buscar("")} placeholder="Buscar programa…" spellCheck={false} alFinal={<kbd>Ctrl F</kbd>} />
    </header>
  );
}
