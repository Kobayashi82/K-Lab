// Si dos respuestas dicen lo mismo, aunque una lleve un punto al final, comillas o mayúsculas.

const limpia = (s: string) =>
  s
    .normalize("NFC")
    .toLowerCase()
    .replace(/\s+/g, " ")
    .replace(/^[\s"'«»“”‘’`*.]+|[\s"'«»“”‘’`*.]+$/g, "");

/** Un JSON con sus claves en orden, esté como esté escrito; si no lo es, nada. */
function json(s: string): string | null {
  const t = s.trim().replace(/^```(?:json)?\s*|\s*```$/g, "");
  if (!/^[[{]/.test(t)) return null;
  try {
    return JSON.stringify(JSON.parse(t), (_, v) => (v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v));
  } catch {
    return null;
  }
}

export function iguales(a: string, b: string): boolean {
  if (limpia(a) === limpia(b)) return true;
  const x = json(a);
  return x !== null && x === json(b);
}
