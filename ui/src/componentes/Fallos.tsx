import { RotateCw, TriangleAlert } from "lucide-react";
import { Component, type ErrorInfo, type ReactNode } from "react";
import { FalloOrden, fallo } from "../api";
import { Boton } from "./comunes";

/** Lo que ya se ha mandado: lo mismo, una vez, y como mucho unos pocos por página. */
const dichos = new Set<string>();

/** Apunta un error de la interfaz en el registro de K-Lab. Los de las órdenes no: ya se enseñan a quien las ha dado. */
function apuntar(e: unknown, pila = "") {
  if (e instanceof FalloOrden || typeof e === "string") return;
  const que = e instanceof Error ? `${e.name}: ${e.message}` : String(e);
  if (dichos.has(que) || dichos.size >= 10) return;
  dichos.add(que);
  fallo(que, `${location.hash || "#/"} · ${navigator.userAgent}`, `${(e instanceof Error && e.stack) || ""}${pila}`).catch(() => {});
}

export function vigilarFallos() {
  window.addEventListener("error", (e) => e.error && apuntar(e.error));
  window.addEventListener("unhandledrejection", (e) => apuntar(e.reason));
}

/** Si algo de dentro falla al dibujarse, se dice en su sitio: sin esto, la ventana entera se queda en blanco. `todo`: envuelve K-Lab entero. */
export default class Fallos extends Component<{ children: ReactNode; todo?: boolean }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    apuntar(error, `\nEn:${info.componentStack ?? ""}`);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="fallo" role="alert">
        <TriangleAlert size={28} />
        <strong>{this.props.todo ? "K-Lab no se ha podido enseñar" : "Esto no se ha podido enseñar"}</strong>
        <span>{this.props.todo ? "Solo falla la página: los programas y los modelos siguen en marcha." : "Lo demás sigue funcionando."} El fallo queda apuntado en el registro de K-Lab, en Ajustes.</span>
        <code>{error.message}</code>
        <div>
          <Boton onClick={() => this.setState({ error: null })}>Probar otra vez</Boton>
          <Boton icono={RotateCw} tipo="primario" onClick={() => location.reload()}>
            Recargar K-Lab
          </Boton>
        </div>
      </div>
    );
  }
}
