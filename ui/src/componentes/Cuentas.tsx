import { ExternalLink, KeyRound, Loader2, LogOut, Pencil } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import type { Cuenta } from "../api";
import { useKLab } from "../estado";
import CajaTexto from "./CajaTexto";
import { Boton, Confirmar } from "./comunes";

/** Para qué sirve cada cuenta y dónde se hace su clave. */
const WEBS: Record<Cuenta["id"], { nombre: string; para: string; crear: string; como: string }> = {
  huggingface: {
    nombre: "Hugging Face",
    para: "Para ver y bajar los modelos que piden aceptar condiciones. La usan también los demás programas de IA de este PC.",
    crear: "https://huggingface.co/settings/tokens/new?tokenType=read",
    como: "Crea una clave de tipo «Read» y pégala aquí.",
  },
  github: {
    nombre: "GitHub",
    para: "Para comprobar versiones nuevas sin quedarse sin consultas (60 por hora sin cuenta, 5000 con ella).",
    crear: "https://github.com/settings/personal-access-tokens/new",
    como: "Crea una clave sin ningún permiso (solo lee lo público) y pégala aquí.",
  },
  civitai: {
    nombre: "Civitai",
    para: "Para comprobar los modelos y LoRA que solo se ven con cuenta.",
    crear: "https://civitai.com/user/account",
    como: "Crea una clave en «API Keys», al final de esa página, y pégala aquí.",
  },
};
const PERMISOS: Record<string, string> = { read: "solo lectura", write: "lectura y escritura", fineGrained: "permisos a medida" };

function Fila({ c, recargar }: { c: Cuenta; recargar: () => Promise<void> }) {
  const { hacer } = useKLab();
  const [editando, setEditando] = useState(false);
  const [clave, setClave] = useState("");
  const [enviando, setEnviando] = useState(false);
  const [quitar, setQuitar] = useState(false);
  const w = WEBS[c.id];
  const cerrar = () => (setEditando(false), setClave(""));
  return (
    <>
      <div className="ajuste">
        <span className="ajuste-icono">
          <KeyRound size={17} />
        </span>
        <div className="ajuste-texto">
          <strong>{w.nombre}</strong>
          {c.error ? (
            <span className="rojo">{c.error}</span>
          ) : c.hay ? (
            <span>
              Como {c.usuario}
              {c.permiso && ` · ${PERMISOS[c.permiso] ?? c.permiso}`}
            </span>
          ) : (
            <span>{w.para}</span>
          )}
        </div>
        {!editando && (
          <div className="ajuste-control">
            <Boton icono={c.hay ? Pencil : KeyRound} pequeno tipo={c.hay ? "fantasma" : "normal"} onClick={() => setEditando(true)}>
              {c.hay ? "Cambiar" : "Poner clave"}
            </Boton>
            {c.hay && <Boton icono={LogOut} pequeno tipo="fantasma" onClick={() => setQuitar(true)} title="Quitar la clave de este PC" />}
          </div>
        )}
      </div>
      {editando && (
        <form
          className="cuenta-clave"
          onSubmit={async (e) => {
            e.preventDefault();
            setEnviando(true);
            const bien = await hacer(`No se pudo poner la clave de ${w.nombre}`, () => api.cuentaPoner(c.id, clave), `Cuenta de ${w.nombre} puesta`);
            setEnviando(false);
            if (bien) {
              cerrar();
              await recargar();
            }
          }}
        >
          <span className="tenue">
            {w.como}{" "}
            <a href={w.crear} target="_blank" rel="noopener noreferrer">
              Abrir su página <ExternalLink size={12} />
            </a>
          </span>
          <div>
            <CajaTexto type="password" valor={clave} onValor={setClave} placeholder="Clave" autoComplete="off" spellCheck={false} autoFocus />
            <button type="submit" className="btn btn-primario btn-peq" disabled={!clave.trim() || enviando}>
              {enviando && <Loader2 size={14} className="girar" />} Guardar
            </button>
            <Boton pequeno tipo="fantasma" onClick={cerrar}>
              Cancelar
            </Boton>
          </div>
        </form>
      )}
      {quitar && (
        <Confirmar
          titulo={`Quitar la cuenta de ${w.nombre}`}
          texto={c.id === "huggingface" ? "Se borra su clave de este PC, también para los demás programas. En su web sigue existiendo." : "Se borra su clave de K-Lab. En su web sigue existiendo."}
          aceptar="Quitar"
          peligro
          onCancelar={() => setQuitar(false)}
          onAceptar={async () => {
            setQuitar(false);
            await hacer("No se pudo quitar", () => api.cuentaQuitar(c.id));
            await recargar();
          }}
        />
      )}
    </>
  );
}

export default function Cuentas() {
  const [lista, setLista] = useState<Cuenta[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const recargar = useCallback(() => api.cuentas().then((l) => (setLista(l), setError(null)), (e) => setError(String((e as Error).message ?? e))), []);
  useEffect(() => {
    recargar();
  }, [recargar]);
  if (error) return <p className="rojo">{error}</p>;
  if (!lista) return <p className="tenue">Comprobando las cuentas…</p>;
  return lista.map((c) => <Fila key={c.id} c={c} recargar={recargar} />);
}
