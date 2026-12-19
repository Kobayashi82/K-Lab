import { AudioLines, History, Loader2, Mic, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { grabar, hayMicro, subirAudio, urlAudio } from "../audioPartida";
import { useKLab } from "../estado";
import { sinExtension } from "../imagenPartida";
import { Boton } from "./comunes";
import Guardadas from "./Guardadas";
import GuardarSiempre from "./GuardarSiempre";
import Sonido from "./Sonido";

export const esAudio = (f: File) => f.type.startsWith("audio/") || f.type.startsWith("video/");

/** El audio de un caso de transcribir, o la muestra de una voz: se elige, se arrastra o se graba. */
export default function AudioCaso({ audio, muestra = false, onAudio }: { audio?: string; muestra?: boolean; /** `texto`: lo que dice, si se sabe porque ya se había usado. */ onAudio: (nombre?: string, texto?: string) => void }) {
  const { hacer } = useKLab();
  const archivo = useRef<HTMLInputElement>(null);
  const parar = useRef<(() => Promise<Blob>) | null>(null);
  const [estado, setEstado] = useState<"" | "abriendo" | "grabando" | "subiendo">("");
  const [segundos, setSegundos] = useState(0);
  const [encima, setEncima] = useState(false);
  const [eligiendo, setEligiendo] = useState(false);

  const subir = async (f: () => Promise<Blob>) => {
    setEstado("subiendo");
    await hacer("No se pudo añadir el audio", async () => {
      const a = await f();
      onAudio(await subirAudio(a, muestra, sinExtension(a)));
    });
    setEstado("");
  };
  const meter = (l: Iterable<File>) => {
    const f = [...l].find(esAudio);
    if (f && !estado) subir(async () => f);
  };
  const acabar = () => {
    const p = parar.current;
    parar.current = null;
    if (p) subir(p);
  };
  // Si se cierra el editor o se quita el caso, el micrófono se suelta, también si aún se estaba abriendo.
  const vivo = useRef(true);
  useEffect(() => {
    vivo.current = true;
    return () => {
      vivo.current = false;
      parar.current?.();
      parar.current = null;
    };
  }, []);
  useEffect(() => {
    if (estado !== "grabando") return;
    const desde = Date.now();
    setSegundos(0);
    const t = window.setInterval(() => {
      const s = Math.floor((Date.now() - desde) / 1000);
      setSegundos(s);
      if (s >= (muestra ? 30 : 295)) acabar();
    }, 250);
    return () => window.clearInterval(t);
  }, [estado]);
  const empezar = async () => {
    setEstado("abriendo");
    const bien = await hacer("No se pudo grabar", async () => {
      const p = await grabar();
      if (vivo.current) parar.current = p;
      else p();
    });
    setEstado(bien && parar.current ? "grabando" : "");
  };

  return (
    <div
      className={encima ? "sb-audio encima" : "sb-audio"}
      onDragOver={(e) => {
        e.preventDefault();
        setEncima(true);
      }}
      onDragLeave={() => setEncima(false)}
      onDrop={(e) => {
        e.preventDefault();
        setEncima(false);
        meter(e.dataTransfer.files);
      }}
    >
      {estado === "subiendo" || estado === "abriendo" ? (
        <span className="tenue sb-audio-sube">
          <Loader2 size={15} className="girar" /> {estado === "subiendo" ? "Preparando" : "Abriendo el micrófono"}
        </span>
      ) : estado === "grabando" ? (
        <Boton icono={Square} tipo="primario" pequeno onClick={acabar}>
          Parar · {Math.floor(segundos / 60)}:{String(segundos % 60).padStart(2, "0")}
        </Boton>
      ) : audio ? (
        <>
          <Sonido src={urlAudio(audio)} />
          <Boton icono={X} tipo="fantasma" pequeno title="Quitar el audio" onClick={() => onAudio(undefined)} />
          {muestra && <GuardarSiempre que="voces" archivos={[audio]} />}
        </>
      ) : (
        <>
          <Boton icono={AudioLines} pequeno title="Elige un audio o arrástralo aquí" onClick={() => archivo.current?.click()}>
            Elegir audio
          </Boton>
          {hayMicro() && (
            <Boton icono={Mic} pequeno onClick={empezar}>
              Grabar
            </Boton>
          )}
          {muestra && (
            <Boton icono={History} pequeno title="Una de las voces que ya has usado" onClick={() => setEligiendo(true)}>
              Ya usadas
            </Boton>
          )}
        </>
      )}
      {eligiendo && (
        <Guardadas
          que="voces"
          onCerrar={() => setEligiendo(false)}
          onElegir={(p) => {
            setEligiendo(false);
            onAudio(p.archivo, p.texto);
          }}
        />
      )}
      <input ref={archivo} type="file" accept="audio/*,video/*" hidden onChange={(e) => (meter(e.target.files ?? []), (e.target.value = ""))} />
    </div>
  );
}
