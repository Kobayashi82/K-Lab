// La app de Android (android/): lo que la web sabe de ella y lo que le ofrece.
declare global {
  interface Window {
    /** Lo que se le puede pedir a la app (MainActivity, Bridge). */
    KLabApp?: { version(): string; openOutside(url: string): void };
    klabAtras?: () => boolean;
  }
}

/** La versión de la app en la que va esta página; fuera de ella, nada. */
export const versionApp: string | null = window.KLabApp?.version() ?? null;

/** Si la versión `a` es más nueva que la `b`. */
export function masNueva(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split(".").map(Number));
  for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0);
  return false;
}

/**
 * El botón «atrás» del móvil: cierra lo que esté por encima de la página. `false`: no había nada, y la app vuelve a la
 * página anterior. La ficha de un programa no cuenta, porque ya es una entrada del historial.
 */
window.klabAtras = () => {
  if (document.querySelector(".menu, .velo, .velo-registro")) {
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    return true;
  }
  const lateral = document.querySelector<HTMLElement>(".velo-lateral");
  lateral?.click();
  return !!lateral;
};
