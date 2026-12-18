import { Copy, ExternalLink, LayoutGrid, RotateCw, X, XSquare } from "lucide-react";
import { useCallback, useState } from "react";
import { idDePestana, useKLab } from "../estado";
import { ir, type Ruta } from "../ruta";
import { Avatar, MenuFlotante, OpcionMenu } from "./comunes";
import { recargarPestana } from "./Pestanas";

/**
 * Las pestañas abiertas, arriba, como en un navegador: la primera es K-Lab (vuelve a la página en la que se estaba) y
 * después la web de cada programa abierto. Con el botón derecho, su menú; con el central, se cierra. Solo sale si hay
 * alguna abierta.
 */
export default function BarraPestanas({ ruta, volver }: { ruta: Ruta; volver: Ruta }) {
  const { foto, pestanas, cerrarPestana, duplicarPestana, cerrarOtras, abrirWeb } = useKLab();
  const [menu, setMenu] = useState<{ clave: string; x: number; y: number } | null>(null);
  const cerrarMenu = useCallback(() => setMenu(null), []);
  if (!pestanas.length || !foto) return null;
  const enWeb = ruta.pagina === "web";
  const deMenu = menu && foto.programas.find((x) => x.id === idDePestana(menu.clave));

  return (
    <nav className="barra-pestanas" aria-label="Pestañas">
      <button type="button" className={enWeb ? "pestana-arriba" : "pestana-arriba activa"} onClick={() => ir(volver)} title="K-Lab">
        <LayoutGrid size={14} />
        <span>K-Lab</span>
      </button>
      {pestanas.map((clave) => {
        const p = foto.programas.find((x) => x.id === idDePestana(clave));
        if (!p) return null;
        const activa = enWeb && ruta.id === clave;
        return (
          <div
            key={clave}
            className={activa ? "pestana-arriba activa" : "pestana-arriba"}
            role="tab"
            aria-selected={activa}
            tabIndex={0}
            onClick={() => ir({ pagina: "web", id: clave })}
            onKeyDown={(e) => e.key === "Enter" && ir({ pagina: "web", id: clave })}
            onAuxClick={(e) => e.button === 1 && cerrarPestana(clave)}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenu({ clave, x: e.clientX, y: e.clientY });
            }}
            title={p.nombre}
          >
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
                cerrarPestana(clave);
              }}
            >
              <X size={12} />
            </button>
          </div>
        );
      })}

      {menu && deMenu && (
        <MenuFlotante en={{ x: menu.x, y: menu.y }} cerrar={cerrarMenu}>
          <OpcionMenu icono={RotateCw} onClick={() => (cerrarMenu(), recargarPestana(menu.clave))}>
            Volver a cargar
          </OpcionMenu>
          <OpcionMenu icono={Copy} onClick={() => (cerrarMenu(), duplicarPestana(menu.clave))}>
            Duplicar
          </OpcionMenu>
          <OpcionMenu icono={ExternalLink} onClick={() => (cerrarMenu(), abrirWeb(deMenu))}>
            Abrir en el navegador
          </OpcionMenu>
          <div className="menu-separador" />
          <OpcionMenu icono={X} onClick={() => (cerrarMenu(), cerrarPestana(menu.clave))}>
            Cerrar
          </OpcionMenu>
          {pestanas.length > 1 && (
            <OpcionMenu icono={XSquare} onClick={() => (cerrarMenu(), cerrarOtras(menu.clave))}>
              Cerrar las demás
            </OpcionMenu>
          )}
        </MenuFlotante>
      )}
    </nav>
  );
}
