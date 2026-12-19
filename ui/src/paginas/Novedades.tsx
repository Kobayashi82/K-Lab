import { AlertTriangle, AudioLines, Box, Check, Ear, ExternalLink, Eye, EyeOff, Heart, Image, KeyRound, MessageSquareText, Music, Newspaper, Pause, PersonStanding, Play, RefreshCw, Scan, Search, SearchX, Star, Video, Wrench, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "../api";
import type { Noticia, NoticiasDe } from "../api";
import CajaTexto from "../componentes/CajaTexto";
import { Boton, Filtro, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";
import { bytes, hace, plural } from "../formato";

const VISITA = "klab:novedades-visita";
const TODO_LO_NO = "klab:novedades-no-cabe";
/** Las que se ven de cada categoría en «Todo». */
const DE_CADA = 6;
const CADA = 5000;

/** El icono de cada categoría, con los colores de las páginas de K-Lab. */
const ICONOS: Record<string, [LucideIcon, string]> = {
  Texto: [MessageSquareText, "#8b7cf6"],
  Multimodal: [Eye, "#c084fc"],
  Imagen: [Image, "#f59e5b"],
  Vídeo: [Video, "#fb7185"],
  "Texto a voz": [AudioLines, "#38bdf8"],
  "Voz a texto": [Ear, "#22d3ee"],
  "Música y sonido": [Music, "#ec6fa8"],
  "3D": [Box, "#2dd4bf"],
  "Pose y movimiento": [PersonStanding, "#facc15"],
  "Segmentación y profundidad": [Scan, "#34d399"],
  Herramientas: [Wrench, "#94a3b8"],
};

const ABIERTAS = /^(apache|mit|bsd|isc|cc0|cc-by-4|cc-by-sa|gpl|agpl|lgpl|mpl|unlicense|openmdw|zlib|wtfpl)/;
const CABE: Record<string, { texto: string; clase: string; titulo: string }> = {
  gpu: { texto: "cabe en la gráfica", clase: "chip-verde", titulo: "Su pieza más grande cabe en los 12 GB" },
  ram: { texto: "cabe con la RAM", clase: "chip-ambar", titulo: "No cabe entero en la gráfica: parte va a la RAM, y es más lento" },
  no: { texto: "no cabe", clase: "chip-rojo", titulo: "Ocupa más que la gráfica y la RAM juntas" },
};
const TIPO: Record<string, string> = { "fine-tune": "ajuste de otro", component: "complemento", tool: "programa" };

const direccion = (repo: string, github = false) => (github ? `https://github.com/${repo}` : `https://huggingface.co/${repo}`);
const dia = (f: string) => new Date(`${f}T12:00:00`).toLocaleDateString("es-ES", { day: "numeric", month: "short" });

function licencia(l: string | null): { texto: string; clase: string; titulo: string } {
  if (!l) return { texto: "sin licencia", clase: "chip-gris", titulo: "Su página no dice qué licencia tiene" };
  if (ABIERTAS.test(l)) return { texto: l, clase: "chip-gris", titulo: "Licencia abierta" };
  if (l.includes("-nc") || l.includes("noncommercial")) return { texto: "no comercial", clase: "chip-gris", titulo: `${l}: para uso personal, sí` };
  return { texto: "licencia propia", clase: "chip-gris", titulo: l === "other" ? "Tiene su propia licencia: está en su página" : l };
}

function Tarjeta({ n, nueva }: { n: Noticia; nueva: boolean }) {
  const [autor, nombre] = n.repo.split("/");
  const cabe = n.cabe ? CABE[n.cabe] : null;
  const lic = licencia(n.licencia);
  return (
    <article className="noticia">
      <header>
        <a href={direccion(n.repo, n.github)} target="_blank" rel="noopener noreferrer" title={`Verlo en ${n.github ? "GitHub" : "Hugging Face"}`}>
          {nombre} <ExternalLink size={12} />
        </a>
        {nueva && <span className="chip">nuevo</span>}
        {n.tengo && (
          <span className="chip chip-verde">
            <Check size={11} /> lo tienes
          </span>
        )}
      </header>
      <small className="noticia-datos">
        <span>{autor}</span>
        <span>{dia(n.fecha)}</span>
        <span title={n.github ? "Estrellas en GitHub" : "Me gusta en Hugging Face"}>
          {n.github ? <Star size={11} /> : <Heart size={11} />} {n.gusta.toLocaleString("es-ES")}
        </span>
      </small>
      {n.resumen ? <p lang="en">{n.resumen}</p> : <p className="tenue">{n.intentos >= 3 ? "Sin resumen: su página no se puede leer o no explica nada." : "Resumen pendiente: se escribe cuando la gráfica está libre."}</p>}
      <footer>
        {cabe && (
          <span className={`chip ${cabe.clase}`} title={`${cabe.titulo}. Es un cálculo por tamaño, sin probarlo`}>
            {n.bytes ? `≈ ${bytes(n.bytes)} · ` : ""}
            {cabe.texto}
          </span>
        )}
        {n.tipo && TIPO[n.tipo] && <span className="chip chip-gris">{TIPO[n.tipo]}</span>}
        <span className={`chip ${lic.clase}`} title={lic.titulo}>
          {lic.texto}
        </span>
        {n.pide_cuenta && (
          <span className="chip chip-gris" title="Para bajarlo hay que aceptar sus condiciones con una cuenta de Hugging Face">
            <KeyRound size={11} /> con cuenta
          </span>
        )}
        {n.variantes.slice(0, 4).map((v) => (
          <a key={v.repo} className="noticia-variante" href={direccion(v.repo)} target="_blank" rel="noopener noreferrer" title={v.repo}>
            {v.tipo}
          </a>
        ))}
      </footer>
    </article>
  );
}

/** Los modelos y herramientas que van saliendo, por categorías, con un resumen y si caben en este equipo. */
export default function Novedades() {
  const { hacer } = useKLab();
  const [d, setD] = useState<NoticiasDe | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cual, setCual] = useState<string | null>(null);
  const [buscar, setBuscar] = useState("");
  const [porFecha, setPorFecha] = useState(false);
  const [verNo, setVerNo] = useState(() => localStorage.getItem(TODO_LO_NO) === "1");
  // Lo que ha salido desde la última vez que se abrió la página (en este navegador).
  const [visita] = useState(() => Number(localStorage.getItem(VISITA) ?? 0));

  const cargar = useCallback(
    () =>
      api.noticias().then(
        (x) => (setD(x), setError(null)),
        (e) => setError(String((e as Error).message ?? e)),
      ),
    [],
  );
  useEffect(() => {
    cargar();
    localStorage.setItem(VISITA, String(Date.now() / 1000));
    const t = setInterval(() => document.visibilityState === "visible" && cargar(), CADA);
    return () => clearInterval(t);
  }, [cargar]);

  const t = buscar.trim().toLowerCase();
  const grupos = useMemo(() => {
    const vale = (n: Noticia) => (verNo || n.cabe !== "no") && (!t || `${n.repo} ${n.resumen ?? ""}`.toLowerCase().includes(t));
    return (d?.categorias ?? []).map((c) => ({
      nombre: c,
      lista: (d?.lista ?? []).filter((n) => n.categoria === c && vale(n)).sort((a, b) => (porFecha ? b.fecha.localeCompare(a.fecha) : b.tendencia - a.tendencia)),
    }));
  }, [d, t, verNo, porFecha]);

  if (!d) return <Vacio icono={Newspaper} titulo={error ? "No se pudieron leer las novedades" : "Cargando…"} texto={error ?? undefined} />;
  const total = grupos.reduce((s, g) => s + g.lista.length, 0);
  const vistos = grupos.filter((g) => g.lista.length && (!cual || g.nombre === cual));

  return (
    <div className="pagina">
      <div className="filtros">
        <Filtro activo={!cual} icono={Newspaper} onClick={() => setCual(null)}>
          Todo · {total}
        </Filtro>
        {grupos
          .filter((g) => g.lista.length)
          .map((g) => (
            <Filtro key={g.nombre} activo={cual === g.nombre} icono={ICONOS[g.nombre]?.[0] ?? Newspaper} color={ICONOS[g.nombre]?.[1]} onClick={() => setCual(g.nombre)}>
              {g.nombre} · {g.lista.length}
            </Filtro>
          ))}
      </div>
      <div className="mod-barra">
        <CajaTexto icono={Search} valor={buscar} onValor={setBuscar} placeholder="Buscar en las novedades" spellCheck={false} />
        <span className="tenue">
          {d.buscando ? "Buscando…" : d.cuando ? `Actualizado hace ${hace(d.cuando)}` : "Aún no se ha buscado"}
          {d.sin_resumen > 0 && ` · ${d.pausa ? "resúmenes en pausa, faltan" : d.resumiendo ? "escribiendo resúmenes, faltan" : "sin resumen,"} ${d.sin_resumen}`}
        </span>
        {(d.pausa || d.sin_resumen > 0) && (
          <Boton
            icono={d.pausa ? Play : Pause}
            pequeno
            tipo={d.pausa ? "normal" : "fantasma"}
            onClick={() => hacer("No se pudo cambiar", () => api.noticiasPausa(!d.pausa)).then(cargar)}
            title={d.pausa ? "Seguir escribiendo resúmenes" : "Parar los resúmenes hasta que los reanudes. El que se está escribiendo se acaba"}
          />
        )}
        {d.errores.length > 0 && (
          <span className="ambar" title={d.errores.join("\n")}>
            <AlertTriangle size={14} /> {plural(d.errores.length, "consulta ha fallado", "consultas han fallado")}
          </span>
        )}
        <span className="hueco" />
        <div className="segmentos">
          <button type="button" className={porFecha ? "" : "activo"} onClick={() => setPorFecha(false)}>
            Lo más seguido
          </button>
          <button type="button" className={porFecha ? "activo" : ""} onClick={() => setPorFecha(true)}>
            Lo último
          </button>
        </div>
        <Boton
          icono={EyeOff}
          pequeno
          tipo={verNo ? "fantasma" : "normal"}
          onClick={() => {
            localStorage.setItem(TODO_LO_NO, verNo ? "0" : "1");
            setVerNo(!verNo);
          }}
          title={verNo ? "Esconder lo que no cabe en este equipo" : "Se esconde lo que no cabe en este equipo: pulsa para verlo"}
        />
        <button type="button" className="btn btn-fantasma btn-icono btn-peq nov-mirar" disabled={d.buscando} onClick={() => hacer("No se pudo buscar", () => api.noticiasBuscar()).then(cargar)} title={d.buscando ? "Buscando…" : "Buscar ahora (se hace solo una vez al día)"} aria-label="Buscar novedades ahora">
          <RefreshCw size={15} className={d.buscando ? "girar" : undefined} />
        </button>
      </div>
      {!vistos.length && <Vacio icono={t ? SearchX : Newspaper} titulo={t ? "Nada coincide" : d.buscando ? "Buscando novedades…" : "Todavía no hay novedades"} texto={d.buscando ? "Tarda un par de minutos." : undefined} />}
      {vistos.map((g) => (
        <section key={g.nombre} className="noticias-grupo">
          <header>
            <h3>{g.nombre}</h3>
            {!cual && g.lista.length > DE_CADA && (
              <button type="button" className="enlace" onClick={() => setCual(g.nombre)}>
                Ver las {g.lista.length}
              </button>
            )}
          </header>
          <div className="noticias">
            {g.lista.slice(0, cual || t ? undefined : DE_CADA).map((n) => (
              <Tarjeta key={n.repo} n={n} nueva={visita > 0 && n.visto > visita} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
