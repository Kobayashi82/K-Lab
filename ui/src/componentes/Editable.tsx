import { Check, Pencil, RotateCcw, X } from "lucide-react";
import { useState } from "react";

/**
 * Un texto que se cambia en el sitio: el lápiz lo abre, Intro (o el botón) guarda y Escape deja como estaba. Con
 * `restablecer`, un botón vuelve al valor de origen.
 */
export default function Editable({ valor, guardar, restablecer, vacio = "Sin texto", largo = false, className }: { valor: string; guardar: (v: string) => Promise<boolean>; restablecer?: () => Promise<boolean>; vacio?: string; largo?: boolean; className?: string }) {
  const [editando, setEditando] = useState(false);
  const [texto, setTexto] = useState(valor);
  const [ocupado, setOcupado] = useState(false);
  const hecho = async (f: () => Promise<boolean>) => {
    setOcupado(true);
    const ok = await f();
    setOcupado(false);
    if (ok) setEditando(false);
  };

  if (!editando)
    return (
      <div className={`editable ${className ?? ""}`}>
        <span className={valor ? "" : "tenue"}>{valor || vacio}</span>
        <button type="button" className="btn btn-fantasma btn-icono btn-peq editable-lapiz" title="Cambiar" onClick={() => (setTexto(valor), setEditando(true))}>
          <Pencil size={13} />
        </button>
      </div>
    );

  const Campo = largo ? "textarea" : "input";
  return (
    <form
      className={`editable editando ${className ?? ""}`}
      onSubmit={(e) => {
        e.preventDefault();
        hecho(() => guardar(texto.trim()));
      }}
    >
      <Campo
        value={texto}
        autoFocus
        rows={largo ? 3 : undefined}
        spellCheck
        onChange={(e) => setTexto(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            setEditando(false);
          }
          if (largo && e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            hecho(() => guardar(texto.trim()));
          }
        }}
      />
      <div className="editable-botones">
        {restablecer && (
          <button type="button" className="btn btn-fantasma btn-peq" disabled={ocupado} onClick={() => hecho(restablecer)} title="Volver al texto de origen">
            <RotateCcw size={13} /> Original
          </button>
        )}
        <button type="button" className="btn btn-fantasma btn-icono btn-peq" title="Cancelar (Esc)" onClick={() => setEditando(false)}>
          <X size={14} />
        </button>
        <button type="submit" className="btn btn-primario btn-icono btn-peq" title="Guardar (Intro)" disabled={ocupado}>
          <Check size={14} />
        </button>
      </div>
    </form>
  );
}
