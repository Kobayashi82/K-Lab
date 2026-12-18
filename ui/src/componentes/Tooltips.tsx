import { useEffect, useRef, useState } from "react";

const ESPERA = 350; // ms antes de enseñarlo

/**
 * Los tooltips de toda la interfaz con el estilo de K-Lab, en vez de los de Windows: cualquier elemento con `title`
 * lo enseña así. El `title` se pasa a `data-tip` al pasar por encima, para que el navegador no saque el suyo.
 */
export default function Tooltips() {
  const [tip, setTip] = useState<{ texto: string; x: number; y: number; arriba: boolean } | null>(null);
  const caja = useRef<HTMLDivElement>(null);
  const reloj = useRef<number | undefined>(undefined);
  const actual = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const ocultar = () => {
      window.clearTimeout(reloj.current);
      actual.current = null;
      setTip(null);
    };
    const entrar = (e: MouseEvent) => {
      const el = (e.target as HTMLElement | null)?.closest<HTMLElement>("[title], [data-tip]");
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

  // Que no se salga de la ventana por los lados.
  useEffect(() => {
    const c = caja.current;
    if (!c || !tip) return;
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
