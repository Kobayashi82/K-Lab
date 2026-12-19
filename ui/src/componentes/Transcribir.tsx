import { Loader2, WandSparkles } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import type { ModeloSandbox } from "../api";
import { useKLab } from "../estado";
import { Boton } from "./comunes";

const CUAL = "klab-transcribe-con";

/** Escribe lo que dice un audio con el modelo que se elija. `onTexto` recibe también de qué audio es. */
export default function Transcribir({ audio, onTexto }: { audio: string; onTexto: (audio: string, texto: string) => void }) {
  const { hacer } = useKLab();
  const [modelos, setModelos] = useState<ModeloSandbox[]>([]);
  const [clave, setClave] = useState(() => localStorage.getItem(CUAL) ?? "voz:parakeet");
  const [idioma, setIdioma] = useState("es");
  const [va, setVa] = useState(false);
  useEffect(() => {
    // Los de la gráfica tendrían que esperar su turno: para esto, los de la CPU.
    api.sandboxModelos("oir", 0).then((l) => setModelos(l.filter((m) => m.va_en?.includes("cpu") && (!m.motivo || m.pide_idioma))), () => {});
  }, []);
  const m = modelos.find((x) => x.clave === clave) ?? modelos[0];
  if (!m) return null;
  const transcribir = async () => {
    setVa(true);
    await hacer("No se pudo transcribir", async () => {
      const t = await api.sandboxTranscribir(audio, m.clave, m.pide_idioma ? idioma : undefined);
      if (!t) throw new Error("No ha entendido nada en ese audio.");
      onTexto(audio, t);
    });
    setVa(false);
  };
  return (
    <div className="sb-transcribir">
      <select
        aria-label="Con qué modelo se transcribe"
        value={m.clave}
        disabled={va}
        onChange={(e) => {
          setClave(e.target.value);
          localStorage.setItem(CUAL, e.target.value);
        }}
      >
        {modelos.map((x) => (
          <option key={x.clave} value={x.clave}>
            {x.nombre}
          </option>
        ))}
      </select>
      {m.pide_idioma && (
        <select aria-label="En qué idioma habla" title="En qué idioma habla la muestra: este modelo no lo reconoce" value={idioma} disabled={va} onChange={(e) => setIdioma(e.target.value)}>
          <option value="es">Español</option>
          <option value="en">Inglés</option>
        </select>
      )}
      <Boton icono={va ? Loader2 : WandSparkles} pequeno disabled={va} title="Escribe lo que dice la muestra en el cuadro, en lugar de lo que haya" onClick={transcribir}>
        {va ? "Transcribiendo…" : "Transcribir"}
      </Boton>
    </div>
  );
}
