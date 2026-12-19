import { ShieldAlert, Wrench, X } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import { useKLab } from "../estado";
import { plural } from "../formato";
import { ir } from "../ruta";
import { Boton } from "./comunes";

const MAX = 3;

/** Solo sale cuando algo de `entorno.json` no cuadra: qué es y un botón para arreglarlo sin ir a su página. */
export default function AvisoEntorno() {
  const { foto, hacer, avisar } = useKLab();
  const [arreglando, setArreglando] = useState(false);
  // Lo que se ha cerrado con la ×: vuelve a salir si cambia lo que está mal.
  const [oculto, setOculto] = useState("");
  const mal = foto?.entorno.filter((c) => c.resultado === "Mal") ?? [];
  const clave = mal.map((c) => `${c.seccion}:${c.que}`).join("|");
  if (!mal.length || clave === oculto) return null;

  const arreglar = async () => {
    setArreglando(true);
    await hacer("No se pudo arreglar el entorno", async () => {
      const quedan = (await api.entorno(true)).filter((c) => c.resultado === "Mal");
      if (quedan.length) avisar("mal", quedan.length === 1 ? "Queda algo sin arreglar" : `Quedan ${quedan.length} cosas sin arreglar`, quedan[0].detalle);
      else avisar("bien", "Entorno arreglado");
    });
    setArreglando(false);
  };

  return (
    <div className="banda-entorno" role="alert">
      <ShieldAlert size={18} />
      <div className="banda-entorno-texto">
        <strong>{plural(mal.length, "cosa del entorno no cuadra", "cosas del entorno no cuadran")}</strong>
        {mal.slice(0, MAX).map((c) => (
          <p key={`${c.seccion}-${c.indice}`}>
            {c.que}: {c.detalle}
          </p>
        ))}
        {mal.length > MAX && <p>Y {mal.length - MAX} más.</p>}
      </div>
      <Boton pequeno tipo="fantasma" onClick={() => ir({ pagina: "entorno" })}>
        Ver
      </Boton>
      <Boton pequeno tipo="primario" icono={Wrench} disabled={arreglando} onClick={arreglar} title="Rehace lo que falta o no cuadra. Si es una regla del cortafuegos, Windows pide permiso en el PC">
        {arreglando ? "Arreglando…" : "Arreglar"}
      </Boton>
      <Boton pequeno tipo="fantasma" icono={X} onClick={() => setOculto(clave)} title="Cerrar" />
    </div>
  );
}
