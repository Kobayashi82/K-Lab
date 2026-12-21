import { Trash2 } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { Pasada } from "../api";
import { useKLab } from "../estado";
import { hora, plural } from "../formato";
import { Boton, Confirmar } from "./comunes";

export const dondeVa = (p: { modelo: { clave: string }; donde: string }) => (p.donde === "cpu" && !p.modelo.clave.startsWith("swap:") ? "CPU" : "gráfica");
/** El nombre de un modelo; si está dos veces, en la gráfica y en la CPU, también dónde. */
export const nombreEntre = (p: Pasada, todas: Pasada[]) => (todas.some((o) => o !== p && o.modelo.clave === p.modelo.clave) ? `${p.modelo.nombre} (${dondeVa(p)})` : p.modelo.nombre);
/** Un mismo modelo en la gráfica y en la CPU son dos que comparar. */
export const claveDe = (p: Pasada) => `${p.modelo.clave}|${dondeVa(p)}`;

export interface Columna {
  titulo: string;
  ayuda?: string;
  de: (p: Pasada) => number;
  ver: (x: number, p: Pasada) => string;
  /** Si es mejor cuanto más alto. */
  mayor?: boolean;
  /** Un cero es un valor como otro, y no que falte. */
  vale0?: boolean;
  /** Sin señalar cuál es el mejor. */
  sinMejor?: boolean;
  /** Los valores que quieren decir que ese modelo no lo da: no cuentan para el mejor. */
  falta?: (x: number) => boolean;
}

interface Props {
  pasadas: Pasada[];
  columnas: Columna[];
  ocultos: string[];
  setOcultos: (f: (l: string[]) => string[]) => void;
  /** Se ha quitado un resultado. */
  cambiar: () => void;
}

/** Los modelos que se comparan, con sus medidas: se pueden dejar fuera de la comparación o quitar su resultado. */
export default function TablaModelos({ pasadas, columnas, ocultos, setOcultos, cambiar }: Props) {
  const { hacer } = useKLab();
  const [quitar, setQuitar] = useState<Pasada | null>(null);
  const vistas = pasadas.filter((p) => !ocultos.includes(claveDe(p)));
  const mejor = (c: Columna) => {
    const v = vistas.map(c.de).filter((x) => !c.falta?.(x) && (x > 0 || c.vale0));
    return !c.sinMejor && vistas.length > 1 && v.length ? (c.mayor ? Math.max(...v) : Math.min(...v)) : null;
  };
  return (
    <div className="sb-tabla">
      <table className="tabla-uso">
        <thead>
          <tr>
            <th>Modelo</th>
            {columnas.map((c) => (
              <th key={c.titulo} className="num" title={c.ayuda}>
                {c.titulo}
              </th>
            ))}
            <th />
          </tr>
        </thead>
        <tbody>
          {pasadas.map((p) => {
            const ve = !ocultos.includes(claveDe(p));
            const fallos = p.respuestas.filter((r) => r.error).length;
            return (
              <tr key={p.id} className={ve ? undefined : "sb-oculto"}>
                <td>
                  <label className="sb-modelo">
                    <input type="checkbox" checked={ve} onChange={() => setOcultos((l) => (ve ? [...l, claveDe(p)] : l.filter((x) => x !== claveDe(p))))} />
                    <span>
                      {p.modelo.nombre}
                      <small>
                        {dondeVa(p)}
                        {p.en_grafica != null && p.en_grafica < 100 && <b title="No cabe entero: el resto va en la RAM, con la CPU"> · solo cabe el {p.en_grafica} %</b>} · {hora(p.cuando)}
                        {fallos > 0 && <b className="rojo"> · {plural(fallos, "fallo", "fallos")}</b>}
                        {p.acompanado && <b className="ambar" title="Otro programa usaba la gráfica a la vez: los tiempos no son de fiar"> · con otro a la vez</b>}
                      </small>
                    </span>
                  </label>
                </td>
                {columnas.map((c) => (
                  <td key={c.titulo} className={ve && c.de(p) === mejor(c) ? "num sb-mejor" : "num"}>
                    {c.ver(c.de(p), p)}
                  </td>
                ))}
                <td>
                  <Boton icono={Trash2} tipo="fantasma" pequeno title="Quitar este resultado" onClick={() => setQuitar(p)} />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {quitar && (
        <Confirmar
          titulo="Quitar este resultado"
          texto={`Se borran las respuestas y las medidas de ${quitar.modelo.nombre} en esta prueba. El modelo no se toca.`}
          aceptar="Quitar"
          peligro
          onCancelar={() => setQuitar(null)}
          onAceptar={async () => {
            const x = quitar;
            setQuitar(null);
            if (await hacer("No se pudo quitar", () => api.sandboxQuitar(x.prueba.id, x.id))) cambiar();
          }}
        />
      )}
    </div>
  );
}
