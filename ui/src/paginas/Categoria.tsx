import { AudioLines, CirclePlay, CircleStop, Ear, LayoutGrid, PackageOpen, SearchX } from "lucide-react";
import { useState } from "react";
import { categoria } from "../categorias";
import * as api from "../api";
import { Filtro as BotonFiltro, Vacio } from "../componentes/comunes";
import Editable from "../componentes/Editable";
import ListaProgramas from "../componentes/ListaProgramas";
import { useKLab } from "../estado";
import type { Ruta } from "../ruta";

/** Los de voz, en dos apartados: unos hablan y otros escriben lo que oyen. */
const DE_VOZ = [
  { hace: "hablar", titulo: "Texto a voz", icono: AudioLines, color: "#38bdf8" },
  { hace: "oir", titulo: "Voz a texto", icono: Ear, color: "#22d3ee" },
] as const;

type Filtro = "todos" | "encendidos" | "apagados";

export default function Categoria({ ruta }: { ruta: Extract<Ruta, { pagina: "categoria" | "buscar" }> }) {
  const { foto, hacer, refrescar } = useKLab();
  const [filtro, setFiltro] = useState<Filtro>("todos");
  if (!foto) return null;
  const buscando = ruta.pagina === "buscar";
  const texto = buscando ? ruta.texto.trim().toLowerCase() : "";
  let lista = buscando
    ? foto.programas.filter((p) => [p.nombre, p.descripcion, p.categoria, p.id, ...p.gpu].some((x) => x.toLowerCase().includes(texto)))
    : foto.programas.filter((p) => p.categoria === ruta.categoria);
  const total = lista.length;
  const encendidos = lista.filter((p) => p.ahora.encendido).length;
  if (filtro === "encendidos") lista = lista.filter((p) => p.ahora.encendido);
  if (filtro === "apagados") lista = lista.filter((p) => !p.ahora.encendido);

  return (
    <div className="pagina">
      {!buscando && (
        <Editable
          className="pagina-texto"
          valor={foto.textos[ruta.categoria] ?? categoria(ruta.categoria).texto}
          vacio="Sin descripción"
          largo
          guardar={async (t) => {
            const ok = await hacer("No se pudo guardar el texto", () => api.textoCategoria(ruta.categoria, t));
            if (ok) refrescar();
            return ok;
          }}
          restablecer={
            foto.textos[ruta.categoria]
              ? async () => {
                  const ok = await hacer("No se pudo restablecer el texto", () => api.textoCategoria(ruta.categoria, ""));
                  if (ok) refrescar();
                  return ok;
                }
              : undefined
          }
        />
      )}
      {total > 0 && (
        <div className="filtros">
          <BotonFiltro activo={filtro === "todos"} icono={LayoutGrid} onClick={() => setFiltro("todos")}>
            Todos · {total}
          </BotonFiltro>
          <BotonFiltro activo={filtro === "encendidos"} icono={CirclePlay} color="var(--verde)" onClick={() => setFiltro("encendidos")}>
            En marcha · {encendidos}
          </BotonFiltro>
          <BotonFiltro activo={filtro === "apagados"} icono={CircleStop} color="var(--tenue)" onClick={() => setFiltro("apagados")}>
            Apagados · {total - encendidos}
          </BotonFiltro>
        </div>
      )}
      {total === 0 ? (
        buscando ? (
          <Vacio icono={SearchX} titulo={`Nada coincide con «${ruta.texto}»`} texto="Se busca en el nombre, la descripción, la categoría y los recursos de GPU." />
        ) : (
          <Vacio icono={PackageOpen} titulo="Todavía no hay programas aquí" texto="Se añaden escribiendo su manifiesto en K-Lab\programas." />
        )
      ) : lista.length === 0 ? (
        <Vacio icono={PackageOpen} titulo={filtro === "encendidos" ? "Nada en marcha" : "Todo está en marcha"} />
      ) : !buscando && lista.every((p) => p.voz) ? (
        DE_VOZ.map(({ hace, titulo, icono: Icono, color }) => {
          const suyos = lista.filter((p) => p.voz!.hace === hace);
          return (
            suyos.length > 0 && (
              <section key={hace} className="mod-grupo" style={{ "--c": color } as React.CSSProperties}>
                <header>
                  <Icono size={16} />
                  <h3>{titulo}</h3>
                </header>
                <ListaProgramas programas={suyos} ruta={ruta} />
              </section>
            )
          );
        })
      ) : (
        <ListaProgramas programas={lista} ruta={ruta} conCategoria={buscando} />
      )}
    </div>
  );
}
