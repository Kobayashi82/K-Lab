import { AppWindow } from "lucide-react";
import type { Ficha, Foto } from "../api";
import { memoria } from "../formato";
import { Avatar, Barra } from "./comunes";

/** Los que se enseñan; los demás, en Rendimiento. */
const CABEN = 3;

/** Quién usa la gráfica: los programas de K-Lab y los ajenos que ocupan de verdad, quién tiene el turno y quién lo espera. */
export default function UsaGrafica({ foto, onClick }: { foto: Foto; onClick: () => void }) {
  const gpu = foto.gpu;
  if (!gpu) return null;
  const nombreDe = (cliente: string) => foto.programas.find((p) => p.id === cliente)?.nombre ?? (cliente === "k-lab" ? "K-Lab" : cliente);
  const suyos = new Set(foto.programas.map((p) => p.nombre.toLowerCase()));
  const juego = gpu.bloqueo === "juego" ? (gpu.juego_exe ?? "").replace(/\.exe$/i, "") : "";
  const total = gpu.medidor?.gpu.total ?? 12282;
  const usan: { nombre: string; vram: number; p?: Ficha }[] = [
    ...foto.programas.filter((p) => p.ahora.vram_mb >= 200).map((p) => ({ nombre: p.nombre, vram: p.ahora.vram_mb, p })),
    // Un navegador o un editor también ocupan algo: solo los que se llevan un buen trozo.
    ...(gpu.medidor?.grupos ?? []).filter((x) => !x.windows && x.vram >= 500 && !suyos.has(x.nombre.toLowerCase())).map((x) => ({ nombre: x.nombre, vram: x.vram })),
  ].sort((a, b) => b.vram - a.vram);
  const nombres = (l: { cliente: string }[]) => [...new Set(l.map((t) => nombreDe(t.cliente)))];
  // El que tiene el turno y ya sale arriba no se repite: Libra hablando para Radio Slop sí dice las dos cosas.
  const turno = nombres([...gpu.activos, ...gpu.avisando]).filter((n) => !usan.some((u) => u.nombre === n));
  const cola = nombres(gpu.cola);
  const fila = (que: string, quien: string) => (
    <div className="medidor-fila tenue">
      <span>{que}</span>
      <span className="usa-nombre">{quien}</span>
    </div>
  );
  return (
    <button type="button" className="medidor" onClick={onClick}>
      <div className="medidor-cabeza">
        <strong>LA GRÁFICA AHORA</strong>
        {!usan.length && !turno.length && !gpu.bloqueo && <span className="usa-libre">libre</span>}
      </div>
      {usan.slice(0, CABEN).map((u) => (
        <div key={u.nombre} className="usa-fila">
          {u.p ? (
            <Avatar p={u.p} />
          ) : (
            <span className="avatar usa-ajeno">
              <AppWindow size={14} />
            </span>
          )}
          <div className="medidor-linea">
            <div className="medidor-fila">
              <span className="usa-nombre">{u.nombre}</span>
              <span>{memoria(u.vram)}</span>
            </div>
            <Barra valor={u.vram} total={total} alto={4} color="var(--acento)" />
          </div>
        </div>
      ))}
      {usan.length > CABEN && <div className="medidor-fila tenue">y {usan.length - CABEN} más</div>}
      {turno.length > 0 && fila("Turno", turno.join(", "))}
      {cola.length > 0 && fila("En cola", cola.join(", "))}
      {gpu.bloqueo && fila("Turnos en pausa", juego)}
    </button>
  );
}
