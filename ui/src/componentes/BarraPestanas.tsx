import { LayoutGrid, X } from "lucide-react";
import { useKLab } from "../estado";
import { ir, type Ruta } from "../ruta";
import { Avatar } from "./comunes";

/**
 * Las pestañas abiertas, arriba, como en un navegador: la primera es K-Lab (vuelve a la página en la que se estaba) y
 * después la web de cada programa abierto. Solo sale si hay alguna abierta.
 */
export default function BarraPestanas({ ruta, volver }: { ruta: Ruta; volver: Ruta }) {
  const { foto, pestanas, cerrarPestana } = useKLab();
  if (!pestanas.length || !foto) return null;
  const enWeb = ruta.pagina === "web";
  return (
    <nav className="barra-pestanas" aria-label="Pestañas">
      <button type="button" className={enWeb ? "pestana-arriba" : "pestana-arriba activa"} onClick={() => ir(volver)} title="K-Lab">
        <LayoutGrid size={14} />
        <span>K-Lab</span>
      </button>
      {pestanas.map((id) => {
        const p = foto.programas.find((x) => x.id === id);
        if (!p) return null;
        const activa = enWeb && ruta.id === id;
        return (
          <div key={id} className={activa ? "pestana-arriba activa" : "pestana-arriba"} role="tab" aria-selected={activa} tabIndex={0} onClick={() => ir({ pagina: "web", id })} onKeyDown={(e) => e.key === "Enter" && ir({ pagina: "web", id })} onAuxClick={(e) => e.button === 1 && cerrarPestana(id)} title={p.nombre}>
            <span className="pestana-avatar">
              <Avatar p={p} />
            </span>
            <span>{p.nombre}</span>
            {!p.ahora.encendido && <span className="punto-apagado" title="Apagado" />}
            <button
              type="button"
              className="pestana-cerrar"
              title="Cerrar la pestaña"
              onClick={(e) => {
                e.stopPropagation();
                cerrarPestana(id);
              }}
            >
              <X size={12} />
            </button>
          </div>
        );
      })}
    </nav>
  );
}
