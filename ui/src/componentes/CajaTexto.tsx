import { X, type LucideIcon } from "lucide-react";
import { useRef, type InputHTMLAttributes, type Ref } from "react";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange"> & {
  valor: string;
  onValor: (v: string) => void;
  icono?: LucideIcon;
  /** Lo que se ve a la derecha mientras está vacía (un atajo de teclado). */
  alFinal?: React.ReactNode;
  /** Sin la × de borrar: donde vaciarla no tiene sentido. */
  sinBorrar?: boolean;
  ref?: Ref<HTMLInputElement>;
};

/** La caja de texto de toda la interfaz: un icono opcional y una × a la derecha que la vacía. */
export default function CajaTexto({ valor, onValor, icono: Icono, alFinal, sinBorrar, className, ref, ...resto }: Props) {
  const campo = useRef<HTMLInputElement>(null);
  const poner = (n: HTMLInputElement | null) => {
    campo.current = n;
    if (typeof ref === "function") ref(n);
    else if (ref) ref.current = n;
  };
  return (
    <span className={`caja-texto ${className ?? ""}`}>
      {Icono && <Icono size={15} />}
      <input {...resto} ref={poner} value={valor} onChange={(e) => onValor(e.target.value)} />
      {valor && !sinBorrar && !resto.disabled ? (
        <button
          type="button"
          tabIndex={-1}
          title="Borrar"
          onClick={() => {
            onValor("");
            campo.current?.focus();
          }}
        >
          <X size={14} />
        </button>
      ) : (
        alFinal
      )}
    </span>
  );
}
