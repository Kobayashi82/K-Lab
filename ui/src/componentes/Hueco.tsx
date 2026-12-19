// Un programa necesita sitio en la gráfica y otro la ocupa (app/src/hueco.rs): se pregunta qué hacer. Sale dentro de
// K-Lab y, a la vez, en una ventanita del PC («?hueco=<id>»), por si se está en la web de ese programa.
import { Cpu } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import type { Hueco, Turno } from "../api";
import { memoria } from "../formato";
import { useKLab } from "../estado";
import { Boton } from "./comunes";

const lista = (l: string[]) => new Intl.ListFormat("es").format(l);

function textos(h: Hueco) {
  const quienes = lista(h.programas.map((p) => p.nombre));
  const varios = h.programas.length > 1;
  const cerrar = h.programas.every((p) => p.cierra);
  const usando = h.programas.filter((p) => p.usando).map((p) => p.nombre);
  return {
    titulo: `${h.nombre} necesita sitio en la gráfica`,
    texto: `Necesita unos ${memoria(h.necesita)} y quedan ${memoria(h.libre)}. ${lista(h.programas.map((p) => `${p.nombre} ocupa ${memoria(p.vram)}`))}.`,
    // Los que se descargan no se cierran: vuelven a cargar cuando se usen.
    pregunta: cerrar ? `¿${varios ? "Los" : "Lo"} cierro?` : `¿${varios ? "Los" : "Lo"} saco de la gráfica?`,
    aceptar: `${cerrar ? "Cerrar" : "Sacar"} ${varios ? `los ${h.programas.length}` : quienes}`,
    usando: usando.length ? `${lista(usando)} ${usando.length > 1 ? "se están" : "se está"} usando: lo que esté haciendo se perderá.` : null,
  };
}

/** La cuenta atrás de un turno, también dentro de K-Lab: desde fuera no se ve la ventanita del PC (Aviso.tsx). */
function CuentaAtras({ t, quien }: { t: Turno; quien: string }) {
  const { hacer } = useKLab();
  const contestar = (parado?: "cancelado" | "pospuesto") => hacer("No se pudo contestar", () => api.gpuAviso(Number(t.id.slice(1)), parado));
  return (
    <div className="pregunta-hueco" role="dialog" aria-label={`${quien} va a usar la gráfica`}>
      <div className="aviso-turno-cabeza">
        <span className="ajuste-icono">
          <Cpu size={18} />
        </span>
        <div>
          <strong>{quien} va a usar la gráfica</strong>
          <span>{t.empieza_en ? `Empieza en ${Math.ceil(t.empieza_en)} s` : "Empieza ya"}</span>
        </div>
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

/** Dentro de K-Lab: la pregunta o, si no hay, la cuenta atrás de un turno. */
export function PreguntaHueco() {
  const { foto, hacer } = useKLab();
  const [hechas, setHechas] = useState<number[]>([]);
  const h = foto?.huecos.find((x) => !hechas.includes(x.id));
  const turno = foto?.gpu?.avisando[0];
  if (!h) return turno ? <CuentaAtras t={turno} quien={foto?.programas.find((p) => p.id === turno.cliente)?.nombre ?? turno.cliente} /> : null;
  const t = textos(h);
  const contestar = (si: boolean) => {
    setHechas((x) => [...x, h.id]);
    hacer("No se pudo hacer sitio", () => api.gpuHueco(h.id, si));
  };
  return (
    <div className="pregunta-hueco" role="dialog" aria-label={t.titulo}>
      <CuerpoHueco t={t} contestar={contestar} />
    </div>
  );
}

function CuerpoHueco({ t, contestar }: { t: ReturnType<typeof textos>; contestar: (si: boolean) => void }) {
  return (
    <>
      <div className="aviso-turno-cabeza">
        <span className="ajuste-icono">
          <Cpu size={18} />
        </span>
        <div>
          <strong>{t.titulo}</strong>
          <span>
            {t.texto} {t.pregunta}
          </span>
          {t.usando && <span className="ambar">{t.usando}</span>}
        </div>
      </div>
      <div className="aviso-turno-botones">
        <Boton pequeno tipo="fantasma" onClick={() => contestar(false)}>
          Dejarlo
        </Boton>
        <Boton pequeno tipo="primario" onClick={() => contestar(true)}>
          {t.aceptar}
        </Boton>
      </div>
    </>
  );
}

/** La ventanita del PC. K-Lab la cierra al contestar, aquí o en otro sitio. */
export function VentanaHueco({ id }: { id: number }) {
  const [h, setH] = useState<Hueco | null>(null);
  useEffect(() => {
    api.foto().then((f) => setH(f.huecos.find((x) => x.id === id) ?? null), () => {});
  }, [id]);
  return <div className="aviso-turno">{h && <CuerpoHueco t={textos(h)} contestar={(si) => void api.gpuHueco(id, si).catch(() => {})} />}</div>;
}
