// Hablar con K-Lab: por `POST /api/<orden>` en JSON, desde el navegador (red de casa o KobaNet) y desde la aplicación
// de escritorio, que carga esta misma web. Con la interfaz que lleva el exe, por el comando `api` de Tauri, que hace lo mismo.
import { invoke } from "@tauri-apps/api/core";

/** Con la interfaz que lleva el exe (tauri.localhost): las órdenes van por el comando `api` de Tauri. */
const enTauri = "__TAURI_INTERNALS__" in window && location.hostname === "tauri.localhost";
/**
 * En la aplicación de escritorio. Normalmente carga la interfaz desde la web de K-Lab (http://127.0.0.1:7120/?ventana),
 * para que las webs de los programas en sus pestañas sean del mismo sitio; entonces las órdenes van por la web.
 */
export const enVentana = enTauri || new URLSearchParams(location.search).has("ventana");

export interface PeticionLlm { id: number; cuando: number; programa: string | null; quien: string; modelo: string; estado: "turno" | "motor" | "responde" | "bien" | "mal" | "cortada"; codigo: number | null; turno_s: number | null; primera_s: number | null; total_s: number | null; tokens: number | null }
export interface EstadoLlm { puerto: number; motor: number; escucha: boolean; encendido: boolean; cargados: { modelo: string; estado: string; quien: string | null; cuando: number | null; fijo: boolean }[]; peticiones: PeticionLlm[] }
export interface Accion { nombre?: string; lanzador: string; consola?: { ejecutar: string } | null; argumentos: string[]; en_marcha: boolean; copia: string[]; aviso: string }
export interface Proceso { exe?: string; contiene?: string }
export interface Carpeta { nombre: string; ruta: string }
/** Un registro que se ve en la ficha: la consola que guarda K-Lab o uno que escribe el propio programa. */
/** Lo que tarda en saberse de un programa. */
export interface Instalada { version: string; detalle: string; fecha: string | null; origen: string | null }
export interface Paquete { nombre: string; version: string; clave: boolean }
export interface EntornoPython { ruta: string; python: string | null; cuda: string | null; paquetes: Paquete[]; avisos: string[] }
export interface Medida { cuando: number; partes: { nombre: string; bytes: number; archivos: number }[] }
export interface Detalle { version: Instalada | null; version_error: string | null; entornos: EntornoPython[]; disco: Medida | null; midiendo: boolean }
export interface Modelo { grupo: string; carpeta: string; nombre: string; ruta: string; bytes: number; partes: number; formato: string; variante: string | null; usan: string[]; /** Los motores que se están probando en el Sandbox y lo usan. */ candidatos: string[] }
export interface ArchivoConfiguracion { texto: string; marca: string; formato: string; copias: string[] }
/** Un ajuste importante, para el formulario (su valor se pide aparte). */
export type Ajuste = { en: string; titulo: string; ayuda: string } & (
  | { tipo: "si"; si: string; no: string }
  | { tipo: "numero"; minimo: number; maximo: number; unidad: string }
  | { tipo: "opciones"; opciones: { valor: string; texto: string }[] }
);
export interface Cambio { titulo: string; texto: string; fecha: string; url: string }
export interface Novedad { nombre: string; instalada: string; ultima: string; hay: boolean; avisar: boolean; fecha: string | null; bytes: number | null; cambios: Cambio[]; url: string | null; aviso: string | null; grande: boolean; error: string | null; error_desde: number | null }
/** Lo que no se puede comprobar; `avisar`: la dirección ya no vale o lleva más de un día fallando. */
export interface FalloComprobar { nodo: string; motivo: string; desde: number; avisar: boolean }
/** `retenido`: por qué no se puede subir suelto; vacío, se puede. */
export interface PaqueteViejo { entorno: string; nombre: string; instalada: string; ultima: string; retenido: string[] }
export interface NovedadesDe { cuando: number; programa: Novedad | null; nodos: Novedad[]; paquetes: PaqueteViejo[]; faltan: string[]; paquetes_error: string | null; nodos_con_copia: string[] }
export type Pedido = { que: "programa" } | { que: "nodos"; nombres: string[] } | { que: "paquetes"; entorno: string; nombres: string[] } | { que: "volver" } | { que: "volver_nodo"; nombre: string };
export interface Trabajo { que: string; paso: string; /** Lo que lleva bajado, en bytes, si se sabe. */ progreso?: { hecho: number; total: number; velocidad: number }; inicio: number; fin: number | null; bien: boolean; mensaje: string }
export interface Registro { nombre: string; ruta: string; existe: boolean; consola: boolean }
/** Un trozo de un registro: con `nuevo`, sustituye a lo que se tenía; si no, va a continuación. */
export interface Trozo { texto: string; fin: number; tamano: number; nuevo: boolean; omitido: number; modificado: number | null }
export interface Pid { pid: number; nombre: string; exe: string; memoria_mb: number; cpu: number; vram_mb: number; gpu: number }
export interface Ahora { encendido: boolean; puertos: number[]; procesos: Pid[]; desde: number | null; memoria_mb: number; cpu: number; vram_mb: number; gpu: number }
export interface Ficha {
  id: string;
  nombre: string;
  categoria: string;
  propio: boolean;
  descripcion: string;
  carpeta: string;
  ruta: string;
  manifiesto: string;
  web: string | null;
  icono: string | null;
  carpetas: Carpeta[];
  gpu: string[];
  arrancar: Accion[];
  cerrar: Accion | null;
  actualizar: Accion | null;
  estado: { puertos: number[]; procesos: Proceso[] };
  notas: string[];
  ahora: Ahora;
  avisos: string[];
  elegido: number;
  imagen: string | null;
  /** Lo cambiado desde K-Lab encima del manifiesto. */
  cambiado: { descripcion: boolean; carpetas: boolean };
  registros: Registro[];
  configuracion: Carpeta[];
  ajustes: Ajuste[];
  python: string[];
  paquetes_sueltos: boolean;
  /** Si es el motor de los modelos de lenguaje. */
  pasarela: { puerto: number; motor: number } | null;
  /** Si es un motor de voz. */
  voz: { hace: "hablar" | "oir"; motor: number; recurso: string | null; normal: boolean } | null;
  nuevo: { cuando: number; ultima: string; hay: boolean; avisar: boolean; bytes: number | null; nodos: number; paquetes: number; fallos: FalloComprobar[] } | null;
  /** Se está mirando ahora si hay versiones nuevas. */
  mirando: boolean;
  trabajo: Trabajo | null;
  /** La versión a la que se puede volver. */
  anterior: string | null;
  /** El recurso que se descarga para que deje la gráfica sin cerrarlo. */
  suelta: string | null;
  /** Su trato cuando la gráfica se llena; nada si no la usa o va por turnos. */
  trato: Trato | null;
  /** Cuándo suelta su modelo y cuándo se cierra; nada si no lo abre K-Lab por una petición. */
  reposo: Reposo | null;
}
/** En minutos: 0, nunca; `null`, lo general. */
export interface Reposo { de_klab: boolean; /** Lo que se dijo al abrirlo (`--temporal=60`). */ esta_vez: number | null; cerrar_min: number | null; descargar_min: number | null }
export interface SinUso { descargar_min: number; cerrar_min: number }
export interface Trato { prioridad: "alta" | "normal" | "baja"; liberar_min: number; pico: number | null }
/** Un programa necesita sitio en la gráfica: si se cierran (o se descargan) otros. MB. */
export interface Hueco { id: number; quien: string; nombre: string; necesita: number; libre: number; programas: { id: string; nombre: string; vram: number; usando: boolean; cierra: boolean }[] }
export type Resultado = "Bien" | "Arreglado" | "Mal" | "Aviso";
export interface Comprobacion { seccion: string; indice: number; grupo: string; temporal: boolean; que: string; resultado: Resultado; detalle: string; motivo: string }
export interface Sistema { cpu_nombre: string; nucleos: number; cpu: number; cpu_suave: number; ram_usada_mb: number; ram_total_mb: number; swap_usada_mb: number; swap_total_mb: number; vram_procesos_mb: number }
export interface Direccion { nombre: string; url: string }
/** Un punto de lo medido (app/src/historia.rs): MB, %, °C y W; `p` = cada programa, [VRAM, RAM]. */
export interface Punto { t: number; vram: number; ram: number; cpu: number; uso: number; temp: number; w: number; p: Record<string, [number, number]> }

// Los turnos de la gráfica (app/src/reparto.rs)
export interface Turno { id: string; cliente: string; necesita: string[]; prioridad: string; estado: string; lleva?: number; posicion?: number; motivo?: string; empieza_en?: number }
/** Los procesos de un programa que no es de K-Lab, o todos los de Windows. */
export interface Grupo { nombre: string; windows: boolean; vram: number; ram: number; cpu: number; gpu: number }
/** Lo que ocupa un recurso: `medido`, lo aprendido de sus últimas cargas (`picos`); si no hay, el de partida (`ajuste`). */
export interface Tamano { mib: number; ajuste: number; compartido: boolean; medido: number | null; picos: number[] | null; ahora: number | null }
export interface AjustesGpu {
  presupuesto_mib: number;
  sin_uso_s: number;
  juegos_auto: boolean;
  juegos_excluir: string[];
  juegos_siempre: string[];
  juegos_solo_delante: string[];
  juego_vram_mib: number;
  juego_uso: number;
  aviso_s: number;
}
export interface Cargado { recurso: string; cliente: string | null; mib: number; sin_usar_s: number }
export interface Evento { t: number; evento: string; motivo?: string | null; cliente?: string; recurso?: string; necesita?: string[]; prioridad?: string; turno?: string }
export interface Gpu {
  bloqueo: string | null;
  juego_exe: string | null;
  pausa_hasta: number | null;
  presupuesto_mib: number;
  ajena_mib: number;
  en_uso_mib: number;
  activos: Turno[];
  avisando: Turno[];
  cola: Turno[];
  historial: Evento[];
  cargados: Cargado[];
  tamanos: Record<string, Tamano>;
  medidor: {
    gpu: { usada: number; total: number; uso: number; uso_suave: number; temp: number; w: number; w_max: number; ventilador: number; reloj: number; nombre: string; compartida: number };
    grupos: Grupo[];
  } | null;
}

export interface Foto {
  version: string;
  raiz: string;
  repo: string;
  direcciones: Direccion[];
  categorias: string[];
  /** Los textos de las categorías cambiados desde K-Lab. */
  textos: Record<string, string>;
  sistema: Sistema;
  programas: Ficha[];
  errores: string[];
  /** Cambia con cada versión de la interfaz. */
  interfaz: string;
  /** Lo que le pasa al propio K-Lab, uno por tema (`certificado`, `web`, `datos: <archivo>`…). */
  avisos: { tema: string; texto: string }[];
  /** Los que no arrancaron la última vez. */
  caidos: { id: string; texto: string; cuando: number }[];
  /** Los que llevan un rato esperando la gráfica. */
  esperas: { cliente: string; motivo: string }[];
  disco: { unidad: string; libre: number; poco: boolean };
  entorno: Comprobacion[];
  gpu: Gpu | null;
  huecos: Hueco[];
  modelos: EstadoModelos;
  /** La prueba del Sandbox en marcha y cuánto lleva (0 a 100) o, sin `va`, la que ha acabado y no se ha visto. */
  sandbox: { prueba: string; nombre: string; va: number | null } | null;
  /** Lo general, en minutos. */
  sin_uso: SinUso;
  /** De hace cuántos segundos es, si medir tarda (el PC, muy cargado). */
  hace_s?: number;
}

/** Un modelo con archivos nuevos en su página. `a_mano`: por qué no se puede actualizar desde aquí. */
export interface ModeloNuevo { repo: string; nombre: string; commit: string; fecha: string; bytes: number; archivos: number; cambios: Cambio[]; avisos: string[]; a_mano: string | null; usan: string[]; modelos: string[] }
/** El de antes, guardado hasta que se diga que el nuevo funciona. `probado`: K-Lab ha visto que carga. */
export interface ModeloAnterior { repo: string; nombre: string; cuando: number; bytes: number; probado: boolean; usan: string[] }
export interface EstadoModelos {
  cuando: number;
  mirando: boolean;
  nuevas: ModeloNuevo[];
  /** Ha salido otro que parece sustituir al de aquí: solo se avisa. */
  sustitutos: { url: string; de: string; nuevo: string; fecha: string }[];
  anteriores: ModeloAnterior[];
  /** No se sabe de qué página salieron. */
  perdidos: { ruta: string; nombre: string; bytes: number }[];
  /** Descargas sin acabar que no están en marcha. */
  descargas: { id: string; nombre: string; url: string; bytes: number; hecho: number }[];
  fallos: { repo: string; nombre: string; motivo: string; desde: number }[];
  /** Por repo. */
  trabajos: Record<string, Trabajo & { nombre: string; url: string }>;
}
/** Lo que hay en un enlace. `tengo`: dónde está ya en este PC; `cerrada`: falta aceptar sus condiciones. */
export interface PaginaModelo {
  titulo: string;
  url: string;
  cerrada: boolean;
  opciones: { clave: string; nombre: string; detalle: string; bytes: number; variante: string | null; tengo: string | null; aviso: string | null; elegida: boolean }[];
  codigo: string[];
  configuracion: number;
  base: string;
  carpeta: string;
  bases: { ruta: string; carpetas: string[] }[];
  libre: number;
}
/** Una cuenta. La clave no sale nunca de K-Lab. */
export interface Cuenta { id: "huggingface" | "github" | "civitai"; hay: boolean; usuario: string | null; permiso: string | null; error: string | null }

/** Lo que responde K-Lab cuando algo no se puede, o que no responde: se enseña tal cual. */
export class FalloOrden extends Error {
  name = "Error";
}

/** `limite`: lo que se espera como mucho, en ms. Sin él, lo que tarde. */
export async function orden<T = unknown>(nombre: string, args: Record<string, unknown> = {}, limite?: number): Promise<T> {
  if (enTauri) return invoke<T>("api", { orden: nombre, args });
  let r: Response;
  try {
    r = await fetch(`/api/${nombre}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(args), signal: limite ? AbortSignal.timeout(limite) : undefined });
  } catch (e) {
    const tarda = e instanceof Error && e.name === "TimeoutError";
    throw new FalloOrden(tarda ? "K-Lab tarda en responder." : enVentana ? "K-Lab no responde." : "No hay conexión con el PC.", { cause: e });
  }
  const tipo = r.headers.get("Content-Type") ?? "";
  // Lo que no es de K-Lab: la página «No responde» de KobaNet (K-Lab cerrado o reiniciándose, 502-504) o el inicio de
  // sesión de Authelia (la sesión ha caducado). Su HTML no se enseña.
  if ([502, 503, 504].includes(r.status)) throw new FalloOrden("K-Lab no responde: está cerrado o se está reiniciando.");
  if (r.ok && !tipo.includes("json")) throw new FalloOrden("La sesión de KobaNet ha caducado: vuelve a cargar la página.");
  if (!r.ok) {
    const texto = tipo.includes("html") ? "" : (await r.text()).trim();
    throw new FalloOrden(texto || `K-Lab ha respondido ${r.status}.`);
  }
  try {
    return await r.json();
  } catch {
    throw new FalloOrden("Se ha cortado la conexión con el PC.");
  }
}

/** Con límite: al cambiar el móvil de red la petición se queda colgada, y sin él no se pediría otra. K-Lab la da en menos de 3 s
 *  aunque el PC vaya muy cargado. */
export const foto = () => orden<Foto>("foto", {}, 10_000);
/** Los registros del propio K-Lab y el día de la última copia de sus datos. */
export const klab = () => orden<{ registros: Ficha["registros"]; respaldo: string | null }>("klab");
export const avisoVisto = (tema: string) => orden("aviso_visto", { tema });
/** Un error de la interfaz, para el registro de K-Lab. */
export const fallo = (que: string, donde: string, pila: string) => orden("fallo", { que, donde, pila });
/** Sin `indice`, arranca con la forma elegida. */
export const accion = (id: string, que: "arrancar" | "cerrar", indice?: number) => orden("accion", indice === undefined ? { id, que } : { id, que, indice });
export const abrir = (id: string, que: "web" | "carpeta" | "registro", indice?: number) => orden("abrir", indice === undefined ? { id, que } : { id, que, indice });
export const registro = (id: string, indice: number, desde?: number) => orden<Trozo | null>("registro", desde === undefined ? { id, indice } : { id, indice, desde });
export const detalle = (id: string, deNuevo = false) => orden<Detalle>("detalle", { id, de_nuevo: deNuevo });
/** Un modelo o herramienta de la página «Novedades». `cabe`: gpu, ram, no o nada si no se sabe. */
export interface Noticia { repo: string; github: boolean; categoria: string; fecha: string; gusta: number; tendencia: number; licencia: string | null; pide_cuenta: boolean; bytes: number | null; cabe: "gpu" | "ram" | "no" | null; variantes: { repo: string; tipo: string }[]; resumen: string | null; tipo: string | null; visto: number; intentos: number; tengo: boolean }
export interface NoticiasDe { cuando: number; pausa: boolean; errores: string[]; lista: Noticia[]; categorias: string[]; buscando: boolean; resumiendo: boolean; sin_resumen: number }
export const noticias = () => orden<NoticiasDe>("noticias");
export const noticiasPausa = (poner: boolean) => orden("noticias_pausa", { poner });
export const noticiasBuscar = () => orden("noticias_buscar");
/** De dónde salió cada modelo, por su ruta. */
export interface Origen { repo?: string; url?: string; titulo?: string; archivo?: string | null; /** Para qué es, como lo llama Hugging Face. */ tarea?: string }
export const origenes = () => orden<Record<string, Origen>>("origenes");
export const modelos = (deNuevo = false) => orden<Modelo[]>("modelos", { de_nuevo: deNuevo });
export const modelosMirar = () => orden("modelos_mirar");
export const modelosActualizar = (repo: string) => orden("modelos_actualizar", { que: repo });
export const modelosVolver = (repo: string) => orden("modelos_volver", { que: repo });
export const modelosConfirmar = (repo: string) => orden("modelos_confirmar", { que: repo });
/** No avisar más: un repo (hasta que cambie otra vez) o la dirección de un sustituto. */
export const modelosDescartar = (que: string) => orden("modelos_descartar", { que });
export const modeloMirar = (enlace: string) => orden<PaginaModelo>("modelo_mirar", { enlace });
export const modeloDescargar = (p: { enlace: string; claves: string[]; base: string; carpeta: string; nombre?: string; configuracion: boolean }) => orden("modelo_descargar", p);
export const modeloSeguir = (id: string) => orden("modelo_seguir", { que: id });
export const modeloQuitar = (id: string) => orden("modelo_quitar", { que: id });
/** De qué página salió un modelo: K-Lab comprueba que allí está ese mismo archivo. */
export const modeloOrigen = (ruta: string, enlace: string) => orden("modelo_origen", { ruta, enlace });
export const cuentas = () => orden<Cuenta[]>("cuentas");
export const cuentaPoner = (id: string, clave: string) => orden("cuenta_poner", { id, clave });
export const cuentaQuitar = (id: string) => orden("cuenta_quitar", { id });
/** Una prueba del Sandbox: los mismos textos para todos los modelos. */
/** `imagenes`: de las que parte, en las de edición. `buenos`: los documentos que responden, en las de embeddings. `audio`: lo que hay que
 *  oír; entonces el texto es lo que dice. */
export interface TextoPrueba { texto: string; referencia?: string; imagenes?: string[]; audio?: string; /** La letra de una canción; sin ella, es instrumental. */ letra?: string; buenos?: number[]; /** En las de decidir, la respuesta buena a cada pregunta: `si`, `no` o la clave de una opción; vacía, sin puntuar. */ correctas?: string[] }
export type TipoPrueba = "texto" | "imagen" | "edicion" | "video" | "embeddings" | "hablar" | "oir" | "musica" | "fondo" | "ampliar" | "decidir";
/** Una pregunta cerrada de las de decidir. Las opciones de elegir, o los niveles de menos a más; las de sí o no no llevan. */
export interface PreguntaDecidir { tipo: "sino" | "elegir" | "nivel"; texto: string; opciones?: { clave: string; descripcion?: string }[] }
export interface Prueba { id: string; tipo: TipoPrueba; imagen?: { ancho: number; alto: number }; /** Lo que dura cada vídeo o cada canción. */ segundos?: number; /** Las veces que crece cada lado, en las de ampliar. */ aumento?: number; /** En las de voz; sin él, lo reconoce el motor. */ idioma?: string; /** La voz que tienen que clonar todos, y lo que dice. */ muestra?: { audio: string; texto: string }; nombre: string; descripcion: string; prompt: string; sistema: string; ajustes: { temperatura: number; semilla: number; max_tokens: number; contexto: number; pensar: boolean }; textos: TextoPrueba[]; documentos?: string[]; /** Lo que se pregunta de cada documento, en las de decidir. */ preguntas?: PreguntaDecidir[] }
export interface ResumenPrueba { id: string; tipo: TipoPrueba; nombre: string; descripcion: string; prompt: string; primero: string | null; textos: number; /** Las que lleva el caso que más, en las que parten de una imagen. */ imagenes: number; modelos: string[]; /** Cuándo se pasó por última vez, si hay resultados que no se han abierto y en cuántos textos se ha dicho cuáles son buenas. */ ultima: number | null; sin_ver: boolean; valorados: number }
export interface ModeloSandbox { clave: string; nombre: string; variante: string | null; bytes: number | null; /** Por qué no se puede usar en esa prueba. */ motivo?: string; /** Dónde va, si no se elige. */ donde?: "grafica" | "cpu"; /** En los de voz, dónde puede ir; primero, el suyo. */ va_en?: ("grafica" | "cpu")[]; /** Las voces que tiene: la elegida va detrás de la clave, `<clave>:<voz>`. */ voces?: string[]; /** Hay que decirle el idioma, porque no lo reconoce. */ pide_idioma?: boolean }
export interface Pasada { id: string; cuando: number; huella: string; prueba: Prueba; modelo: ModeloSandbox; donde: "grafica" | "cpu"; carga_s: number; frio_s: number; caliente_s: number; tps: number; dimensiones?: number; vram_mb: number; ram_mb: number; en_grafica: number | null; acompanado: boolean; respuestas: { texto: string; primera_s: number; total_s: number; tokens: number; tps: number; cortada: boolean; error?: string; archivo?: string; /** Los documentos, del más parecido al menos, y cuánto. */ orden?: [number, number][]; /** Lo que dura el audio y lo fuerte que suena, en decibelios. */ audio_s?: number; nivel?: number; /** En las de decidir, lo que ha elegido en cada pregunta (vacío, sin responder) y, si lo dice, la probabilidad de cada opción (en las de sí o no, primero sí). */ decisiones?: { eleccion: string; probabilidades?: number[] }[] }[] }
/** Lo que el usuario dice de una respuesta. */
export interface MarcaSandbox { pasada: string; texto: number; bien: boolean }
export interface PruebaSandbox { prueba: Prueba; huella: string; pasadas: Pasada[]; marcas: MarcaSandbox[] }
export interface MarchaSandbox { prueba: string; nombre: string; textos: number; inicio: number; fin: number | null; pasos: { modelo: ModeloSandbox; donde: "grafica" | "cpu"; estado: "espera" | "prepara" | "turno" | "carga" | "responde" | "bien" | "mal" | "parado"; hechos: number; mensaje: string }[] }
export const sandbox = () => orden<{ pruebas: ResumenPrueba[]; marcha: MarchaSandbox | null }>("sandbox");
export const sandboxMarcha = () => orden<MarchaSandbox | null>("sandbox_marcha");
/** `imagenes`: las que lleva cada caso, en las de edición y de vídeo. `idioma` y `clonar`, en las de voz. */
export const sandboxModelos = (tipo: TipoPrueba, imagenes: number, idioma?: string, clonar = false, aumento?: number) => orden<ModeloSandbox[]>("sandbox_modelos", { tipo, imagenes, idioma, clonar, aumento });
/** Guarda una imagen de partida (un PNG en base64) y devuelve su nombre. */
export const sandboxImagen = (datos: string, nombre: string) => orden<string>("sandbox_imagen", { datos, nombre });
/** Guarda un audio para transcribir (un WAV de 16 kHz en base64) o la muestra de una voz (de 44,1) y devuelve su nombre. */
export const sandboxAudio = (datos: string, muestra: boolean, nombre: string) => orden<string>("sandbox_audio", { datos, muestra, nombre });
/** Una voz o una imagen que ya se ha usado. */
export interface Partida { archivo: string; nombre: string; /** No se borra aunque no la use ninguna prueba. */ guardada: boolean; /** Lo que dice, en las voces. */ texto: string; /** Las pruebas que la usan. */ usan: string[]; /** La prueba de un resultado que la usó. */ era: string | null }
export type QuePartida = "voces" | "imagenes";
export const sandboxPartidas = (que: QuePartida) => orden<Partida[]>("sandbox_partidas", { que });
export const sandboxPartida = (que: QuePartida, p: Partida) => orden("sandbox_partida", { que, archivo: p.archivo, nombre: p.nombre, guardada: p.guardada });
export const sandboxPartidaBorrar = (que: QuePartida, archivo: string) => orden("sandbox_partida_borrar", { que, archivo });
/** Lo que dice un audio ya guardado, con el modelo que se elija. */
export const sandboxTranscribir = (audio: string, clave: string, idioma?: string) => orden<string>("sandbox_transcribir", { audio, clave, idioma });
export const sandboxVisto = (id: string) => orden("sandbox_visto", { id });
export const sandboxPrueba = (id: string) => orden<PruebaSandbox>("sandbox_prueba", { id });
/** Sin `id`, la crea. Devuelve su id. */
export const sandboxGuardar = (prueba: Prueba) => orden<string>("sandbox_guardar", { prueba });
export const sandboxBorrar = (id: string) => orden("sandbox_borrar", { id });
export const sandboxQuitar = (id: string, pasada: string) => orden("sandbox_quitar", { id, pasada });
export const sandboxMarcar = (id: string, marcas: MarcaSandbox[]) => orden<MarcaSandbox[]>("sandbox_marcar", { id, marcas });
export const sandboxPasar = (id: string, modelos: { clave: string; donde: "grafica" | "cpu" }[]) => orden("sandbox_pasar", { id, modelos });
export const sandboxParar = () => orden("sandbox_parar");
export const modeloBorrar = (ruta: string) => orden("modelo_borrar", { ruta });
export const abrirModelo = (ruta: string) => orden("abrir_modelo", { ruta });
export const configuracion = (id: string, indice: number) => orden<ArchivoConfiguracion>("configuracion", { id, indice });
export const configuracionCopia = (id: string, indice: number, copia: string) => orden<string>("configuracion", { id, indice, copia });
export const configuracionGuardar = (id: string, indice: number, texto: string, marca: string) => orden<ArchivoConfiguracion>("configuracion_guardar", { id, indice, texto, marca });
/** Los valores de sus ajustes, en el orden del manifiesto; con `valores`, antes los cambia. */
export const ajustes = (id: string, valores?: Record<number, string>) => orden<(string | null)[]>("ajustes", valores ? { id, valores } : { id });
export const novedades = (id: string) => orden<NovedadesDe>("novedades", { id });
/** Sin programa, los mira todos en segundo plano. */
export const novedadesMirar = (id?: string) => orden("novedades_mirar", id ? { id } : {});
/** La interfaz ya ha preguntado: si está en marcha, se cierra y se vuelve a arrancar. */
export const actualizar = (id: string, p: Pedido) => orden("actualizar", { id, cerrar: true, ...p });
export const actualizarParar = (id: string) => orden("actualizar_parar", { id });
export const actualizarVisto = (id: string) => orden("actualizar_visto", { id });
export const llm = () => orden<EstadoLlm | null>("llm");
export const voz = (id: string) => orden<EstadoLlm | null>("voz", { id });
export const vozDescargar = (id: string) => orden("voz_descargar", { id });
/** Un modelo del archivo de Llama-Swap. `null`: su orden no lo dice (los de Strata van en su perfil). */
export interface ModeloSwap { id: string; alias: string[]; archivo: string | null; contexto: number | null; ttl: number | null; grafica: boolean | null; /** Se añadió desde K-Lab: se puede quitar. */ nuestro: boolean }
export interface ModelosSwap { modelos: ModeloSwap[]; sueltos: { nombre: string; variante: string | null; ruta: string; ve: boolean }[] }
/** Los modelos de Llama-Swap; con un cambio, antes lo guarda (con copia, y solo si Llama-Swap lo da por bueno). */
export const llmModelos = (cambio: { cambiar?: { id: string; contexto?: number; ttl?: number }; poner?: { id: string; ruta: string; ver: boolean; contexto: number; ttl: number }; quitar?: string } = {}) => orden<ModelosSwap>("llm_modelos", cambio);
export const llmDescargar =(modelo: string) => orden("llm_descargar", { modelo });
export const elegir = (id: string, indice: number) => orden("elegir", { id, indice });
export const imagen = (id: string) => orden<string | null>("imagen", { id });
export const ponerImagen = (id: string, datos: string | null) => orden("imagen_poner", datos ? { id, datos } : { id });
/** Descripción, carpetas y trato en la gráfica de un programa; `null` vuelve a lo normal. */
export const cambiar = (id: string, cambios: { descripcion?: string | null; carpetas?: Carpeta[] | null; prioridad?: Trato["prioridad"] | null; liberar_min?: number | null; cerrar_min?: number | null }) => orden("cambiar", { id, ...cambios });
export const textoCategoria = (nombre: string, texto: string) => orden("texto_categoria", { nombre, texto });
/** Qué notificaciones de Windows se quieren: lo que acaba, lo que sale nuevo y las pruebas del Sandbox. */
export interface Notificaciones { acaban: boolean; nuevo: boolean; sandbox: boolean; arranque: boolean; turnos: boolean }
export const notificaciones = (cambios?: Notificaciones) => orden<Notificaciones>("notificaciones", { cambios });
export const notificacionProbar = () => orden("notificacion_probar");
export const remota = (url: string) => orden("remota", { url });
export const entorno = (arreglar: boolean) => orden<Comprobacion[]>("entorno", { arreglar });
export const entornoLeer = () => orden<Record<string, unknown>>("entorno_leer");
export const entornoGuardar = (seccion: string, indice: number | null, entrada: Record<string, unknown> | null) =>
  orden<Comprobacion[]>("entorno_guardar", { seccion, ...(indice === null ? {} : { indice }), ...(entrada ? { entrada } : {}) });
export const recargar = () => orden("recargar");
export const historia = (desde: number) => orden<Punto[]>("historia", { desde });
export const autostart = (poner?: boolean) => orden<boolean>("autostart", poner === undefined ? {} : { poner });
/** Quita el aviso de un programa que no arrancó. */
export const caidoVisto = (id: string) => orden("caido_visto", { id });
/** La app de Android que se puede descargar, si está compilada. */
export const appAndroid = () => orden<{ version: string; bytes: number } | null>("app_android");
export const gpuPausa = (poner: boolean, minutos?: number) => orden("gpu_pausa", minutos ? { poner, minutos } : { poner });

/** Los programas abiertos en el PC; antes los que usan la gráfica. */
export const abiertos = () => orden<{ exe: string; nombre: string; vram: number }[]>("abiertos");
/** Los ajustes del reparto; con `cambios`, antes los cambia. */
export const gpuAjustes = (cambios?: Partial<AjustesGpu>) => orden<AjustesGpu>("gpu_ajustes", cambios ? { cambios } : {});
/** Lo que se espera para descargar un modelo y para cerrar un motor, si no tienen el suyo. */
export const sinUso = (cambios: Partial<SinUso>) => orden<SinUso>("sin_uso", { cambios });
export const gpuOlvidar = (recurso: string) => orden("gpu_olvidar", { recurso });
/** La cuenta atrás de un turno: sin `parado`, adelante. */
export const gpuAviso = (id: number, parado?: "cancelado" | "pospuesto") => orden("gpu_aviso", parado ? { id, parado } : { id });
export const gpuHueco = (id: number, si: boolean) => orden("gpu_hueco", { id, si });
/** No volver a tomar un programa por un juego. */
export async function noEsJuego(exe: string) {
  const a = await gpuAjustes();
  await gpuAjustes({ juegos_excluir: [...new Set([...a.juegos_excluir, exe])].sort(), juegos_siempre: a.juegos_siempre.filter((x) => x !== exe) });
}

/** Si se está en el propio PC: sus archivos son los de K-Lab. */
export const enEstePc = enVentana || /^(localhost|127\.0\.0\.1|\[::1\])$/.test(location.hostname);

/** Si se ha entrado desde fuera de casa (por un nombre con puntos, no por una IP ni por el del PC). */
export const desdeFuera = !enVentana && !/^([^.]+|\d+\.\d+\.\d+\.\d+|\[.*\])$/.test(location.hostname);

/**
 * La web de un programa vista desde donde se está. En el PC, la suya. Desde la red, con la IP por la que se ha entrado
 * («127.0.0.1» sería el otro equipo). Desde fuera, a través de K-Lab: `<programa>.<la dirección de K-Lab>`
 * (`comfyui.lab.dominio`), protegida igual que K-Lab (app/src/pasarela.rs).
 */
export function urlWeb(p: Pick<Ficha, "id" | "web">): string | null {
  if (!p.web) return null;
  if (enVentana) return p.web;
  if (desdeFuera) {
    const local = /^http:\/\/(?:127\.0\.0\.1|localhost)(?::\d+)?(\/.*)?$/.exec(p.web);
    return local ? `${location.protocol}//${p.id}.${location.host}${local[1] ?? "/"}` : null;
  }
  return p.web.replace(/\/\/(127\.0\.0\.1|localhost)(?=[:/]|$)/, `//${location.hostname}`);
}
