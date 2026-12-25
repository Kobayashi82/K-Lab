import { Boxes, Copy, Download, ExternalLink, FlaskConical, Gauge, LayoutDashboard, Newspaper, PanelRight, RotateCw, Search, Settings, ShieldCheck, X } from "lucide-react";
import * as api from "./api";
import { urlWeb } from "./api";
import { useEffect, useRef, useState } from "react";
import { categoria } from "./categorias";
import AvisoEntorno from "./componentes/AvisoEntorno";
import Avisos from "./componentes/Avisos";
import BarraPestanas from "./componentes/BarraPestanas";
import Cabecera from "./componentes/Cabecera";
import { Avatar, Boton } from "./componentes/comunes";
import Fallos from "./componentes/Fallos";
import FichaPrograma from "./componentes/FichaPrograma";
import { PreguntaHueco, VentanaHueco } from "./componentes/Hueco";
import MenuTexto from "./componentes/MenuTexto";
import Lateral from "./componentes/Lateral";
import Pestanas, { recargarPestana } from "./componentes/Pestanas";
import Tooltips from "./componentes/Tooltips";
import { idDePestana, Proveedor, useKLab } from "./estado";
import { plural } from "./formato";
import { masNueva, versionApp } from "./movil";
import Ajustes from "./paginas/Ajustes";
import Aviso from "./paginas/Aviso";
import Categoria from "./paginas/Categoria";
import Descargas from "./paginas/Descargas";
import Entorno from "./paginas/Entorno";
import Modelos from "./paginas/Modelos";
import Novedades from "./paginas/Novedades";
import Rendimiento from "./paginas/Rendimiento";
import Resumen from "./paginas/Resumen";
import Sandbox from "./paginas/Sandbox";
import { ir, useRuta, type Ruta } from "./ruta";

function Encabezado({ ruta, abrirLateral }: { ruta: Ruta; abrirLateral: () => void }) {
  const { foto, abrirWeb, cerrarPestana, duplicarPestana } = useKLab();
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
  if (ruta.pagina === "web") {
    const p = foto?.programas.find((x) => x.id === idDePestana(ruta.id));
    if (!p) return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo={idDePestana(ruta.id)} />;
    const url = urlWeb(p);
    return (
      <Cabecera
        ruta={ruta}
        abrirLateral={abrirLateral}
        titulo={p.nombre}
        icono={<Avatar p={p} />}
        subtitulo={url ?? "Sin dirección desde fuera de casa"}
        acciones={
          <>
            <Boton icono={RotateCw} tipo="fantasma" pequeno onClick={() => recargarPestana(ruta.id)} title="Volver a cargar" disabled={!p.ahora.encendido} />
            <Boton icono={Copy} tipo="fantasma" pequeno onClick={() => duplicarPestana(ruta.id)} title="Duplicar la pestaña" />
            <Boton icono={ExternalLink} tipo="fantasma" pequeno onClick={() => abrirWeb(p)} title="Abrir en el navegador" disabled={!p.ahora.encendido || !url} />
            <Boton icono={PanelRight} tipo="fantasma" pequeno onClick={() => ir(ruta, p.id)} title="Ficha" />
            <Boton icono={X} tipo="fantasma" pequeno onClick={() => cerrarPestana(ruta.id)} title="Cerrar la pestaña" />
          </>
        }
      />
    );
  }
  if (ruta.pagina === "buscar") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Buscar" icono={caja(Search)} subtitulo={`«${ruta.texto}»`} />;
  if (ruta.pagina === "novedades") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Novedades" icono={caja(Newspaper, "#fb7185")} subtitulo="Modelos y herramientas que van saliendo para usar en este PC" />;
  if (ruta.pagina === "rendimiento") {
    const g = foto?.gpu?.medidor?.gpu;
    return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Rendimiento" icono={caja(Gauge, "#f59e5b")} subtitulo={g ? `CPU, RAM y ${g.nombre}` : "CPU, RAM y gráfica"} />;
  }
  if (ruta.pagina === "modelos") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Modelos" icono={caja(Boxes, "#2dd4bf")} subtitulo="Cuáles hay, qué ocupan y quién los usa" />;
  if (ruta.pagina === "sandbox") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Sandbox" icono={caja(FlaskConical, "#c084fc")} subtitulo="Comparar modelos con las mismas pruebas" />;
  if (ruta.pagina === "descargas") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Descargas" icono={caja(Download, "#60a5fa")} subtitulo="Lo que se está bajando y cómo va" />;
  if (ruta.pagina === "entorno") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Entorno" icono={caja(ShieldCheck, "#34d399")} subtitulo="Junctions, variables, ajustes de otros programas y cortafuegos" />;
  if (ruta.pagina === "ajustes") return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Ajustes" icono={caja(Settings, "#94a3b8")} />;
  const marcha = foto?.programas.filter((p) => p.ahora.encendido).length ?? 0;
  return <Cabecera ruta={ruta} abrirLateral={abrirLateral} titulo="Resumen" icono={caja(LayoutDashboard)} subtitulo={foto ? `${plural(foto.programas.length, "programa", "programas")} · ${marcha} en marcha` : "Cargando…"} />;
}

/** Desde cuántos segundos se dice que lo que se ve no es de ahora. */
const ATRASADA = 15;

function Contenido() {
  const { ruta, programa } = useRuta();
  const { foto, error, avisar, vieja } = useKLab();
  const [lateral, setLateral] = useState(false);
  // Dentro de la app de Android: si en el PC hay una más nueva, lo dice al abrirla.
  useEffect(() => {
    if (versionApp) api.appAndroid().then((a) => a && masNueva(a.version, versionApp!) && avisar("info", `Hay una app nueva, la ${a.version}`, "Se descarga en Ajustes, en Acceso."), () => {});
  }, [avisar]);
  // La última página de K-Lab (no de una pestaña), para volver a ella desde la barra de pestañas.
  const volver = useRef<Ruta>({ pagina: "resumen" });
  if (ruta.pagina !== "web") volver.current = ruta;

  useEffect(() => {
    const titulo =
      ruta.pagina === "categoria" ? ruta.categoria : ruta.pagina === "web" ? (foto?.programas.find((p) => p.id === idDePestana(ruta.id))?.nombre ?? ruta.id) : { resumen: "Resumen", novedades: "Novedades", rendimiento: "Rendimiento", modelos: "Modelos", sandbox: "Sandbox", descargas: "Descargas", entorno: "Entorno", ajustes: "Ajustes", buscar: "Buscar" }[ruta.pagina];
    document.title = `${titulo} · K-Lab`;
  }, [ruta, foto]);

  return (
    <div className="app">
      <Lateral ruta={ruta} abierto={lateral} cerrar={() => setLateral(false)} />
      {lateral && <div className="velo-lateral" onClick={() => setLateral(false)} />}
      <div className="principal">
        <BarraPestanas ruta={ruta} volver={volver.current} />
        <Encabezado ruta={ruta} abrirLateral={() => setLateral(true)} />
        {error && <div className="banda-error">{error} Se reintenta solo.</div>}
        {!error && (foto?.hace_s ?? 0) >= ATRASADA && <div className="banda-nueva">El PC está muy ocupado: lo que se ve es de hace {foto?.hace_s} s.</div>}
        {vieja && !error && (
          <div className="banda-nueva">
            K-Lab se ha actualizado.
            <Boton icono={RotateCw} pequeno onClick={() => location.reload()}>
              Recargar
            </Boton>
          </div>
        )}
        {foto?.errores.length ? (
          <details className="banda-error">
            <summary>{foto.errores.length === 1 ? "Un manifiesto no se puede leer" : `${foto.errores.length} manifiestos no se pueden leer`}: esos programas no salen</summary>
            {foto.errores.map((e) => (
              <pre key={e}>{e.trim()}</pre>
            ))}
          </details>
        ) : null}
        {/* En Entorno y en el Resumen ya se ve, en la propia página. */}
        {ruta.pagina !== "web" && ruta.pagina !== "entorno" && ruta.pagina !== "resumen" && <AvisoEntorno />}
        <Pestanas activa={ruta.pagina === "web" ? ruta.id : null} />
        <main className="contenido" hidden={ruta.pagina === "web"}>
          {/* Con otra clave en cada página: si una falla, las demás no. */}
          <Fallos key={ruta.pagina}>
            {!foto ? (
              <div className="cargando">
                <span className="girador" />
              </div>
            ) : ruta.pagina === "categoria" || ruta.pagina === "buscar" ? (
              <Categoria ruta={ruta} />
            ) : ruta.pagina === "novedades" ? (
              <Novedades />
            ) : ruta.pagina === "rendimiento" ? (
              <Rendimiento />
            ) : ruta.pagina === "modelos" ? (
              <Modelos ruta={ruta} />
            ) : ruta.pagina === "sandbox" ? (
              <Sandbox ruta={ruta} />
            ) : ruta.pagina === "descargas" ? (
              <Descargas />
            ) : ruta.pagina === "entorno" ? (
              <Entorno />
            ) : ruta.pagina === "web" ? null : ruta.pagina === "ajustes" ? (
              <Ajustes />
            ) : (
              <Resumen />
            )}
          </Fallos>
        </main>
      </div>
      {programa && (
        <Fallos key={programa}>
          <FichaPrograma id={programa} ruta={ruta} />
        </Fallos>
      )}
      <PreguntaHueco />
      <Avisos />
      <MenuTexto />
      <Tooltips />
    </div>
  );
}

export default function App() {
  // Las ventanitas del PC (la cuenta atrás de un turno, hacer sitio): solo eso, sin el resto de la interfaz.
  const q = new URLSearchParams(location.search);
  if (q.has("aviso")) return <Aviso id={Number(q.get("aviso"))} segundos={Number(q.get("s")) || 10} quien={q.get("quien") || "Un programa"} />;
  if (q.has("hueco")) return <VentanaHueco id={Number(q.get("hueco"))} />;
  return (
    <Proveedor>
      <Contenido />
    </Proveedor>
  );
}
