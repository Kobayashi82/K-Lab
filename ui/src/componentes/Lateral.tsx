import { Gauge, LayoutDashboard, Settings, ShieldCheck, Wifi, WifiOff } from "lucide-react";
import { enVentana } from "../api";
import { categoria } from "../categorias";
import { useKLab } from "../estado";
import { memoria } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Barra } from "./comunes";

function Enlace({ activo, onClick, icono: Icono, color, children, cuenta, alerta }: { activo: boolean; onClick: () => void; icono: React.ComponentType<{ size?: number }>; color?: string; children: React.ReactNode; cuenta?: string; alerta?: boolean }) {
  return (
    <button type="button" className={activo ? "nav activo" : "nav"} onClick={onClick} style={color ? ({ "--c": color } as React.CSSProperties) : undefined}>
      <span className="nav-icono">
        <Icono size={17} />
      </span>
      <span className="nav-texto">{children}</span>
      {cuenta && <span className={alerta ? "nav-cuenta alerta" : "nav-cuenta"}>{cuenta}</span>}
    </button>
  );
}

export default function Lateral({ ruta, abierto, cerrar }: { ruta: Ruta; abierto: boolean; cerrar: () => void }) {
  const { foto, error } = useKLab();
  const ve = (r: Ruta) => {
    ir(r);
    cerrar();
  };
  const g = foto?.gpu?.medidor?.gpu;
  const malEntorno = foto?.entorno.filter((c) => c.resultado === "Mal").length ?? 0;
  const pausa = foto?.gpu?.bloqueo;

  return (
    <aside className={abierto ? "lateral abierto" : "lateral"}>
      <div className="marca">
        <img src="/icono.png" alt="" />
        <div>
          <strong>K-Lab</strong>
          <small>Laboratorio de IA</small>
        </div>
      </div>

      <nav className="nav-lista">
        <Enlace activo={ruta.pagina === "resumen"} onClick={() => ve({ pagina: "resumen" })} icono={LayoutDashboard}>
          Resumen
        </Enlace>

        <div className="nav-grupo">Programas</div>
        {(foto?.categorias ?? []).map((c) => {
          const de = foto!.programas.filter((p) => p.categoria === c);
          const marcha = de.filter((p) => p.ahora.encendido).length;
          const meta = categoria(c);
          return (
            <Enlace key={c} activo={ruta.pagina === "categoria" && ruta.categoria === c} onClick={() => ve({ pagina: "categoria", categoria: c })} icono={meta.icono} color={meta.color} cuenta={de.length ? `${marcha}/${de.length}` : "—"}>
              {c}
            </Enlace>
          );
        })}

        <div className="nav-grupo">Sistema</div>
        <Enlace activo={ruta.pagina === "grafica"} onClick={() => ve({ pagina: "grafica" })} icono={Gauge} cuenta={pausa ? "pausa" : undefined} alerta={!!pausa}>
          Gráfica
        </Enlace>
        <Enlace activo={ruta.pagina === "entorno"} onClick={() => ve({ pagina: "entorno" })} icono={ShieldCheck} cuenta={malEntorno ? String(malEntorno) : undefined} alerta={malEntorno > 0}>
          Entorno
        </Enlace>
        <Enlace activo={ruta.pagina === "ajustes"} onClick={() => ve({ pagina: "ajustes" })} icono={Settings}>
          Ajustes
        </Enlace>
      </nav>

      <div className="lateral-pie">
        {g ? (
          <button type="button" className="mini-gpu" onClick={() => ve({ pagina: "grafica" })} title={g.nombre}>
            <div className="mini-fila">
              <span>VRAM</span>
              <span>
                {memoria(g.usada)} / {memoria(g.total)}
              </span>
            </div>
            <Barra valor={g.usada} total={g.total} alto={5} />
            <div className="mini-fila tenue">
              <span>{g.uso} % uso</span>
              <span>{g.temp} °C</span>
              <span>{Math.round(g.w)} W</span>
            </div>
          </button>
        ) : (
          <div className="mini-gpu tenue">GPU Swap no responde</div>
        )}
        <div className={error ? "conexion mal" : "conexion"}>
          {error ? <WifiOff size={13} /> : <Wifi size={13} />}
          {error ? "Sin conexión con K-Lab" : enVentana ? "Ventana del PC" : `Red · ${location.host}`}
          {foto && <span className="version">v{foto.version}</span>}
        </div>
      </div>
    </aside>
  );
}
