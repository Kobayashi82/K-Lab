import { useEffect, useLayoutEffect, useRef, useState } from "react";

const ESPERA = 350; // ms antes de enseñarlo

const limpio = (s: string | null) => (s ?? "").replace(/\s+/g, " ").trim();
const cortado = (e: HTMLElement) => e.clientWidth > 0 && (e.scrollWidth > e.clientWidth || (e.scrollHeight > e.clientHeight + 1 && getComputedStyle(e).overflowY === "hidden"));

/** Si el texto ya se lee entero en el propio elemento: entonces el tooltip no diría nada nuevo. */
function yaSeLee(el: HTMLElement, texto: string): boolean {
  const t = limpio(texto);
  if (!limpio(el.textContent).includes(t)) return false;
  // Lo más dentro que lo lleva entero, y todo lo que hay hasta el elemento: si algo lo corta, sí hace falta.
  let e: HTMLElement | undefined = el;
  while (e) {
    if (cortado(e)) return false;
    e = [...e.children].find((x): x is HTMLElement => x instanceof HTMLElement && limpio(x.textContent).includes(t));
  }
  return true;
}

/**
 * Los tooltips de toda la interfaz con el estilo de K-Lab, en vez de los de Windows: cualquier elemento con `title`
 * lo enseña así. Con `data-cortable`, en él o en algo de dentro, solo cuando ese texto no cabe entero. Y el
 * que repite lo que ya se lee no sale nunca. El `title` se pasa a `data-tip` al pasar por encima, para que el navegador no saque el suyo.
 */
export default function Tooltips() {
  const [tip, setTip] = useState<{ texto: string; x: number; y: number; arriba: boolean } | null>(null);
  const caja = useRef<HTMLDivElement>(null);
  const reloj = useRef<number | undefined>(undefined);
  const actual = useRef<HTMLElement | null>(null);

  useEffect(() => {
    // Con el dedo saldrían al pulsar, encima de lo que se acaba de abrir.
    if (matchMedia("(hover: none)").matches) return;
    const ocultar = () => {
      window.clearTimeout(reloj.current);
      actual.current = null;
      setTip(null);
    };
    const entrar = (e: MouseEvent) => {
      // El `title` de un iframe (la web de un programa) es para los lectores de pantalla, no un tooltip.
      const el = (e.target as HTMLElement | null)?.closest<HTMLElement>("[title]:not(iframe), [data-tip]:not(iframe)");
      if (el === actual.current) return;
      ocultar();
      if (!el) return;
      const t = el.getAttribute("title");
      if (t !== null) {
        el.setAttribute("data-tip", t);
        el.removeAttribute("title");
      }
      const texto = el.getAttribute("data-tip");
      if (!texto) return;
      const corto = el.matches("[data-cortable]") ? el : el.querySelector<HTMLElement>("[data-cortable]");
      if (corto && corto.scrollWidth <= corto.clientWidth && corto.scrollHeight <= corto.clientHeight + 1) return;
      if (yaSeLee(el, texto)) return;
      actual.current = el;
      reloj.current = window.setTimeout(() => {
        if (actual.current !== el || !el.isConnected) return;
        const r = el.getBoundingClientRect();
        const arriba = r.bottom + 40 > window.innerHeight;
        setTip({ texto, x: r.left + r.width / 2, y: arriba ? r.top - 8 : r.bottom + 8, arriba });
      }, ESPERA);
    };
    document.addEventListener("mouseover", entrar);
    document.addEventListener("mousedown", ocultar, true);
    document.addEventListener("keydown", ocultar, true);
    window.addEventListener("scroll", ocultar, true);
    window.addEventListener("blur", ocultar);
    return () => {
      document.removeEventListener("mouseover", entrar);
      document.removeEventListener("mousedown", ocultar, true);
      document.removeEventListener("keydown", ocultar, true);
      window.removeEventListener("scroll", ocultar, true);
      window.removeEventListener("blur", ocultar);
    };
  }, []);

  // Que no se salga de la ventana por los lados. Antes de dibujarse (useLayoutEffect), para que no se vea saltar.
  useLayoutEffect(() => {
    const c = caja.current;
    if (!c || !tip) return;
    c.style.marginLeft = "";
    const r = c.getBoundingClientRect();
    const sobra = Math.max(0, r.right - (window.innerWidth - 8)) - Math.max(0, 8 - r.left);
    if (sobra) c.style.marginLeft = `${-sobra}px`;
  }, [tip]);

  if (!tip) return null;
  return (
    <div ref={caja} className={tip.arriba ? "tooltip arriba" : "tooltip"} style={{ left: tip.x, top: tip.y }} role="tooltip">
      {tip.texto}
    </div>
  );
}
