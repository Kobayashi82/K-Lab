import { Minus, Plus } from "lucide-react";
import { useEffect, useRef, useState, type InputHTMLAttributes } from "react";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange" | "type" | "min" | "max" | "step"> & {
  valor: string;
  onValor: (v: string) => void;
  min?: number;
  max?: number;
  unidad?: string;
};

/** De cuánto en cuánto van los botones: según la unidad, para no tener que pulsar cien veces. */
function pasoDe(unidad: string | undefined, max: number) {
  if (unidad === "tokens") return 1024;
  if (unidad === "MB") return 100;
  if (unidad === "%") return 5;
  if (unidad === "s" && max >= 3600) return 60;
  return 1;
}

/** Un número con su unidad y, a la derecha, − y + (se pueden dejar pulsados; también van las flechas del teclado). */
export default function CampoNumero({ valor, onValor, min = -Infinity, max = Infinity, unidad, className, disabled, ...resto }: Props) {
  // Lo escrito mientras no es un número (la caja vacía): al salir vuelve el último valor bueno.
  const [borrador, setBorrador] = useState<string | null>(null);
  const reloj = useRef<number | undefined>(undefined);
  const parar = () => window.clearTimeout(reloj.current);
  useEffect(() => parar, []);

  const paso = pasoDe(unidad, max);
  const n = Number(valor) || 0;
  // Va al múltiplo siguiente del paso, sin salirse de los límites.
  const siguiente = (de: number, signo: 1 | -1) => {
    const x = signo > 0 ? Math.floor(de / paso) * paso + paso : Math.ceil(de / paso) * paso - paso;
    return Math.min(max, Math.max(min, x));
  };
  const mover = (de: number, signo: 1 | -1) => {
    const x = siguiente(de, signo);
    setBorrador(null);
    if (x !== de) onValor(String(x));
    return x;
  };
  const pulsar = (signo: 1 | -1) => {
    let x = mover(n, signo);
    const seguir = () => {
      x = mover(x, signo);
      reloj.current = window.setTimeout(seguir, 70);
    };
    parar();
    reloj.current = window.setTimeout(seguir, 400);
  };
  const boton = (signo: 1 | -1) => {
    const Icono = signo > 0 ? Plus : Minus;
    return (
      <button
        type="button"
        tabIndex={-1}
        aria-label={signo > 0 ? "Más" : "Menos"}
        disabled={disabled || (signo > 0 ? n >= max : n <= min)}
        onPointerDown={(e) => e.button === 0 && pulsar(signo)}
        onPointerUp={parar}
        onPointerLeave={parar}
        onPointerCancel={parar}
        // Sin puntero (un lector de pantalla), el clic llega solo.
        onClick={(e) => e.detail === 0 && mover(n, signo)}
      >
        <Icono size={13} />
      </button>
    );
  };

  return (
    <span className={`caja-texto campo-numero ${className ?? ""}`}>
      <input
        {...resto}
        type="number"
        step="any"
        min={Number.isFinite(min) ? min : undefined}
        max={Number.isFinite(max) ? max : undefined}
        disabled={disabled}
        value={borrador ?? valor}
        onChange={(e) => {
          const t = e.target.value;
          setBorrador(t === "" ? t : null);
          if (t !== "") onValor(t);
        }}
        onBlur={() => setBorrador(null)}
        onKeyDown={(e) => {
          if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
          e.preventDefault();
          mover(n, e.key === "ArrowUp" ? 1 : -1);
        }}
      />
      {unidad && <span className="campo-numero-unidad">{unidad}</span>}
      <span className="campo-numero-botones">
        {boton(-1)}
        {boton(1)}
      </span>
    </span>
  );
}
