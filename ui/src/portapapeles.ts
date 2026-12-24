/**
 * Copia un texto. Desde otro equipo de la red se entra por http, y ahí el navegador no da `navigator.clipboard`: se copia
 * como antes, desde un cuadro que no se ve.
 */
export async function alPortapapeles(t: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(t);
    return true;
  } catch {
    const c = document.createElement("textarea");
    c.value = t;
    c.readOnly = true;
    c.style.cssText = "position:fixed;top:0;opacity:0";
    const antes = document.activeElement as HTMLElement | null;
    document.body.append(c);
    c.select();
    const bien = document.execCommand("copy");
    c.remove();
    antes?.focus();
    return bien;
  }
}
