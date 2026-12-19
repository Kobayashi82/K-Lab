import { AlertTriangle, Download, ExternalLink, Loader2, Search } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import type { PaginaModelo } from "../api";
import { useKLab } from "../estado";
import { bytes } from "../formato";
import CajaTexto from "./CajaTexto";
import { Boton } from "./comunes";

/** `Imagen\ComfyUI\loras` → «ComfyUI · loras». */
const nombreBase = (b: string) => b.replace(/^Imagen\\ComfyUI\\/, "ComfyUI · ");

/** Descargar un modelo a partir de su enlace: qué variante, dónde y cuánto ocupa, antes de bajar nada. */
export default function DescargarModelo({ enlace: inicial = "", onCerrar }: { enlace?: string; onCerrar: () => void }) {
  const { hacer, refrescar } = useKLab();
  const [enlace, setEnlace] = useState(inicial);
  const [pag, setPag] = useState<PaginaModelo | null>(null);
  const [mirando, setMirando] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [claves, setClaves] = useState<string[]>([]);
  const [base, setBase] = useState("");
  const [carpeta, setCarpeta] = useState("");
  const [nombre, setNombre] = useState("");
  const [conConfig, setConConfig] = useState(false);
  const [enviando, setEnviando] = useState(false);

  useEffect(() => {
    const t = (e: KeyboardEvent) => e.key === "Escape" && onCerrar();
    document.addEventListener("keydown", t);
    return () => document.removeEventListener("keydown", t);
  }, [onCerrar]);

  const mirar = useCallback(async (e: string) => {
    if (!e.trim()) return;
    setMirando(true);
    setError(null);
    setPag(null);
    try {
      const p = await api.modeloMirar(e);
      setPag(p);
      setClaves(p.opciones.filter((o) => o.elegida && !o.tengo).map((o) => o.clave));
      setBase(p.base);
      setCarpeta(p.carpeta);
      setNombre("");
      setConConfig(false);
    } catch (x) {
      setError(String((x as Error).message ?? x));
    }
    setMirando(false);
  }, []);
  useEffect(() => {
    if (inicial) mirar(inicial);
  }, [inicial, mirar]);

  const elegidas = pag?.opciones.filter((o) => claves.includes(o.clave)) ?? [];
  const total = elegidas.reduce((s, o) => s + o.bytes, 0) + (conConfig ? (pag?.configuracion ?? 0) : 0);
  const unica = elegidas.length === 1 && !conConfig && !/ partes/.test(elegidas[0].detalle);
  const propio = unica ? elegidas[0].nombre : "";
  const alternar = (c: string) => (setClaves((l) => (l.includes(c) ? l.filter((x) => x !== c) : [...l, c])), setNombre(""));

  const descargar = async () => {
    setEnviando(true);
    const bien = await hacer("No se pudo empezar la descarga", () => api.modeloDescargar({ enlace, claves, base, carpeta, configuracion: conConfig, ...(unica && nombre.trim() ? { nombre } : {}) }));
    setEnviando(false);
    if (bien) {
      await refrescar();
      onCerrar();
    }
  };

  return (
    <div className="velo" onMouseDown={onCerrar}>
      <div className="dialogo ancho desc" onMouseDown={(e) => e.stopPropagation()} role="dialog" aria-modal aria-label="Descargar modelo">
        <h3>Descargar modelo</h3>
        <form
          className="desc-enlace"
          onSubmit={(e) => {
            e.preventDefault();
            mirar(enlace);
          }}
        >
          <CajaTexto valor={enlace} onValor={setEnlace} placeholder="Enlace de Hugging Face o de Civitai" spellCheck={false} autoFocus={!inicial} />
          <button type="submit" className="btn btn-peq" disabled={!enlace.trim() || mirando}>
            {mirando ? <Loader2 size={14} className="girar" /> : <Search size={14} />} Ver
          </button>
        </form>
        {error && <p className="rojo">{error}</p>}
        {pag && (
          <>
            <p className="desc-titulo">
              <strong>{pag.titulo}</strong>
              <a href={pag.url} target="_blank" rel="noopener noreferrer">
                Su página <ExternalLink size={12} />
              </a>
            </p>
            {pag.cerrada && (
              <div className="banda-aviso">
                <AlertTriangle size={15} /> Antes hay que aceptar sus condiciones en su página, con la cuenta que hay en Ajustes.
              </div>
            )}
            <ul className="desc-lista">
              {pag.opciones.map((o) => (
                <li key={o.clave}>
                  <label className={o.tengo ? "tengo" : undefined} title={o.tengo ? `Ya lo tienes en ${o.tengo}` : o.nombre}>
                    <input type="checkbox" checked={claves.includes(o.clave)} disabled={!!o.tengo} onChange={() => alternar(o.clave)} />
                    <span className="desc-nombre">
                      {o.nombre}
                      {o.detalle && <small>{o.detalle}</small>}
                    </span>
                    {o.aviso && (
                      <i title={o.aviso}>
                        <AlertTriangle size={13} />
                      </i>
                    )}
                    {o.tengo ? <span className="chip chip-verde">lo tienes</span> : o.variante && <span className="chip chip-gris">{o.variante}</span>}
                    <span className="num">{bytes(o.bytes)}</span>
                  </label>
                </li>
              ))}
            </ul>
            <div className="desc-campos">
              <label className="campo">
                <span>Dónde</span>
                <select value={base} onChange={(e) => setBase(e.target.value)}>
                  {pag.bases.map((b) => (
                    <option key={b.ruta} value={b.ruta}>
                      {nombreBase(b.ruta)}
                    </option>
                  ))}
                </select>
              </label>
              <label className="campo">
                <span>Carpeta</span>
                <CajaTexto valor={carpeta} onValor={setCarpeta} list="desc-carpetas" spellCheck={false} />
                <datalist id="desc-carpetas">
                  {pag.bases.find((b) => b.ruta === base)?.carpetas.map((c) => <option key={c} value={c} />)}
                </datalist>
              </label>
              {unica && (
                <label className="campo desc-ancho">
                  <span>Nombre del archivo</span>
                  <CajaTexto valor={nombre || propio} onValor={setNombre} sinBorrar spellCheck={false} />
                </label>
              )}
            </div>
            {pag.configuracion > 0 && (
              <label className="desc-config">
                <input type="checkbox" checked={conConfig} onChange={() => setConConfig(!conConfig)} />
                <span>
                  Con sus archivos de configuración
                  <small>Hacen falta si el programa carga la carpeta entera. Para un GGUF o para ComfyUI, no.</small>
                </span>
              </label>
            )}
            {pag.codigo.length > 0 && <p className="tenue act-nota">Este repo trae código propio ({pag.codigo.length === 1 ? pag.codigo[0] : `${pag.codigo.length} archivos .py`}). K-Lab no lo baja.</p>}
            <p className="tenue act-nota desc-ruta">
              Modelos\{base}
              {carpeta && `\\${carpeta}`} · quedan {bytes(pag.libre)} libres en el disco
            </p>
          </>
        )}
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cancelar
          </Boton>
          <Boton icono={enviando ? Loader2 : Download} tipo="primario" disabled={!pag || pag.cerrada || !elegidas.length || enviando} onClick={descargar}>
            {elegidas.length ? `Descargar ${bytes(total)}` : "Elige qué descargar"}
          </Boton>
        </div>
      </div>
    </div>
  );
}
