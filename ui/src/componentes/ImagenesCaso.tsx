import { History, ImagePlus, Loader2, X } from "lucide-react";
import { useRef, useState } from "react";
import { useKLab } from "../estado";
import { reutilizar, sinExtension, subirImagen, urlPartida } from "../imagenPartida";
import { plural } from "../formato";

import Guardadas from "./Guardadas";
import GuardarSiempre from "./GuardarSiempre";

export const MAX_IMAGENES = 10;

interface Props {
  imagenes: string[];
  onImagenes: (f: (l: string[]) => string[]) => void;
  /** Qué es cada una, si no son una lista sin más: entonces no caben más que estas. */
  nombres?: string[];
  /** Cuántas caben, si no llevan nombre. */
  maximo?: number;
  /** De cuánto en cuánto van sus lados. */
  multiplo?: number;
}

/** Las imágenes de las que parte un caso: se eligen, se arrastran o se pegan. Con varias, el número es el que se usa en la instrucción. */
export default function ImagenesCaso({ imagenes, onImagenes, nombres, maximo = MAX_IMAGENES, multiplo }: Props) {
  const { hacer } = useKLab();
  const archivo = useRef<HTMLInputElement>(null);
  const [subiendo, setSubiendo] = useState(0);
  const [encima, setEncima] = useState(false);
  const [eligiendo, setEligiendo] = useState(false);
  const libres = (nombres?.length ?? maximo) - imagenes.length - subiendo;

  const meter = async (l: Iterable<File>) => {
    const fotos = [...l].filter((f) => f.type.startsWith("image/")).slice(0, libres);
    if (!fotos.length) return;
    setSubiendo((n) => n + fotos.length);
    // De una en una: así quedan en el orden en que se han elegido.
    for (const f of fotos) {
      await hacer("No se pudo añadir la imagen", async () => {
        const nombre = await subirImagen(f, multiplo, sinExtension(f));
        onImagenes((x) => [...x, nombre]);
      });
      setSubiendo((n) => n - 1);
    }
  };

  return (
    <div
      className={encima ? "sb-partida encima" : "sb-partida"}
      onDragOver={(e) => {
        e.preventDefault();
        setEncima(true);
      }}
      onDragLeave={() => setEncima(false)}
      onDrop={(e) => {
        e.preventDefault();
        setEncima(false);
        meter(e.dataTransfer.files);
      }}
      onPaste={(e) => meter(e.clipboardData.files)}
    >
      {imagenes.map((n, i) => (
        <span key={`${n}${i}`} className="sb-mini">
          <img src={urlPartida(n)} alt={`Imagen ${i + 1}`} />
          {nombres ? nombres.length > 1 && <b>{nombres[i]}</b> : imagenes.length > 1 && <b>{i + 1}</b>}
          <button type="button" title="Quitar la imagen" onClick={() => onImagenes((l) => l.filter((_, k) => k !== i))}>
            <X size={13} />
          </button>
        </span>
      ))}
      {subiendo > 0 && (
        <span className="sb-mini sb-mini-sube" title={`Preparando ${plural(subiendo, "imagen", "imágenes")}`}>
          <Loader2 size={18} className="girar" />
        </span>
      )}
      {libres > 0 && (
        <button type="button" className="sb-mini sb-mini-mas" title="Elige una imagen, arrástrala aquí o pégala" onClick={() => archivo.current?.click()}>
          <ImagePlus size={18} />
          {nombres ? nombres[imagenes.length + subiendo] : imagenes.length ? "Otra" : "Imagen"}
        </button>
      )}
      {libres > 0 && (
        <button type="button" className="sb-mini sb-mini-mas" title="Una de las imágenes que ya has usado" onClick={() => setEligiendo(true)}>
          <History size={18} />
          Ya usadas
        </button>
      )}
      {eligiendo && (
        <Guardadas
          que="imagenes"
          puestas={imagenes}
          onCerrar={() => setEligiendo(false)}
          onElegir={(p) => {
            setEligiendo(false);
            hacer("No se pudo añadir la imagen", async () => {
              const n = await reutilizar(p.archivo, multiplo ?? 32, p.nombre);
              onImagenes((x) => [...x, n]);
            });
          }}
        />
      )}
      {imagenes.length > 0 && <GuardarSiempre que="imagenes" archivos={imagenes} />}
      <input ref={archivo} type="file" accept="image/*" multiple hidden onChange={(e) => (meter(e.target.files ?? []), (e.target.value = ""))} />
    </div>
  );
}
