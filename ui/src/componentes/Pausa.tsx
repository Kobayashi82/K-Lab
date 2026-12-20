import { Gamepad2, Pause, Play } from "lucide-react";
import * as api from "../api";
import type { Gpu } from "../api";
import { useKLab } from "../estado";
import { hora } from "../formato";
import { Boton, Menu, OpcionMenu } from "./comunes";

const RATOS = [15, 30, 60, 120, 0];

const rato = (min: number) => (!min ? "Hasta reanudar" : min < 60 ? `${min} minutos` : min === 60 ? "1 hora" : `${min / 60} horas`);

/** Lo que le queda a una pausa con tiempo: «24 min», «1 h 5 min». */
function queda(hasta: number): string {
  const min = Math.max(1, Math.ceil((hasta * 1000 - Date.now()) / 60_000));
  return min < 60 ? `${min} min` : [`${Math.floor(min / 60)} h`, min % 60 && `${min % 60} min`].filter(Boolean).join(" ");
}

function usePausa() {
  const { hacer, refrescar } = useKLab();
  return {
    pausar: async (min: number) => {
      if (await hacer("No se pudo pausar", () => api.gpuPausa(true, min || undefined), "Turnos en pausa")) refrescar();
    },
    reanudar: async () => {
      if (await hacer("No se pudo reanudar", () => api.gpuPausa(false), "Turnos reanudados")) refrescar();
    },
    noEsJuego: async (exe: string) => {
      if (await hacer("No se pudo cambiar", () => api.noEsJuego(exe), `${exe} ya no cuenta como juego`)) refrescar();
    },
  };
}

function Ratos({ elegir }: { elegir: (min: number) => void }) {
  return RATOS.map((min) => (
    <OpcionMenu key={min} icono={Pause} onClick={() => elegir(min)}>
      {rato(min)}
    </OpcionMenu>
  ));
}

/** El botón de Rendimiento. */
export function BotonPausa({ gpu }: { gpu: Gpu }) {
  const { pausar, reanudar, noEsJuego } = usePausa();
  if (gpu.bloqueo === "juego") {
    const exe = gpu.juego_exe;
    return exe ? (
      <Boton icono={Gamepad2} pequeno title={`Los turnos no se volverán a parar con ${exe}`} onClick={() => noEsJuego(exe)}>
        No es un juego
      </Boton>
    ) : null;
  }
  if (gpu.bloqueo)
    return (
      <Boton icono={Play} tipo="primario" pequeno onClick={reanudar}>
        Reanudar
      </Boton>
    );
  return (
    <Menu
      derecha
      boton={(abrir) => (
        <Boton icono={Pause} pequeno onClick={abrir}>
          Pausar turnos
        </Boton>
      )}
    >
      {(cerrar) => <Ratos elegir={(min) => (cerrar(), pausar(min))} />}
    </Menu>
  );
}

/** Junto al logo: pausa los turnos, un rato o hasta reanudar, y enseña lo que queda. Discreto mientras no hay pausa. */
export function PausaLateral({ gpu }: { gpu: Gpu }) {
  const { pausar, reanudar, noEsJuego } = usePausa();
  const juego = gpu.bloqueo === "juego";
  const hasta = gpu.bloqueo && !juego ? gpu.pausa_hasta : null;
  const titulo = juego ? `Turnos parados por un juego${gpu.juego_exe ? `: ${gpu.juego_exe}` : ""}` : hasta ? `Turnos en pausa hasta las ${hora(hasta)}` : gpu.bloqueo ? "Turnos en pausa hasta reanudar" : "Pausar los turnos de la gráfica";
  return (
    <Menu
      derecha
      boton={(abrir) => (
        <button type="button" className={gpu.bloqueo ? "pausa-lateral puesta" : "pausa-lateral"} onClick={abrir} title={titulo} aria-label={titulo}>
          {juego ? <Gamepad2 size={14} /> : <Pause size={14} />}
          {gpu.bloqueo && <span>{juego ? "juego" : hasta ? queda(hasta) : "pausa"}</span>}
        </button>
      )}
    >
      {(cerrar) => (
        <>
          {juego ? (
            gpu.juego_exe ? (
              <OpcionMenu icono={Gamepad2} onClick={() => (cerrar(), noEsJuego(gpu.juego_exe!))} detalle={`No volver a parar con ${gpu.juego_exe}`}>
                No es un juego
              </OpcionMenu>
            ) : (
              <div className="menu-titulo">Hay un juego abierto</div>
            )
          ) : (
            <>
              {gpu.bloqueo && (
                <>
                  <OpcionMenu icono={Play} onClick={() => (cerrar(), reanudar())}>
                    Reanudar ahora
                  </OpcionMenu>
                  <div className="menu-separador" />
                </>
              )}
              <div className="menu-titulo">{gpu.bloqueo ? "Cambiar la pausa" : "Pausar los turnos"}</div>
              <Ratos elegir={(min) => (cerrar(), pausar(min))} />
            </>
          )}
        </>
      )}
    </Menu>
  );
}
