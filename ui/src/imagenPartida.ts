import { sandboxImagen } from "./api";

/** Lo que ocupa la imagen que llega a los modelos: un megapíxel, con el que trabajan todos los flujos de edición. */
const PIXELES = 1024 * 1024;
const MINIMO = 256;

/**
 * Deja una imagen lista para una prueba de edición y la guarda en el PC; devuelve su nombre. Se gira como diga la cámara, se
 * reduce a un megapíxel y se recorta lo justo para que sus lados sean múltiplos de `multiplo` (32 en las de edición, 64 en las
 * de vídeo): si no, cada flujo la recortaría a su manera y las respuestas no casarían con la original.
 */
export async function subirImagen(archivo: Blob, multiplo = 32): Promise<string> {
  const foto = await createImageBitmap(archivo).catch(() => {
    throw new Error("Ese archivo no es una imagen que se pueda abrir.");
  });
  try {
    const escala = Math.min(1, Math.sqrt(PIXELES / (foto.width * foto.height)));
    const lado = (x: number) => Math.floor((x * escala) / multiplo + 0.001) * multiplo;
    const [ancho, alto] = [lado(foto.width), lado(foto.height)];
    if (Math.min(ancho, alto) < MINIMO) throw new Error(`La imagen es demasiado pequeña o alargada: tiene que medir al menos ${MINIMO} px de lado.`);
    const lienzo = document.createElement("canvas");
    [lienzo.width, lienzo.height] = [ancho, alto];
    const c = lienzo.getContext("2d", { alpha: false })!;
    // Lo transparente, en blanco: algunos flujos lo tomarían por una máscara.
    c.fillStyle = "#fff";
    c.fillRect(0, 0, ancho, alto);
    c.imageSmoothingQuality = "high";
    const cubre = Math.max(ancho / foto.width, alto / foto.height);
    const [w, h] = [foto.width * cubre, foto.height * cubre];
    c.drawImage(foto, (ancho - w) / 2, (alto - h) / 2, w, h);
    return await sandboxImagen(lienzo.toDataURL("image/png").split(",")[1]);
  } finally {
    foto.close();
  }
}

export const urlPartida = (nombre: string) => `/sandbox/imagenes/${nombre}`;
