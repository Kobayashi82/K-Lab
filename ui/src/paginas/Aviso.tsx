// La ventanita de la cuenta atrás: un programa que pide avisar va a usar la gráfica (app/src/reparto.rs la abre con
// «?aviso=<turno>&s=<segundos>&quien=<nombre>»). Si nadie la para, adelante.
import { Cpu } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { Boton } from "../componentes/comunes";

export default function Aviso({ id, segundos, quien }: { id: number; segundos: number; quien: string }) {
  const [quedan, setQuedan] = useState(segundos);
  const hecho = useRef(false);
  const contestar = useCallback(
    (parado?: "cancelado" | "pospuesto") => {
      if (hecho.current) return;
      hecho.current = true;
      // K-Lab cierra la ventana al contestar; si no responde, el turno sigue adelante él solo.
      api.gpuAviso(id, parado).catch(() => window.close());
    },
    [id],
  );
  useEffect(() => {
    const fin = Date.now() + segundos * 1000;
    const t = setInterval(() => {
      const q = Math.max(0, (fin - Date.now()) / 1000);
      setQuedan(q);
      if (q === 0) contestar();
    }, 100);
    return () => clearInterval(t);
  }, [segundos, contestar]);

  return (
    <div className="aviso-turno">
      <div className="aviso-turno-cabeza">
        <span className="ajuste-icono">
          <Cpu size={18} />
        </span>
        <div>
          <strong>{quien} va a usar la gráfica</strong>
          <span>Empieza en {Math.ceil(quedan)} s</span>
        </div>
      </div>
      <div className="aviso-turno-barra">
        <div style={{ width: `${(quedan / Math.max(1, segundos)) * 100}%` }} />
      </div>
      <div className="aviso-turno-botones">
        <Boton pequeno tipo="fantasma" onClick={() => contestar("cancelado")}>
          Cancelar
        </Boton>
        <Boton pequeno onClick={() => contestar("pospuesto")}>
          Posponer
        </Boton>
        <Boton pequeno tipo="primario" onClick={() => contestar()}>
          Adelante
        </Boton>
      </div>
    </div>
  );
}
