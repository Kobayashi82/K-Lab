// Números y tiempos como se leen en español.

const nf = (d: number) => new Intl.NumberFormat("es-ES", { maximumFractionDigits: d, minimumFractionDigits: d });

export function hace(segundos: number | null | undefined): string {
  if (!segundos) return "—";
  const s = Math.max(0, Date.now() / 1000 - segundos);
  return duracion(s);
}

export function duracion(s: number): string {
  if (s < 60) return `${Math.round(s)} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  if (s < 86400) {
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    return m ? `${h} h ${m} min` : `${h} h`;
  }
  const d = Math.floor(s / 86400);
  return `${d} ${d === 1 ? "día" : "días"} ${Math.floor((s % 86400) / 3600)} h`;
}

/** MiB o MB con su unidad: «842 MB», «8,7 GB». */
export function memoria(mb: number | null | undefined): string {
  if (mb == null) return "—";
  if (mb < 1024) return `${Math.round(mb)} MB`;
  return `${nf(mb < 10240 ? 1 : 0).format(mb / 1024)} GB`;
}

/** Lo que mide un archivo: «512 B», «12 KB», «3 MB». */
export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1048576) return `${Math.round(n / 1024)} KB`;
  if (n < 10485760) return `${nf(1).format(n / 1048576)} MB`;
  return memoria(n / 1048576);
}

export function porcentaje(n: number, d = 0): string {
  return `${nf(d).format(n)} %`;
}

export function hora(t: number): string {
  const f = new Date(t * 1000);
  const hoy = new Date();
  const misma = f.toDateString() === hoy.toDateString();
  const hh = f.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" });
  return misma ? hh : `${f.toLocaleDateString("es-ES", { day: "numeric", month: "short" })} ${hh}`;
}

/** `hoy`, `ayer` o `24 dic`. */
export function dia(f: Date): string {
  const dias = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(f).setHours(0, 0, 0, 0)) / 86_400_000);
  return dias === 0 ? "hoy" : dias === 1 ? "ayer" : f.toLocaleDateString("es-ES", { day: "numeric", month: "short" });
}

/** Cuándo ha sido, para leerlo dentro de una frase. */
export function elDia(t: number): string {
  const f = new Date(t * 1000);
  const d = dia(f);
  return `${/^\d/.test(d) ? "el " : ""}${d} a las ${f.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" })}`;
}

export function plural(n: number, uno: string, varios: string): string {
  return `${n} ${n === 1 ? uno : varios}`;
}
