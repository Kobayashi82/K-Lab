import { Boxes, Download, FlaskConical, Gauge, Globe, LayoutDashboard, Monitor, Newspaper, Settings, ShieldCheck, Wifi, WifiOff } from "lucide-react";
import { desdeFuera, enVentana } from "../api";
import { categoria } from "../categorias";
import { cuantoVa } from "../descargas";
import { modelosPendientes } from "./ActModelos";
import { conNovedades } from "./Actualizaciones";
import { useKLab } from "../estado";
import { memoria, porcentaje } from "../formato";
import { ir, type Ruta } from "../ruta";
import { Barra } from "./comunes";
import { PausaLateral } from "./Pausa";
import UsaGrafica from "./UsaGrafica";

function Enlace({ activo, onClick, icono: Icono, color, children, cuenta, alerta, lista, progreso }: { activo: boolean; onClick: () => void; icono: React.ComponentType<{ size?: number }>; color?: string; children: React.ReactNode; cuenta?: string; alerta?: boolean; /** Ha acabado algo y está por ver. */ lista?: boolean; /** De 0 a 100, en una barra al pie. */ progreso?: number | null }) {
  return (
    <button type="button" className={activo ? "nav activo" : "nav"} onClick={onClick} style={color ? ({ "--c": color } as React.CSSProperties) : undefined}>
      <span className="nav-icono">
        <Icono size={17} />
      </span>
      <span className="nav-texto">{children}</span>
      {cuenta && <span className={alerta ? "nav-cuenta alerta" : lista ? "nav-cuenta lista" : "nav-cuenta"}>{cuenta}</span>}
      {progreso != null && (
        <span className="nav-progreso">
          <Barra valor={progreso} total={100} alto={3} color="var(--c)" />
        </span>
      )}
    </button>
  );
}

/** Un medidor del pie: título, cifra principal y barras. */
function Medidor({ titulo, cifra, children, onClick }: { titulo: string; cifra: string; children: React.ReactNode; onClick?: () => void }) {
  return (
    <button type="button" className="medidor" onClick={onClick}>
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
  const { foto, error } = useKLab();
  const ve = (r: Ruta) => {
    ir(r);
    cerrar();
  };
  const g = foto?.gpu?.medidor?.gpu;
  const sis = foto?.sistema;
  const malEntorno = foto?.entorno.filter((c) => c.resultado === "Mal").length ?? 0;
  const pausa = foto?.gpu?.bloqueo;
  const cats = foto?.categorias ?? [];
  const nuevas = conNovedades(foto?.programas ?? []) + (foto ? modelosPendientes(foto.modelos) : 0);

  // Con algo en marcha o recién acabado, la entrada lleva a esa prueba; si ya se está en ella, a todas.
  const enSandbox = foto?.sandbox ?? null;
  const prueba = enSandbox && ruta.pagina === "sandbox" && ruta.id === enSandbox.prueba && enSandbox.va == null ? null : enSandbox;
  const bajando = [...Object.values(foto?.modelos.trabajos ?? {}), ...(foto?.programas ?? []).flatMap((p) => p.trabajo ?? [])].filter((t) => t.fin === null).length;
  const va = foto && cuantoVa(foto.modelos);
  const malas = (foto?.modelos.descargas.length ?? 0) + Object.values(foto?.modelos.trabajos ?? {}).filter((t) => t.fin !== null && !t.bien).length;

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
      <div className="marca-fila">
        <button type="button" className="marca" onClick={() => ve({ pagina: "resumen" })}>
          <img src="/icono.png" alt="" />
          <div>
            <strong>K-Lab</strong>
            <small>Laboratorio de IA</small>
          </div>
        </button>
        {foto?.gpu && <PausaLateral gpu={foto.gpu} />}
      </div>

      <nav className="nav-lista">
        <Enlace activo={ruta.pagina === "resumen"} onClick={() => ve({ pagina: "resumen" })} icono={LayoutDashboard} cuenta={nuevas ? `${nuevas} ↓` : undefined}>
          Resumen
        </Enlace>
        <Enlace activo={ruta.pagina === "novedades"} onClick={() => ve({ pagina: "novedades" })} icono={Newspaper} color="#fb7185">
          Novedades
        </Enlace>
        <Enlace activo={ruta.pagina === "sandbox"} onClick={() => ve(prueba && !(ruta.pagina === "sandbox" && ruta.id === prueba.prueba) ? { pagina: "sandbox", id: prueba.prueba } : { pagina: "sandbox" })} icono={FlaskConical} color="#c084fc" cuenta={prueba ? (prueba.va != null ? `${Math.floor(prueba.va)} %` : "listo") : undefined} lista={!!prueba && prueba.va == null} progreso={prueba?.va}>
          Sandbox
        </Enlace>
        <Enlace activo={ruta.pagina === "descargas"} onClick={() => ve({ pagina: "descargas" })} icono={Download} color="#60a5fa" cuenta={va != null ? `${Math.floor(va)} %` : bajando || malas ? String(bajando || malas) : undefined} alerta={!bajando && malas > 0} progreso={va}>
          Descargas
        </Enlace>

        <div className="nav-grupo">Programas</div>
        {cats.map(enlaceCategoria)}

        <div className="nav-grupo">Sistema</div>
        <Enlace activo={ruta.pagina === "rendimiento"} onClick={() => ve({ pagina: "rendimiento" })} icono={Gauge} color="#f59e5b" cuenta={pausa ? "pausa" : undefined} alerta={!!pausa}>
          Rendimiento
        </Enlace>
        <Enlace activo={ruta.pagina === "modelos"} onClick={() => ve({ pagina: "modelos" })} icono={Boxes} color="#2dd4bf">
          Modelos
        </Enlace>
        <Enlace activo={ruta.pagina === "entorno"} onClick={() => ve({ pagina: "entorno" })} icono={ShieldCheck} color="#34d399" cuenta={malEntorno ? String(malEntorno) : undefined} alerta={malEntorno > 0}>
          Entorno
        </Enlace>
        <Enlace activo={ruta.pagina === "ajustes"} onClick={() => ve({ pagina: "ajustes" })} icono={Settings} color="#94a3b8">
          Ajustes
        </Enlace>

      </nav>

      <div className="lateral-pie">
        {sis && (
          <Medidor titulo="CPU" cifra={porcentaje(sis.cpu_suave)} onClick={() => ve({ pagina: "rendimiento" })}>
            <Barra valor={sis.cpu_suave} total={100} alto={4} />
            <Linea texto="RAM" valor={sis.ram_usada_mb} total={sis.ram_total_mb} detalle={`${memoria(sis.ram_usada_mb)} / ${memoria(sis.ram_total_mb)}`} />
            <div className="medidor-fila tenue">
              <span>Swap</span>
              <span>{memoria(sis.swap_usada_mb)}</span>
            </div>
          </Medidor>
        )}
        {g ? (
          <Medidor titulo="GPU" cifra={porcentaje(g.uso_suave)} onClick={() => ve({ pagina: "rendimiento" })}>
            <Barra valor={g.uso_suave} total={100} alto={4} />
            <Linea texto="VRAM" valor={g.usada} total={g.total} detalle={`${memoria(g.usada)} / ${memoria(g.total)}`} />
            <div className="medidor-fila tenue">
              <span>{g.temp} °C</span>
              <span>{Math.round(g.w)} W</span>
            </div>
          </Medidor>
        ) : (
          <div className="medidor tenue">GPU: sin datos</div>
        )}
        {foto && <UsaGrafica foto={foto} onClick={() => ve({ pagina: "rendimiento" })} />}
        <div className={error ? "conexion mal" : "conexion"}>
          {error ? <WifiOff size={13} /> : enVentana ? <Monitor size={13} /> : desdeFuera ? <Globe size={13} /> : <Wifi size={13} />}
          <span className="conexion-texto">{error ? "Sin conexión con K-Lab" : enVentana ? "Aplicación de escritorio" : desdeFuera ? `Desde fuera · ${location.host}` : `Red · ${location.host}`}</span>
          {foto && <span className="version">v{foto.version}</span>}
        </div>
      </div>
    </aside>
  );
}
