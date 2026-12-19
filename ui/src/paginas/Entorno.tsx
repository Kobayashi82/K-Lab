import { BrickWallShield, CheckCircle2, CircleAlert, FileCog, Folder, LayoutGrid, Link2, Pencil, Plus, RefreshCcw, RotateCw, SlidersHorizontal, Trash2, Variable, Wrench, XCircle, type LucideIcon } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { Comprobacion, Resultado } from "../api";
import CajaTexto from "../componentes/CajaTexto";
import CampoNumero from "../componentes/CampoNumero";
import { Boton, Confirmar, Filtro, Panel, Vacio } from "../componentes/comunes";
import { useKLab } from "../estado";

const ICONO: Record<Resultado, React.ComponentType<{ size?: number }>> = { Bien: CheckCircle2, Arreglado: RotateCw, Mal: XCircle, Aviso: CircleAlert };
const TEXTO: Record<Resultado, string> = { Bien: "En orden", Arreglado: "Rehecho", Mal: "No cuadra", Aviso: "Aviso" };

type Valor = string | number | boolean | null;
type Entrada = Record<string, Valor>;
interface Campo { clave: string; titulo: string; tipo?: "texto" | "numero" | "si" | "perfil" | "nulo"; ayuda?: string; opcional?: boolean }

/** Las listas de `entorno.json`, con sus campos. */
const SECCIONES: { clave: string; titulo: string; icono: LucideIcon; color: string; texto: string; campos: Campo[] }[] = [
  {
    clave: "junctions",
    icono: Link2,
    color: "#38bdf8",
    titulo: "Junctions",
    texto: "Carpetas que en realidad apuntan a otra. K-Lab crea las que faltan; una carpeta de verdad nunca se toca.",
    campos: [
      { clave: "ruta", titulo: "Ruta del junction", ayuda: "Dónde está el enlace: {raiz}\\Texto\\..., %LOCALAPPDATA%\\..." },
      { clave: "destino", titulo: "Destino", ayuda: "Adónde apunta. Con «solo comprobar», la carpeta seguida de \\*" },
      { clave: "solo_comprobar", titulo: "Solo comprobar (lo crea el propio programa)", tipo: "si" },
      { clave: "temporal", titulo: "Temporal: compatibilidad con ProjectAI durante el traslado", tipo: "si" },
      { clave: "motivo", titulo: "Motivo", opcional: true },
    ],
  },
  {
    clave: "variables_usuario",
    icono: Variable,
    color: "#8b7cf6",
    titulo: "Variables de usuario",
    texto: "Variables de entorno del usuario de Windows.",
    campos: [
      { clave: "nombre", titulo: "Nombre" },
      { clave: "valor", titulo: "Valor", tipo: "nulo", ayuda: "Admite {raiz} y %VARIABLES%" },
      { clave: "motivo", titulo: "Motivo", opcional: true },
    ],
  },
  {
    clave: "ajustes_json",
    icono: SlidersHorizontal,
    color: "#f59e5b",
    titulo: "Ajustes de otros programas",
    texto: "Una clave de un archivo JSON de otro programa. Antes de cambiarla se guarda una copia (.bak-entorno).",
    campos: [
      { clave: "archivo", titulo: "Archivo", ayuda: "%APPDATA%\\Programa\\settings.json" },
      { clave: "clave", titulo: "Clave" },
      { clave: "valor", titulo: "Valor" },
      { clave: "motivo", titulo: "Motivo", opcional: true },
    ],
  },
  {
    clave: "archivos",
    icono: FileCog,
    color: "#2dd4bf",
    titulo: "Archivos",
    texto: "Archivos de K-Lab que van dentro de un programa. Si falta, K-Lab lo copia; si está cambiado, avisa y solo lo cambia con «Revisar y arreglar», guardando el que había (.bak-entorno).",
    campos: [
      { clave: "ruta", titulo: "Dónde va", ayuda: "{raiz}\\Imagen\\ComfyUI\\..." },
      { clave: "origen", titulo: "Archivo del repo", ayuda: "Relativo a él: recursos\\comfyui\\user.css" },
      { clave: "motivo", titulo: "Motivo", opcional: true },
    ],
  },
  {
    clave: "cortafuegos",
    icono: BrickWallShield,
    color: "#fb7185",
    titulo: "Cortafuegos",
    texto: "Reglas de entrada para un puerto TCP. Crearlas pide permiso de administrador: se hace con «Revisar y arreglar».",
    campos: [
      { clave: "nombre", titulo: "Nombre de la regla" },
      { clave: "puerto", titulo: "Puerto TCP", tipo: "numero" },
      { clave: "perfil", titulo: "Perfil de red", tipo: "perfil" },
      { clave: "remoto", titulo: "Desde dónde", opcional: true, ayuda: "localsubnet, 10.0.0.0/24... Vacío: desde cualquier sitio" },
      { clave: "motivo", titulo: "Motivo", opcional: true },
    ],
  },
  {
    clave: "carpetas",
    icono: Folder,
    color: "#facc15",
    titulo: "Iconos de carpetas",
    texto: "Las carpetas de K-Lab con su icono en el Explorador. K-Lab las crea si faltan y les pone el icono (desktop.ini); una carpeta con su propio desktop.ini no se toca.",
    campos: [
      { clave: "ruta", titulo: "Carpeta", ayuda: "{raiz}\\Audio, {raiz}\\Modelos\\Texto..." },
      { clave: "icono", titulo: "Icono", ayuda: "Un .ico del repo, relativo a él: recursos\\carpetas\\audio.ico" },
      { clave: "motivo", titulo: "Motivo", opcional: true },
    ],
  },
];

function Formulario({ seccion, indice, inicial, onCerrar }: { seccion: (typeof SECCIONES)[number]; indice: number | null; inicial: Entrada; onCerrar: () => void }) {
  const { hacer, refrescar } = useKLab();
  const [e, setE] = useState<Entrada>(inicial);
  const [guardando, setGuardando] = useState(false);
  const poner = (k: string, v: Valor) => setE((x) => ({ ...x, [k]: v }));
  const guardar = async () => {
    const limpia: Entrada = {};
    for (const c of seccion.campos) {
      const v = e[c.clave];
      if (c.tipo === "si") {
        if (v) limpia[c.clave] = true;
      } else if (c.tipo === "numero") limpia[c.clave] = Number(v) || 0;
      else if (c.tipo === "nulo") limpia[c.clave] = v === null ? null : String(v ?? "");
      else if (!(c.opcional && !String(v ?? "").trim())) limpia[c.clave] = String(v ?? "").trim();
    }
    setGuardando(true);
    const ok = await hacer("No se pudo guardar", () => api.entornoGuardar(seccion.clave, indice, limpia), indice === null ? "Añadido a entorno.json" : "Cambiado en entorno.json");
    setGuardando(false);
    if (ok) {
      refrescar();
      onCerrar();
    }
  };
  return (
    <div className="velo" onMouseDown={onCerrar}>
      <form
        className="dialogo ancho"
        onMouseDown={(ev) => ev.stopPropagation()}
        onSubmit={(ev) => {
          ev.preventDefault();
          guardar();
        }}
      >
        <h3>
          {indice === null ? "Añadir" : "Cambiar"} · {seccion.titulo}
        </h3>
        <p className="dialogo-texto">{seccion.texto}</p>
        <div className="formulario">
          {seccion.campos.map((c) => {
            const v = e[c.clave];
            if (c.tipo === "si")
              return (
                <label key={c.clave} className="casilla">
                  <input type="checkbox" checked={!!v} onChange={(x) => poner(c.clave, x.target.checked)} />
                  {c.titulo}
                </label>
              );
            return (
              <label key={c.clave} className="campo">
                <span>
                  {c.titulo}
                  {c.opcional && <small> (opcional)</small>}
                </span>
                {c.tipo === "perfil" ? (
                  <select value={String(v ?? "any")} onChange={(x) => poner(c.clave, x.target.value)}>
                    <option value="any">Cualquiera (any)</option>
                    <option value="private">Privada</option>
                    <option value="public">Pública</option>
                    <option value="domain">Dominio</option>
                    <option value="private,public">Privada y pública</option>
                  </select>
                ) : c.tipo === "nulo" && v === null ? (
                  <CajaTexto valor="(no debe existir)" onValor={() => {}} disabled />
                ) : c.tipo === "numero" ? (
                  <CampoNumero valor={String(v ?? "")} onValor={(x) => poner(c.clave, x)} min={0} required={!c.opcional} />
                ) : (
                  <CajaTexto valor={v === null || v === undefined ? "" : String(v)} onValor={(x) => poner(c.clave, x)} spellCheck={false} required={!c.opcional} />
                )}
                {c.tipo === "nulo" && (
                  <label className="casilla pequena">
                    <input type="checkbox" checked={v === null} onChange={(x) => poner(c.clave, x.target.checked ? null : "")} />
                    No debe existir (K-Lab la borra)
                  </label>
                )}
                {c.ayuda && <small className="campo-ayuda">{c.ayuda}</small>}
              </label>
            );
          })}
        </div>
        <div className="dialogo-botones">
          <Boton tipo="fantasma" onClick={onCerrar}>
            Cancelar
          </Boton>
          <button type="submit" className="btn btn-primario" disabled={guardando}>
            Guardar
          </button>
        </div>
      </form>
    </div>
  );
}

function Fila({ c, editar, quitar }: { c: Comprobacion; editar: () => void; quitar: () => void }) {
  const Icono = ICONO[c.resultado];
  return (
    <div className={`comprobacion ${c.resultado.toLowerCase()}`}>
      <span className="comp-icono" title={TEXTO[c.resultado]}>
        <Icono size={16} />
      </span>
      <div className="comp-cuerpo">
        <code>{c.que}</code>
        <span className="comp-detalle">{c.detalle}</span>
        {c.motivo && <small>{c.motivo}</small>}
      </div>
      <div className="comp-acciones">
        <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={editar} title="Cambiar">
          <Pencil size={14} />
        </button>
        <button type="button" className="btn btn-fantasma btn-icono btn-peq" onClick={quitar} title="Quitar de la lista">
          <Trash2 size={14} />
        </button>
      </div>
    </div>
  );
}

export default function Entorno() {
  const { foto, hacer, refrescar } = useKLab();
  const [ocupado, setOcupado] = useState(false);
  const [cual, setCual] = useState<string | null>(null);
  const [editando, setEditando] = useState<{ seccion: (typeof SECCIONES)[number]; indice: number | null; inicial: Entrada } | null>(null);
  const [quitando, setQuitando] = useState<Comprobacion | null>(null);
  if (!foto) return null;
  const lista = foto.entorno;
  const cuenta = (r: Resultado) => lista.filter((c) => c.resultado === r).length;
  const correr = async (arreglar: boolean) => {
    setOcupado(true);
    await hacer(arreglar ? "No se pudo arreglar" : "No se pudo revisar", () => api.entorno(arreglar), arreglar ? "Entorno revisado y arreglado" : "Entorno revisado");
    setOcupado(false);
  };
  const abrir = async (s: (typeof SECCIONES)[number], indice: number | null) => {
    if (indice === null) {
      const vacia: Entrada = {};
      for (const c of s.campos) vacia[c.clave] = c.tipo === "si" ? false : c.tipo === "perfil" ? "any" : "";
      setEditando({ seccion: s, indice, inicial: vacia });
      return;
    }
    try {
      const crudo = await api.entornoLeer();
      const e = (crudo[s.clave] as Entrada[] | undefined)?.[indice];
      if (e) setEditando({ seccion: s, indice, inicial: { ...e } });
    } catch (err) {
      hacer("No se pudo leer entorno.json", () => Promise.reject(err));
    }
  };

  return (
    <div className="pagina">
      <p className="pagina-texto">
        Lo que K-Lab necesita fuera de los programas, apuntado en <code>entorno.json</code>. Se revisa al arrancar y se rehace lo que falte. Quitar una entrada solo deja de vigilarla: no borra nada del disco ni del
        registro.
      </p>
      <div className="barra-acciones">
        <div className="resumen-chips">
          <span className="chip chip-verde">{cuenta("Bien") + cuenta("Arreglado")} en orden</span>
          {cuenta("Mal") > 0 && <span className="chip chip-rojo">{cuenta("Mal")} no cuadran</span>}
          {cuenta("Aviso") > 0 && <span className="chip chip-ambar">{cuenta("Aviso")} avisos</span>}
        </div>
        <Boton icono={RefreshCcw} disabled={ocupado} onClick={() => correr(false)}>
          Revisar
        </Boton>
        <Boton icono={Wrench} tipo="primario" disabled={ocupado} onClick={() => correr(true)}>
          Revisar y arreglar
        </Boton>
      </div>
      {lista.length === 0 && <Vacio icono={RefreshCcw} titulo="Revisando…" />}
      <div className="filtros">
        <Filtro activo={!cual} icono={LayoutGrid} onClick={() => setCual(null)}>
          Todo · {lista.length}
        </Filtro>
        {SECCIONES.map((s) => {
          const de = lista.filter((c) => c.seccion === s.clave);
          const mal = de.filter((c) => c.resultado === "Mal" || c.resultado === "Aviso").length;
          return (
            <Filtro key={s.clave} activo={cual === s.clave} icono={s.icono} color={s.color} onClick={() => setCual(s.clave)}>
              {s.titulo} · {de.length}
              {mal > 0 && <b className={de.some((c) => c.resultado === "Mal") ? "rojo" : "ambar"}>{mal} por mirar</b>}
            </Filtro>
          );
        })}
      </div>
      {SECCIONES.filter((s) => !cual || s.clave === cual).map((s) => {
        const de = lista.filter((c) => c.seccion === s.clave);
        const fijas = de.filter((c) => !c.temporal);
        const temporales = de.filter((c) => c.temporal);
        const fila = (c: Comprobacion) => <Fila key={`${c.seccion}-${c.indice}`} c={c} editar={() => abrir(s, c.indice)} quitar={() => setQuitando(c)} />;
        return (
          <Panel
            key={s.clave}
            titulo={
              <>
                {s.titulo} <span className="tenue">· {de.length}</span>
              </>
            }
            accion={
              <Boton icono={Plus} pequeno tipo="fantasma" onClick={() => abrir(s, null)}>
                Añadir
              </Boton>
            }
          >
            {de.length === 0 ? (
              <p className="tenue">Ninguna.</p>
            ) : (
              <div className="comprobaciones">
                {fijas.map(fila)}
                {temporales.length > 0 && (
                  <>
                    <div className="comp-separador">
                      Temporales: las rutas viejas de <code>ProjectAI</code>, para los proyectos propios que aún las usan. Se quitan cuando se cambien (fase 4).
                    </div>
                    {temporales.map(fila)}
                  </>
                )}
              </div>
            )}
          </Panel>
        );
      })}

      {editando && <Formulario {...editando} onCerrar={() => setEditando(null)} />}
      {quitando && (
        <Confirmar
          titulo="Quitar de entorno.json"
          texto={
            <>
              <code>{quitando.que}</code> deja de vigilarse. No se borra nada: el enlace, la variable o la regla siguen como estén.
            </>
          }
          aceptar="Quitar"
          peligro
          onCancelar={() => setQuitando(null)}
          onAceptar={async () => {
            const c = quitando;
            setQuitando(null);
            if (await hacer("No se pudo quitar", () => api.entornoGuardar(c.seccion, c.indice, null), "Quitado de entorno.json")) refrescar();
          }}
        />
      )}
    </div>
  );
}
