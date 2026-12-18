import { Gauge, Globe, LayoutDashboard, Settings, ShieldCheck, Wifi, WifiOff, X } from "lucide-react";
import { desdeFuera, enVentana } from "../api";
import { categoria, DE_SISTEMA } from "../categorias";
import { useKLab } from "../estado";
import { memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Avatar, Barra } from "./comunes";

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

/** Un medidor del pie: título, cifra principal y barras. */
function Medidor({ titulo, cifra, subtitulo, children, onClick }: { titulo: string; cifra: string; subtitulo?: string; children: React.ReactNode; onClick?: () => void }) {
  return (
    <button type="button" className="medidor" onClick={onClick} title={subtitulo}>
      <div className="medidor-cabeza">
        <strong>{titulo}</strong>
        <span>{cifra}</span>
      </div>
      {children}
    </button>
  );
}

function Linea({ texto, valor, total, detalle }: { texto: string; valor: number; total: number; detalle: string }) {
  return (
    <div className="medidor-linea">
      <div className="medidor-fila">
        <span>{texto}</span>
        <span>{detalle}</span>
      </div>
      <Barra valor={valor} total={total} alto={4} />
    </div>
  );
}

export default function Lateral({ ruta, abierto, cerrar }: { ruta: Ruta; abierto: boolean; cerrar: () => void }) {
  const { foto, error, pestanas, cerrarPestana } = useKLab();
  const ve = (r: Ruta) => {
    ir(r);
    cerrar();
  };
  const g = foto?.gpu?.medidor?.gpu;
  const sis = foto?.sistema;
  const malEntorno = foto?.entorno.filter((c) => c.resultado === "Mal").length ?? 0;
  const pausa = foto?.gpu?.bloqueo;
  const cats = foto?.categorias ?? [];

  const enlaceCategoria = (c: string) => {
    const de = foto!.programas.filter((p) => p.categoria === c);
    const marcha = de.filter((p) => p.ahora.encendido).length;
    const meta = categoria(c);
    return (
      <Enlace key={c} activo={ruta.pagina === "categoria" && ruta.categoria === c} onClick={() => ve({ pagina: "categoria", categoria: c })} icono={meta.icono} color={meta.color} cuenta={de.length ? `${marcha}/${de.length}` : "—"}>
        {c}
      </Enlace>
    );
  };

  return (
    <aside className={abierto ? "lateral abierto" : "lateral"}>
      <button type="button" className="marca" onClick={() => ve({ pagina: "resumen" })} title="Resumen">
        <img src="/icono.png" alt="" />
        <div>
          <strong>K-Lab</strong>
          <small>Laboratorio de IA</small>
        </div>
      </button>

      <nav className="nav-lista">
        <Enlace activo={ruta.pagina === "resumen"} onClick={() => ve({ pagina: "resumen" })} icono={LayoutDashboard}>
          Resumen
        </Enlace>

        <div className="nav-grupo">Programas</div>
        {cats.filter((c) => !DE_SISTEMA.includes(c)).map(enlaceCategoria)}

        <div className="nav-grupo">Sistema</div>
        {cats.filter((c) => DE_SISTEMA.includes(c)).map(enlaceCategoria)}
        <Enlace activo={ruta.pagina === "grafica"} onClick={() => ve({ pagina: "grafica" })} icono={Gauge} color="#f59e5b" cuenta={pausa ? "pausa" : undefined} alerta={!!pausa}>
          Gráfica
        </Enlace>
        <Enlace activo={ruta.pagina === "entorno"} onClick={() => ve({ pagina: "entorno" })} icono={ShieldCheck} color="#34d399" cuenta={malEntorno ? String(malEntorno) : undefined} alerta={malEntorno > 0}>
          Entorno
        </Enlace>
        <Enlace activo={ruta.pagina === "ajustes"} onClick={() => ve({ pagina: "ajustes" })} icono={Settings} color="#94a3b8">
          Ajustes
        </Enlace>

        {pestanas.length > 0 && foto && (
          <>
            <div className="nav-grupo">Abiertos</div>
            {pestanas.map((id) => {
              const p = foto.programas.find((x) => x.id === id);
              if (!p) return null;
              const activo = ruta.pagina === "web" && ruta.id === id;
              return (
                <div key={id} className={activo ? "nav pestana activo" : "nav pestana"} role="button" tabIndex={0} onClick={() => ve({ pagina: "web", id })} onKeyDown={(e) => e.key === "Enter" && ve({ pagina: "web", id })}>
                  <span className="nav-avatar">
                    <Avatar p={p} />
                  </span>
                  <span className="nav-texto">{p.nombre}</span>
                  {!p.ahora.encendido && <span className="punto-apagado" title="Apagado" />}
                  <button
                    type="button"
                    className="nav-cerrar"
                    title="Cerrar la pestaña"
                    onClick={(e) => {
                      e.stopPropagation();
                      cerrarPestana(id);
                    }}
                  >
                    <X size={13} />
                  </button>
                </div>
              );
            })}
          </>
        )}
      </nav>

      <div className="lateral-pie">
        {sis && (
          <Medidor titulo="CPU" cifra={porcentaje(sis.cpu)} subtitulo={`${sis.cpu_nombre} · ${sis.nucleos} hilos`}>
            <Barra valor={sis.cpu} total={100} alto={4} />
            <Linea texto="RAM" valor={sis.ram_usada_mb} total={sis.ram_total_mb} detalle={`${memoria(sis.ram_usada_mb)} / ${memoria(sis.ram_total_mb)}`} />
          </Medidor>
        )}
        {g ? (
          <Medidor titulo="GPU" cifra={porcentaje(g.uso)} subtitulo={g.nombre} onClick={() => ve({ pagina: "grafica" })}>
            <Barra valor={g.uso} total={100} alto={4} />
            <Linea texto="VRAM" valor={g.usada} total={g.total} detalle={`${memoria(g.usada)} / ${memoria(g.total)}`} />
            <div className="medidor-fila tenue">
              <span>{g.temp} °C</span>
              <span>{Math.round(g.w)} W</span>
              <span>{g.ventilador} % vent.</span>
            </div>
          </Medidor>
        ) : (
          <div className="medidor tenue">GPU: GPU Swap no responde</div>
        )}
        <div className={error ? "conexion mal" : "conexion"}>
          {error ? <WifiOff size={13} /> : desdeFuera ? <Globe size={13} /> : <Wifi size={13} />}
          <span className="conexion-texto">{error ? "Sin conexión con K-Lab" : enVentana ? "Ventana del PC" : desdeFuera ? `Desde fuera · ${location.host}` : `Red · ${location.host}`}</span>
          {foto && <span className="version">v{foto.version}</span>}
        </div>
      </div>
    </aside>
  );
}
