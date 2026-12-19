import { ClipboardPaste, Copy, Scissors, TextSelect } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { enVentana } from "../api";
import { useKLab } from "../estado";
import { MenuFlotante, OpcionMenu } from "./comunes";

type Cuadro = HTMLInputElement | HTMLTextAreaElement;
/** Los `input` en los que no se escribe. */
const SIN_TEXTO = new Set(["checkbox", "radio", "range", "color", "file", "button", "submit", "reset", "image", "hidden"]);

const cuadroDe = (e: EventTarget | null): Cuadro | null => {
  const c = e instanceof Element ? e.closest("input, textarea") : null;
  return c instanceof HTMLTextAreaElement || (c instanceof HTMLInputElement && !SIN_TEXTO.has(c.type)) ? c : null;
};

/** Lo marcado. Los de número y correo no dicen dónde, pero sí qué. */
const hayMarcado = (c: Cuadro) => (c.selectionStart === null ? !!getSelection()?.toString() : c.selectionStart !== c.selectionEnd);

/**
 * El menú del botón derecho de los cuadros de texto. Solo en la ventana, que no tiene el del navegador (main.tsx).
 * Se cambia con `execCommand` para que se entere React y para que Ctrl+Z lo deshaga.
 */
export default function MenuTexto() {
  const { hacer } = useKLab();
  const [menu, setMenu] = useState<{ cuadro: Cuadro; x: number; y: number; marcado: boolean } | null>(null);
  const cerrar = useCallback(() => setMenu(null), []);
  useEffect(() => {
    if (!enVentana) return;
    const abrir = (e: MouseEvent) => {
      const cuadro = cuadroDe(e.target);
      if (!cuadro || cuadro.disabled) return setMenu(null);
      cuadro.focus();
      setMenu({ cuadro, x: e.clientX, y: e.clientY, marcado: hayMarcado(cuadro) });
    };
    document.addEventListener("contextmenu", abrir);
    return () => document.removeEventListener("contextmenu", abrir);
  }, []);
  if (!menu) return null;
  const { cuadro, marcado } = menu;
  const oculto = cuadro instanceof HTMLInputElement && cuadro.type === "password";
  const orden = (f: () => void) => () => {
    cerrar();
    cuadro.focus();
    f();
  };
  const pegar = () =>
    hacer("No se pudo pegar", async () => {
      const t = await navigator.clipboard.readText();
      cuadro.focus();
      if (t) document.execCommand("insertText", false, t);
    });
  return (
    <MenuFlotante en={{ x: menu.x, y: menu.y }} cerrar={cerrar}>
      {/* Que pulsar una opción no le quite el foco al cuadro, ni con él lo marcado. */}
      <div onMouseDown={(e) => e.preventDefault()}>
        <OpcionMenu icono={Scissors} disabled={!marcado || cuadro.readOnly || oculto} onClick={orden(() => document.execCommand("cut"))}>
          Cortar
        </OpcionMenu>
        <OpcionMenu icono={Copy} disabled={!marcado || oculto} onClick={orden(() => document.execCommand("copy"))}>
          Copiar
        </OpcionMenu>
        <OpcionMenu icono={ClipboardPaste} disabled={cuadro.readOnly} onClick={orden(pegar)}>
          Pegar
        </OpcionMenu>
        <div className="menu-separador" />
        <OpcionMenu icono={TextSelect} disabled={!cuadro.value} onClick={orden(() => cuadro.select())}>
          Seleccionar todo
        </OpcionMenu>
      </div>
    </MenuFlotante>
  );
}
