import { Save } from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import * as api from "../api";
import type { Ajuste, Ficha } from "../api";
import { useKLab } from "../estado";
import CajaTexto from "./CajaTexto";
import { Boton, Interruptor } from "./comunes";

/** Los ajustes importantes del programa, sin tocar el archivo a mano. Al guardar queda una copia, como en el editor. */
export default function FormularioAjustes({ p }: { p: Ficha }) {
  const { hacer } = useKLab();
  const [valores, setValores] = useState<(string | null)[] | null>(null);
  const [cambios, setCambios] = useState<Record<number, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    let vivo = true;
    api.ajustes(p.id).then(
      (v) => vivo && setValores(v),
      (e) => vivo && setError(String((e as Error).message ?? e)),
    );
    return () => {
      vivo = false;
    };
  }, [p.id]);

  if (error) return <p className="rojo">{error}</p>;
  if (!valores) return null;

  const poner = (i: number, v: string) =>
    setCambios((c) => {
      const n = { ...c };
      if (v === valores[i]) delete n[i];
      else n[i] = v;
      return n;
    });
  const n = Object.keys(cambios).length;
  const guardar = async () => {
    setGuardando(true);
    await hacer(
      "No se pudieron guardar los ajustes",
      async () => {
        setValores(await api.ajustes(p.id, cambios));
        setCambios({});
      },
      p.ahora.encendido ? `Guardado: ${p.nombre} lo usará cuando se vuelva a arrancar` : "Ajustes guardados",
    );
    setGuardando(false);
  };
  const control = (a: Ajuste, i: number) => {
    const v = cambios[i] ?? valores[i];
    if (v === null) return <span className="tenue">no está en el archivo</span>;
    if (a.tipo === "si") return <Interruptor encendido={v === a.si} onClick={() => poner(i, v === a.si ? a.no : a.si)} />;
    if (a.tipo === "numero")
      return <CajaTexto type="number" valor={v} onValor={(x) => poner(i, x)} min={a.minimo} max={a.maximo} aria-label={a.titulo} sinBorrar alFinal={a.unidad ? <span>{a.unidad}</span> : undefined} />;
    return (
      <select value={v} onChange={(e) => poner(i, e.target.value)} aria-label={a.titulo}>
        {!a.opciones.some((o) => o.valor === v) && <option value={v}>{v}</option>}
        {a.opciones.map((o) => (
          <option key={o.valor} value={o.valor}>
            {o.texto}
          </option>
        ))}
      </select>
    );
  };
  const varios = new Set(p.ajustes.map((a) => a.en)).size > 1;

  return (
    <form
      className="ajustes-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (n) guardar();
      }}
    >
      {p.ajustes.map((a, i) => (
        <Fragment key={a.en + a.titulo}>
          {varios && p.ajustes[i - 1]?.en !== a.en && <h5>{p.configuracion.find((c) => c.ruta === a.en)?.nombre ?? a.en}</h5>}
          <div className={i in cambios ? "ajuste-fila campo cambiada" : "ajuste-fila campo"}>
            <span>
              {a.titulo}
              {a.ayuda && <small>{a.ayuda}</small>}
            </span>
            {control(a, i)}
          </div>
        </Fragment>
      ))}
      {n > 0 && (
        <div className="ajustes-pie">
          <span>{n === 1 ? "1 cambio sin guardar" : `${n} cambios sin guardar`}</span>
          <Boton pequeno tipo="fantasma" onClick={() => setCambios({})}>
            Descartar
          </Boton>
          <button type="submit" className="btn btn-primario btn-peq" disabled={guardando}>
            <Save size={14} /> Guardar
          </button>
        </div>
      )}
    </form>
  );
}
