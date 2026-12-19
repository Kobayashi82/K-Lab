const RATOS = [5, 10, 15, 30, 60, 120, 240, 0];
export const rato = (m: number) => (m === 0 ? "Nunca" : m === 1 ? "1 minuto" : m < 60 || m % 60 ? `${m} minutos` : m === 60 ? "1 hora" : `${m / 60} horas`);

/** Tras cuánto tiempo sin uso. Con `general`, se puede dejar el de los ajustes (`null`), que dice cuánto es. */
export default function Rato({ valor, general, poner, titulo }: { valor: number | null; general?: number; poner: (v: number | null) => void; titulo: string }) {
  const orden = (m: number) => m || Infinity;
  const salen = [...new Set([...RATOS, ...(valor === null ? [] : [valor])])].sort((a, b) => orden(a) - orden(b));
  return (
    <select value={valor ?? "general"} aria-label={titulo} onChange={(e) => poner(e.target.value === "general" ? null : Number(e.target.value))}>
      {general !== undefined && <option value="general">{`General: ${rato(general).toLowerCase()}`}</option>}
      {salen.map((m) => (
        <option key={m} value={m}>
          {rato(m)}
        </option>
      ))}
    </select>
  );
}
