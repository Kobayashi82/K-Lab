import { sandboxAudio } from "./api";

/** Con lo que trabajan todos los modelos que oyen. */
const HZ = 16000;
const MAX_SEGUNDOS = 300;
/** La muestra de una voz va con toda su calidad: si se pierde aquí, no la puede clonar nadie. */
const HZ_MUESTRA = 44100;
const MAX_MUESTRA = 30;

/** Un WAV de 16 bits y un canal. */
function aWav(m: Float32Array, hz: number): Blob {
  const v = new DataView(new ArrayBuffer(44 + m.length * 2));
  const letras = (i: number, s: string) => [...s].forEach((c, k) => v.setUint8(i + k, c.charCodeAt(0)));
  letras(0, "RIFF");
  v.setUint32(4, 36 + m.length * 2, true);
  letras(8, "WAVEfmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, hz, true);
  v.setUint32(28, hz * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  letras(36, "data");
  v.setUint32(40, m.length * 2, true);
  m.forEach((x, i) => v.setInt16(44 + i * 2, Math.round(Math.max(-1, Math.min(1, x)) * 32767), true));
  return new Blob([v], { type: "audio/wav" });
}

const enBase64 = (b: Blob) =>
  new Promise<string>((bien, mal) => {
    const l = new FileReader();
    l.onload = () => bien(String(l.result).split(",")[1]);
    l.onerror = () => mal(l.error);
    l.readAsDataURL(b);
  });

/** Deja un audio, o lo que suene en un vídeo, listo para una prueba y lo guarda en el PC; devuelve su nombre. `muestra`: es la voz que
 *  hay que clonar, y si es larga se queda con el principio. */
export async function subirAudio(archivo: Blob, muestra = false, nombre = ""): Promise<string> {
  const hz = muestra ? HZ_MUESTRA : HZ;
  // Uno de mentira, para abrirlo: lo pasa él mismo a esa frecuencia.
  const audio = await new OfflineAudioContext(1, 1, hz).decodeAudioData(await archivo.arrayBuffer()).catch(() => {
    throw new Error("Ese archivo no es un audio que se pueda abrir.");
  });
  if (!muestra && audio.duration > MAX_SEGUNDOS) throw new Error("El audio puede durar 5 minutos como mucho.");
  const c = new OfflineAudioContext(1, muestra ? Math.min(audio.length, MAX_MUESTRA * hz) : audio.length, hz);
  const s = c.createBufferSource();
  s.buffer = audio;
  // Al ir a un solo canal, mezcla los que haya.
  s.connect(c.destination);
  s.start();
  return await sandboxAudio(await enBase64(aWav((await c.startRendering()).getChannelData(0), hz)), muestra, nombre);
}

export const urlAudio = (nombre: string) => `/sandbox/audios/${nombre}`;

/** El micrófono solo se puede usar en este PC o por HTTPS. */
export const hayMicro = () => !!navigator.mediaDevices?.getUserMedia && "MediaRecorder" in window;

/** Empieza a grabar. Lo que devuelve para, y da lo grabado. */
export async function grabar(): Promise<() => Promise<Blob>> {
  // Tal como se oye: sin los arreglos del navegador, que se notarían en lo que entiende cada modelo.
  const micro = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false } }).catch(() => {
    throw new Error("No se puede usar el micrófono: puede que no haya o que no le hayas dado permiso.");
  });
  const g = new MediaRecorder(micro);
  const trozos: Blob[] = [];
  g.ondataavailable = (e) => trozos.push(e.data);
  const fin = new Promise<Blob>((bien) => (g.onstop = () => bien(new Blob(trozos, { type: g.mimeType }))));
  g.start();
  return () => {
    if (g.state !== "inactive") g.stop();
    micro.getTracks().forEach((t) => t.stop());
    return fin;
  };
}
