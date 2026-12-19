import { Plus, Save, X } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api";
import type { AjustesGpu } from "../api";
import { useKLab } from "../estado";
import CajaTexto from "./CajaTexto";
import { Boton, Interruptor } from "./comunes";

/** Una lista de programas (`juego.exe`), con su × cada uno y una caja para añadir. */
function ListaProgramas({ valor, poner, titulo }: { valor: string[]; poner: (v: string[]) => void; titulo: string }) {
  const [nuevo, setNuevo] = useState("");
  const anadir = () => {
    let exe = nuevo.trim().toLowerCase();
    if (!exe) return;
    if (!exe.includes(".")) exe += ".exe";
    if (!valor.includes(exe)) poner([...valor, exe].sort());
    setNuevo("");
  };
  return (
    <div className="lista-exes">
      {valor.map((x) => (
        <span key={x} className="exe">
          <code>{x}</code>
          <button type="button" title={`Quitar ${x}`} onClick={() => poner(valor.filter((y) => y !== x))}>
            <X size={12} />
          </button>
        </span>
      ))}
      <span className="exe-nuevo">
        <CajaTexto
          valor={nuevo}
          onValor={setNuevo}
          placeholder="programa.exe"
          spellCheck={false}
          aria-label={`Añadir a «${titulo}»`}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault();
            anadir();
          }}
        />
        <Boton pequeno icono={Plus} title="Añadir" disabled={!nuevo.trim()} onClick={anadir} />
      </span>
    </div>
  );
}

type Numero = "presupuesto_mib" | "sin_uso_s" | "juego_vram_mib" | "juego_uso" | "aviso_s";
type Lista = "juegos_excluir" | "juegos_siempre" | "juegos_solo_delante";

const NUMEROS: { clave: Numero; titulo: string; ayuda: string; unidad: string; por?: number; min: number; max: number; juegos?: boolean }[] = [
  { clave: "presupuesto_mib", titulo: "VRAM para los turnos", ayuda: "Lo que pueden sumar los que van a la vez.", unidad: "MB", min: 2000, max: 24000 },
  { clave: "sin_uso_s", titulo: "Descargar sin uso", ayuda: "Un modelo que nadie usa se descarga tras este rato. Con 0, nunca.", unidad: "min", por: 60, min: 0, max: 1440 },
  { clave: "aviso_s", titulo: "Cuenta atrás", ayuda: "De los programas que avisan en pantalla antes de usar la gráfica.", unidad: "s", min: 3, max: 120 },
  { clave: "juego_vram_mib", titulo: "VRAM de un juego", ayuda: "Un juego cuenta si ocupa al menos esto...", unidad: "MB", min: 0, max: 24000, juegos: true },
  { clave: "juego_uso", titulo: "Uso 3D de un juego", ayuda: "...o si usa al menos esto del motor 3D.", unidad: "%", min: 0, max: 100, juegos: true },
];

const LISTAS: { clave: Lista; titulo: string; ayuda: string }[] = [
  { clave: "juegos_excluir", titulo: "No son juegos", ayuda: "Aunque ocupen toda la pantalla: reproductores, navegadores..." },
  { clave: "juegos_siempre", titulo: "Siempre son juegos", ayuda: "Aunque vayan en ventana o apenas usen la gráfica." },
  { clave: "juegos_solo_delante", titulo: "Solo mientras están delante", ayuda: "Al pasar a otra ventana, los turnos siguen." },
];

/** Los ajustes del reparto de la gráfica. */
export default function AjustesGrafica() {
  const { hacer } = useKLab();
  const [a, setA] = useState<AjustesGpu | null>(null);
  const [cambios, setCambios] = useState<Partial<AjustesGpu>>({});
  const [error, setError] = useState<string | null>(null);
  const [guardando, setGuardando] = useState(false);
  useEffect(() => {
    api.gpuAjustes().then(setA, (e) => setError(String((e as Error).message ?? e)));
  }, []);
  if (error) return <p className="rojo">{error}</p>;
  if (!a) return null;

  const v = { ...a, ...cambios };
  const poner = <K extends keyof AjustesGpu>(k: K, x: AjustesGpu[K]) =>
    setCambios((c) => {
      const n = { ...c };
      if (JSON.stringify(x) === JSON.stringify(a[k])) delete n[k];
      else n[k] = x;
      return n;
    });
  const n = Object.keys(cambios).length;
  const guardar = async () => {
    setGuardando(true);
    await hacer(
      "No se pudieron guardar los ajustes",
      async () => {
        setA(await api.gpuAjustes(cambios));
        setCambios({});
      },
      "Ajustes guardados",
    );
    setGuardando(false);
  };
  const clase = (k: keyof AjustesGpu) => (k in cambios ? "ajuste-fila campo cambiada" : "ajuste-fila campo");
  const numero = (x: (typeof NUMEROS)[number]) => (
    <div key={x.clave} className={clase(x.clave)}>
      <span>
        {x.titulo}
        <small>{x.ayuda}</small>
      </span>
      <CajaTexto type="number" valor={String(v[x.clave] / (x.por ?? 1))} onValor={(t) => poner(x.clave, Math.max(0, Number(t)) * (x.por ?? 1))} min={x.min} max={x.max} aria-label={x.titulo} sinBorrar alFinal={<span>{x.unidad}</span>} />
    </div>
  );

  return (
    <form
      className="ajustes-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (n) guardar();
      }}
    >
      {NUMEROS.filter((x) => !x.juegos).map(numero)}
      <h5>Juegos</h5>
      <div className={clase("juegos_auto")}>
        <span>
          Pausar los turnos con un juego
          <small>Un programa a pantalla completa que usa de verdad la gráfica, hasta que se cierra o la suelta.</small>
        </span>
        <Interruptor encendido={v.juegos_auto} onClick={() => poner("juegos_auto", !v.juegos_auto)} />
      </div>
      {v.juegos_auto && NUMEROS.filter((x) => x.juegos).map(numero)}
      {v.juegos_auto &&
        LISTAS.map((l) => (
          <div key={l.clave} className={`${clase(l.clave)} ajuste-lista`}>
            <span>
              {l.titulo}
              <small>{l.ayuda}</small>
            </span>
            <ListaProgramas valor={v[l.clave]} poner={(x) => poner(l.clave, x)} titulo={l.titulo} />
          </div>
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
