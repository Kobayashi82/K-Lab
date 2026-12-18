import { Gauge, LayoutDashboard, Search, Settings, ShieldCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { categoria } from "./categorias";
import Avisos from "./componentes/Avisos";
import Cabecera from "./componentes/Cabecera";
import FichaPrograma from "./componentes/FichaPrograma";
import Lateral from "./componentes/Lateral";
import { Proveedor, useKLab } from "./estado";
import { plural } from "./formato";
import Ajustes from "./paginas/Ajustes";
import Categoria from "./paginas/Categoria";
import Entorno from "./paginas/Entorno";
import Grafica from "./paginas/Grafica";
import Resumen from "./paginas/Resumen";
import { useRuta, type Ruta } from "./ruta";

function Encabezado({ ruta, abrirLateral }: { ruta: Ruta; abrirLateral: () => void }) {
  const { foto } = useKLab();
  const caja = (Icono: React.ComponentType<{ size?: number }>, color = "var(--acento)") => (
    <span className="titulo-icono" style={{ "--c": color } as React.CSSProperties}>
      <Icono size={20} />
    </span>
  );
  if (ruta.pagina === "categoria") {
    const meta = categoria(ruta.categoria);
    const de = foto?.programas.filter((p) => p.categoria === ruta.categoria) ?? [];
    const n = de.filter((p) => p.ahora.encendido).length;
    return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo={ruta.categoria} icono={caja(meta.icono, meta.color)} subtitulo={de.length ? `${plural(de.length, "programa", "programas")} · ${n} en marcha` : "Vacía"} />;
  }
  if (ruta.pagina === "buscar") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Buscar" icono={caja(Search)} subtitulo={`«${ruta.texto}»`} />;
  if (ruta.pagina === "grafica") {
    const g = foto?.gpu?.medidor?.gpu;
    return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Gráfica" icono={caja(Gauge, "#f59e5b")} subtitulo={g ? `${g.nombre} · turnos de GPU Swap` : "Turnos de GPU Swap"} />;
  }
  if (ruta.pagina === "entorno") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Entorno" icono={caja(ShieldCheck, "#34d399")} subtitulo="Junctions, variables y ajustes que K-Lab mantiene" />;
  if (ruta.pagina === "ajustes") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Ajustes" icono={caja(Settings, "#94a3b8")} />;
  const marcha = foto?.programas.filter((p) => p.ahora.encendido).length ?? 0;
  return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Resumen" icono={caja(LayoutDashboard)} subtitulo={foto ? `${plural(marcha, "programa en marcha", "programas en marcha")} de ${foto.programas.length}` : "Cargando…"} />;
}

function Contenido() {
  const { ruta, programa } = useRuta();
  const { foto, error } = useKLab();
  const [lateral, setLateral] = useState(false);

  useEffect(() => {
    const titulo = ruta.pagina === "categoria" ? ruta.categoria : { resumen: "Resumen", grafica: "Gráfica", entorno: "Entorno", ajustes: "Ajustes", buscar: "Buscar" }[ruta.pagina];
    document.title = `${titulo} · K-Lab`;
  }, [ruta]);

  return (
    <div className="app">
      <Lateral ruta={ruta} abierto={lateral} cerrar={() => setLateral(false)} />
      {lateral && <div className="velo-lateral" onClick={() => setLateral(false)} />}
      <div className="principal">
        <Encabezado ruta={ruta} abrirLateral={() => setLateral(true)} />
        {error && <div className="banda-error">No se puede hablar con K-Lab: {error}. Se reintenta solo.</div>}
        {foto?.errores.length ? <div className="banda-error">{foto.errores.join(" · ")}</div> : null}
        <main className="contenido">
          {!foto ? (
            <div className="cargando">
              <span className="girador" />
            </div>
          ) : ruta.pagina === "categoria" || ruta.pagina === "buscar" ? (
            <Categoria ruta={ruta} />
          ) : ruta.pagina === "grafica" ? (
            <Grafica />
          ) : ruta.pagina === "entorno" ? (
            <Entorno />
          ) : ruta.pagina === "ajustes" ? (
            <Ajustes />
          ) : (
            <Resumen />
          )}
        </main>
      </div>
      {programa && <FichaPrograma id={programa} ruta={ruta} />}
      <Avisos />
    </div>
  );
}

export default function App() {
  return (
    <Proveedor>
      <Contenido />
    </Proveedor>
  );
}
