import { FileCog, History, RotateCcw, Save, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../api";
import type { ArchivoConfiguracion, Ficha } from "../api";
import { useKLab } from "../estado";
import { Boton, Confirmar, Menu, OpcionMenu } from "./comunes";

const mensaje = (e: unknown) => String((e as Error).message ?? e);

/** Un archivo de configuración a toda la ventana. Cada vez que se guarda queda una copia del anterior. */
export default function EditorConfiguracion({ p, indice, cerrar }: { p: Ficha; indice: number; cerrar: () => void }) {
  const { avisar } = useKLab();
  const c = p.configuracion[indice];
  const [a, setA] = useState<ArchivoConfiguracion | null>(null);
  const [texto, setTexto] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [guardando, setGuardando] = useState(false);
  const [salir, setSalir] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const cambiado = a !== null && texto !== a.texto;

  const cargar = useCallback(async () => {
    try {
      const x = await api.configuracion(p.id, indice);
      setA(x);
      setTexto(x.texto);
      setError(null);
    } catch (e) {
      setError(mensaje(e));
    }
  }, [p.id, indice]);
  useEffect(() => {
    cargar();
  }, [cargar]);

  const guardar = async () => {
    if (!a || !cambiado || guardando) return;
    setGuardando(true);
    try {
      const x = await api.configuracionGuardar(p.id, indice, texto, a.marca);
      setA(x);
      setTexto(x.texto);
      setError(null);
      avisar("bien", `${c.nombre} guardado`, p.ahora.encendido ? `${p.nombre} está en marcha: puede que haga falta cerrarlo y volver a arrancarlo.` : undefined);
    } catch (e) {
      setError(mensaje(e));
    }
    setGuardando(false);
  };
  const verCopia = async (n: string) => {
    try {
      setTexto(await api.configuracionCopia(p.id, indice, n));
      setError(null);
      avisar("info", `Copia del ${n}`, "Está en el editor, sin guardar.");
    } catch (e) {
      setError(mensaje(e));
    }
  };
  const pedirCerrar = () => (cambiado ? setSalir(true) : cerrar());

  // En captura: el Escape es del editor, no de la ficha que hay debajo.
  const teclas = useRef<(e: KeyboardEvent) => void>(() => {});
  teclas.current = (e) => {
    if (salir) return;
    if (e.key === "Escape") {
      e.stopPropagation();
      pedirCerrar();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      guardar();
    }
  };
  useEffect(() => {
    const t = (e: KeyboardEvent) => teclas.current(e);
    document.addEventListener("keydown", t, true);
    return () => document.removeEventListener("keydown", t, true);
  }, []);

  return createPortal(
    <div className="velo-registro" onMouseDown={(e) => (e.stopPropagation(), e.target === e.currentTarget && pedirCerrar())}>
      <div className="registro grande editor" role="dialog" aria-label={`${p.nombre}: ${c.nombre}`}>
        <div className="reg-barra">
          <FileCog size={15} />
          <strong>
            {p.nombre} · {c.nombre}
          </strong>
          {cambiado && <span className="chip chip-ambar">sin guardar</span>}
          <span className="hueco" />
          {a && a.copias.length > 0 && (
            <Menu
              derecha
              boton={(abrir) => (
                <Boton icono={History} pequeno tipo="fantasma" onClick={abrir} title="Lo que había antes de cada cambio">
                  Copias
                </Boton>
              )}
            >
              {(cerrarMenu) => (
                <>
                  <div className="menu-titulo">Antes de los cambios del</div>
                  {a.copias.slice(0, 12).map((n) => (
                    <OpcionMenu key={n} icono={History} onClick={() => (cerrarMenu(), verCopia(n))}>
                      {n}
                    </OpcionMenu>
                  ))}
                </>
              )}
            </Menu>
          )}
          <Boton icono={RotateCcw} pequeno tipo="fantasma" onClick={cargar} title="Volver a cargar el archivo (se pierde lo no guardado)" />
          <Boton icono={Save} pequeno tipo="primario" onClick={guardar} disabled={!cambiado || guardando} title="Guardar (Ctrl+S)">
            Guardar
          </Boton>
          <Boton icono={X} pequeno tipo="fantasma" onClick={pedirCerrar} title="Cerrar (Esc)" />
        </div>
        {error && <div className="editor-error">{error}</div>}
        {a ? (
          <textarea ref={area} autoFocus className="editor-texto" value={texto} onChange={(e) => setTexto(e.target.value)} spellCheck={false} wrap="off" aria-label={c.nombre} />
        ) : (
          <div className="reg-texto">{!error && <div className="reg-vacio">Cargando…</div>}</div>
        )}
        <div className="reg-pie">
          <code>{c.ruta}</code>
          <span className="hueco" />
          {a && ["json", "toml", "yaml"].includes(a.formato) && <span>se comprueba que es {a.formato.toUpperCase()} válido antes de guardar</span>}
        </div>
      </div>
      {salir && <Confirmar titulo="Hay cambios sin guardar" texto="Si cierras ahora, se pierden." aceptar="Descartar" onCancelar={() => setSalir(false)} onAceptar={cerrar} />}
    </div>,
    document.body,
  );
}
