import { AppWindow, Globe, PowerOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { urlWeb } from "../api";
import { idDePestana, useKLab } from "../estado";
import { BotonMarcha, Vacio } from "./comunes";

/** Pide a una pestaña (por su clave) que vuelva a cargar su web. */
export function recargarPestana(clave: string) {
  window.dispatchEvent(new CustomEvent("klab:recargar", { detail: clave }));
}

/**
 * La web de cada programa abierto en una pestaña de K-Lab. Todas siguen cargadas aunque no se vean, para no perder lo
 * que se estaba haciendo en ellas al cambiar de página.
 */
export default function Pestanas({ activa }: { activa: string | null }) {
  const { pestanas } = useKLab();
  if (!pestanas.length) return null;
  return (
    <div className={activa ? "vistas-web visible" : "vistas-web"}>
      {pestanas.map((clave) => (
        <VistaWeb key={clave} clave={clave} visible={activa === clave} />
      ))}
    </div>
  );
}

function VistaWeb({ clave, visible }: { clave: string; visible: boolean }) {
  const { foto, enCurso } = useKLab();
  const p = foto?.programas.find((x) => x.id === idDePestana(clave));
  // Lista cuando el puerto de su web escucha, no solo con el proceso en marcha: ComfyUI, por ejemplo, tarda unos
  // segundos en abrirlo, y cargarla antes deja la pestaña en «conexión rechazada».
  const puertoWeb = p?.web ? Number(new URL(p.web).port || 80) : 0;
  const encendido = !!p?.ahora.encendido && (!puertoWeb || p.pasarela?.puerto === puertoWeb || p.ahora.puertos.includes(puertoWeb));
  const [vuelta, setVuelta] = useState(0);
  const antes = useRef(encendido);

  // Al quedar lista, se carga otra vez por si la primera vez pilló el puerto aún cerrado.
  useEffect(() => {
    if (encendido && !antes.current) {
      const t = setTimeout(() => setVuelta((n) => n + 1), 500);
      antes.current = encendido;
      return () => clearTimeout(t);
    }
    antes.current = encendido;
  }, [encendido]);

  useEffect(() => {
    const f = (e: Event) => (e as CustomEvent<string>).detail === clave && setVuelta((n) => n + 1);
    window.addEventListener("klab:recargar", f);
    return () => window.removeEventListener("klab:recargar", f);
  }, [clave]);

  if (!p) return <div className="vista-web" hidden={!visible} />;
  const url = urlWeb(p);
  const arrancando = !!enCurso[p.id] || p.ahora.encendido;
  return (
    <div className="vista-web" hidden={!visible}>
      {!url ? (
        <Vacio icono={Globe} titulo={`La web de ${p.nombre} no se ve desde fuera de casa`} texto="Solo se abre desde el PC o desde la red de casa." />
      ) : !encendido ? (
        <div className="vista-apagada">
          <Vacio icono={arrancando ? AppWindow : PowerOff} titulo={arrancando ? `${p.nombre} está arrancando…` : `${p.nombre} está apagado`} texto={arrancando ? "La web se abrirá aquí en cuanto responda." : "Arráncalo y su web se abrirá aquí."} />
          {!arrancando && <BotonMarcha p={p} />}
        </div>
      ) : (
        <iframe key={vuelta} src={url} title={p.nombre} allow="clipboard-read; clipboard-write; microphone; autoplay; fullscreen" />
      )}
    </div>
  );
}
