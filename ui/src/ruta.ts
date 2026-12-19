// Navegación por el hash (#/resumen, #/categoria/Audio, #/web/open-webui, ?p=ace-step para su ficha...): funciona igual en la ventana y en
// el navegador, y el botón «atrás» del navegador hace lo que se espera.
import { useEffect, useState } from "react";

export type Ruta =
  | { pagina: "resumen" }
  | { pagina: "categoria"; categoria: string }
  | { pagina: "novedades" }
  | { pagina: "descargas" }
  | { pagina: "rendimiento" }
  | { pagina: "entorno" }
  /** `de`: solo los de un programa, o «nadie». */
  | { pagina: "modelos"; de?: string }
  | { pagina: "ajustes" }
  /** `id`: una prueba. */
  | { pagina: "sandbox"; id?: string }
  | { pagina: "web"; id: string }
  | { pagina: "buscar"; texto: string };

export function leerRuta(hash = location.hash): { ruta: Ruta; programa: string | null } {
  const [camino, consulta] = hash.replace(/^#\/?/, "").split("?");
  const partes = camino.split("/").map(decodeURIComponent);
  const programa = new URLSearchParams(consulta ?? "").get("p");
  let ruta: Ruta = { pagina: "resumen" };
  if (partes[0] === "categoria" && partes[1]) ruta = { pagina: "categoria", categoria: partes[1] };
  else if (partes[0] === "buscar") ruta = { pagina: "buscar", texto: partes[1] ?? "" };
  else if (partes[0] === "web" && partes[1]) ruta = { pagina: "web", id: partes[1] };
  else if (partes[0] === "modelos") ruta = partes[1] ? { pagina: "modelos", de: partes[1] } : { pagina: "modelos" };
  else if (partes[0] === "sandbox") ruta = partes[1] ? { pagina: "sandbox", id: partes[1] } : { pagina: "sandbox" };
  else if (partes[0] === "grafica") ruta = { pagina: "rendimiento" }; // el nombre de antes
  else if (partes[0] === "novedades" || partes[0] === "descargas" || partes[0] === "rendimiento" || partes[0] === "entorno" || partes[0] === "ajustes") ruta = { pagina: partes[0] };
  return { ruta, programa };
}

export function hashDe(r: Ruta, programa?: string | null): string {
  let h = "#/resumen";
  if (r.pagina === "categoria") h = `#/categoria/${encodeURIComponent(r.categoria)}`;
  else if (r.pagina === "buscar") h = `#/buscar/${encodeURIComponent(r.texto)}`;
  else if (r.pagina === "web") h = `#/web/${encodeURIComponent(r.id)}`;
  else if (r.pagina === "modelos" && r.de) h = `#/modelos/${encodeURIComponent(r.de)}`;
  else if (r.pagina === "sandbox" && r.id) h = `#/sandbox/${encodeURIComponent(r.id)}`;
  else if (r.pagina !== "resumen") h = `#/${r.pagina}`;
  return programa ? `${h}?p=${encodeURIComponent(programa)}` : h;
}

export function ir(r: Ruta, programa?: string | null, reemplazar = false) {
  const h = hashDe(r, programa);
  if (reemplazar) history.replaceState(null, "", h);
  else location.hash = h;
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

export function useRuta() {
  const [r, setR] = useState(leerRuta);
  useEffect(() => {
    const f = () => setR(leerRuta());
    window.addEventListener("hashchange", f);
    return () => window.removeEventListener("hashchange", f);
  }, []);
  return r;
}
