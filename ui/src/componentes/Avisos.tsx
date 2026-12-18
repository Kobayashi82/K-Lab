import { CheckCircle2, Info, X, XCircle } from "lucide-react";
import { useKLab } from "../estado";

export default function Avisos() {
  const { avisos, quitarAviso } = useKLab();
  return (
    <div className="tostadas" aria-live="polite">
      {avisos.map((a) => {
        const Icono = a.tipo === "bien" ? CheckCircle2 : a.tipo === "mal" ? XCircle : Info;
        return (
          <div key={a.id} className={`tostada ${a.tipo}`}>
            <Icono size={18} />
            <div>
              <strong>{a.titulo}</strong>
              {a.texto && <p>{a.texto}</p>}
            </div>
            <button type="button" onClick={() => quitarAviso(a.id)} title="Cerrar">
              <X size={14} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
