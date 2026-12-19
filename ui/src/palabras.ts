// En qué se equivoca quien escribe lo que oye: palabra por palabra, sin contar mayúsculas ni puntuación.

/** Una palabra de lo que ha escrito, o una que falta. */
export interface Palabra {
  que: "bien" | "cambiada" | "sobra" | "falta";
  /** Como la ha escrito; en las que faltan, vacía. */
  oida: string;
  /** La que tocaba, en las cambiadas y en las que faltan. */
  era: string;
}

export interface Nota {
  palabras: Palabra[];
  fallos: number;
  /** Las que hay en el texto bueno. */
  total: number;
}

const limpia = (s: string) =>
  s
    .normalize("NFC")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

/** Las palabras de un texto, como se comparan y como están escritas. «Wi-Fi» son dos: se escribe de las dos maneras. */
function partir(s: string) {
  return s.split(/\s+/).flatMap((t) => {
    const l = limpia(t).split(" ").filter(Boolean);
    return l.map((clave) => ({ clave, vista: l.length === 1 ? t : clave }));
  });
}

function contra(oido: string, bueno: string): Nota {
  const [a, b] = [partir(oido), partir(bueno)];
  // Lo mínimo que hay que cambiar para pasar de uno a otro.
  const d = Array.from({ length: a.length + 1 }, (_, i) => {
    const f = new Uint32Array(b.length + 1);
    f[0] = i;
    return f;
  });
  for (let j = 0; j <= b.length; j++) d[0][j] = j;
  for (let i = 1; i <= a.length; i++) for (let j = 1; j <= b.length; j++) d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1].clave === b[j - 1].clave ? 0 : 1));
  const palabras: Palabra[] = [];
  let [i, j] = [a.length, b.length];
  while (i || j) {
    const igual = i > 0 && j > 0 && a[i - 1].clave === b[j - 1].clave;
    if (i && j && d[i][j] === d[i - 1][j - 1] + (igual ? 0 : 1)) palabras.push({ que: igual ? "bien" : "cambiada", oida: a[--i].vista, era: b[--j].vista });
    else if (i && d[i][j] === d[i - 1][j] + 1) palabras.push({ que: "sobra", oida: a[--i].vista, era: "" });
    else palabras.push({ que: "falta", oida: "", era: b[--j].vista });
  }
  return { palabras: palabras.reverse(), fallos: d[a.length][b.length], total: b.length };
}

/** Lo que falla un texto frente al bueno. Si el bueno se puede escribir de otra manera, cuenta la que más se parezca. */
export function corregir(oido: string, bueno: string, otra?: string): Nota {
  const n = contra(oido, bueno);
  if (!otra?.trim()) return n;
  const m = contra(oido, otra);
  return m.fallos * n.total < n.fallos * m.total ? m : n;
}
