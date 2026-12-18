import { PackageOpen, SearchX } from "lucide-react";
import { useState } from "react";
import { categoria } from "../categorias";
import { Vacio } from "../componentes/comunes";
import ListaProgramas from "../componentes/ListaProgramas";
import { useKLab } from "../estado";
import type { Ruta } from "../ruta";

type Filtro = "todos" | "encendidos" | "apagados";

export default function Categoria({ ruta }: { ruta: Extract<Ruta, { pagina: "categoria" | "buscar" }> }) {
  const { foto } = useKLab();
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
      {!buscando && <p className="pagina-texto">{categoria(ruta.categoria).texto}</p>}
      {total > 0 && (
        <div className="filtros">
          {(["todos", "encendidos", "apagados"] as Filtro[]).map((f) => (
            <button key={f} type="button" className={filtro === f ? "filtro activo" : "filtro"} onClick={() => setFiltro(f)}>
              {f === "todos" ? `Todos · ${total}` : f === "encendidos" ? `En marcha · ${encendidos}` : `Apagados · ${total - encendidos}`}
            </button>
          ))}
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
      ) : (
        <ListaProgramas programas={lista} ruta={ruta} conCategoria={buscando} />
      )}
    </div>
  );
}
