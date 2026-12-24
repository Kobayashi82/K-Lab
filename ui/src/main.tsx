import "./movil";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { enVentana } from "./api";
import App from "./App";
import Fallos, { vigilarFallos } from "./componentes/Fallos";
import "./estilos.css";

// Sin el menú del botón derecho de WebView2. Las pestañas tienen el suyo, y las webs de los programas, dentro de su marco, también.
if (enVentana) document.addEventListener("contextmenu", (e) => e.preventDefault());

vigilarFallos();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Fallos todo>
      <App />
    </Fallos>
  </StrictMode>,
);
