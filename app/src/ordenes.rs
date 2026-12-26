//! Todas las órdenes de la interfaz, las mismas en la ventana (comando `api` de Tauri) y en la web de la red de casa
//! (`POST /api/<orden>`, en JSON). Decisión del usuario (2026-12-18): desde la red se puede hacer lo mismo que en el PC.
//! Solo se ejecutan los lanzadores que dicen los manifiestos: nada de rutas ni órdenes que vengan de fuera.

use std::time::{Duration, Instant};

use klab_core::{apunta, avisos, guardado};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::{App, acciones, actualizar, detalle, hueco, novedades};

#[derive(Deserialize)]
struct Accion {
    id: String,
    que: String,
    #[serde(default)]
    indice: Option<usize>,
}

#[derive(Deserialize)]
struct Abrir {
    id: String,
    que: String,
    /// Con `carpeta`: una de sus carpetas con nombre; sin él, la del programa.
    #[serde(default)]
    indice: Option<usize>,
}

#[derive(Deserialize)]
struct Elegir {
    id: String,
    indice: usize,
}

#[derive(Deserialize)]
struct Imagen {
    id: String,
    /// `data:image/...;base64,...`; sin datos, se quita la elegida.
    #[serde(default)]
    datos: Option<String>,
}

#[derive(Deserialize)]
struct EntornoGuardar {
    seccion: String,
    #[serde(default)]
    indice: Option<usize>,
    #[serde(default)]
    entrada: Option<Value>,
}

#[derive(Deserialize)]
struct Configuracion {
    id: String,
    indice: usize,
    /// Leer: una copia, en vez del archivo.
    #[serde(default)]
    copia: Option<String>,
    /// Guardar: el texto nuevo y la marca del que se leyó.
    #[serde(default)]
    texto: Option<String>,
    #[serde(default)]
    marca: Option<String>,
}

/// Los que se acaban de abrir.
static RECIEN: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn args<T: for<'de> Deserialize<'de>>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("datos no válidos: {e}"))
}

/// Con su lanzador o, si no lo tiene (lo que K-Lab arranca con consola no tiene ventana que cerrar), terminando sus
/// procesos: los que K-Lab le atribuye por su manifiesto, con todo lo que cuelga de ellos.
pub fn cerrar(app: &App, p: &klab_core::Programa) -> Result<(), String> {
    crate::notificar::se_cierra(&p.id);
    RECIEN.lock().retain(|(x, _)| *x != p.id);
    if let Some(acc) = &p.cerrar {
        return acciones::lanzar(&p.carpeta(&app.raiz), acc).map_err(|e| format!("{e:#}"));
    }
    if p.arrancar.is_empty() {
        return Err("ese programa no tiene esa acción".into());
    }
    let pids: Vec<u32> = app.estado_de(p).procesos.iter().map(|x| x.pid).collect();
    if pids.is_empty() {
        return Err("no tiene procesos en marcha".into());
    }
    acciones::terminar(&pids).map_err(|e| format!("{e:#}"))
}

pub fn ejecutar(handle: &AppHandle, orden: &str, a: &Value) -> Result<Value, String> {
    let app = handle.state::<App>();
    match orden {
        "foto" => serde_json::to_value(app.foto()).map_err(|e| e.to_string()),
        // Lo medido en la última hora, después de `desde` (segundos Unix; sin él, todo).
        "historia" => {
            let desde = a.get("desde").and_then(Value::as_f64).unwrap_or(0.0);
            serde_json::to_value(app.historia.desde(desde)).map_err(|e| e.to_string())
        }
        "accion" => {
            let Accion { id, que, indice } = args(a)?;
            let p = app.programa(&id).ok_or("no existe ese programa")?;
            let elegido = || app.datos.preferencias().arrancar.get(&id).copied().unwrap_or(0);
            let forma = indice.unwrap_or_else(elegido);
            if que == "cerrar" {
                return cerrar(&app, &p).map(|()| Value::Null);
            }
            let acc = p.arrancar.get(forma).filter(|_| que == "arrancar").cloned().ok_or("ese programa no tiene esa acción")?;
            {
                // Dos clics seguidos, o el PC y el móvil a la vez, no lo abren dos veces.
                let mut r = RECIEN.lock();
                r.retain(|(_, t)| t.elapsed() < Duration::from_secs(3));
                if r.iter().any(|(x, _)| *x == id) {
                    return Err(format!("{} se está abriendo", p.nombre));
                }
                r.push((id.clone(), Instant::now()));
            }
            if let Some(o) = &acc.consola {
                let nombre = acc.nombre.clone().unwrap_or_else(|| p.nombre.clone());
                acciones::lanzar_con_consola(&p.carpeta(&app.raiz), o, app.datos.dir(), &id, &nombre).map_err(|e| format!("{e:#}"))?;
                crate::notificar::ver_si_arranca(handle, &p);
                return Ok(Value::Null);
            }
            acciones::lanzar(&p.carpeta(&app.raiz), &acc).map_err(|e| format!("{e:#}"))?;
            crate::notificar::ver_si_arranca(handle, &p);
            Ok(Value::Null)
        }
        // Lo mismo que `K-Lab <nombre> ...` (comando.rs). Devuelve lo que habría notificado.
        "comando" => {
            let l: Vec<String> = args(a.get("args").unwrap_or(&Value::Null))?;
            let c = crate::comando::leer(&l).ok_or("falta el nombre")??;
            crate::comando::hacer(handle, &c).map(Value::from)
        }
        "abrir" => {
            let Abrir { id, que, indice } = args(a)?;
            // Un registro, con el programa que tenga Windows para los .log.
            if let ("registro", Some(i)) = (que.as_str(), indice) {
                let r = app.registros_de(&id).ok_or("no existe ese programa")?.into_iter().nth(i).ok_or("no tiene ese registro")?;
                return acciones::abrir(&r.ruta).map(|()| Value::Null).map_err(|e| format!("{e:#}"));
            }
            let p = app.programa(&id).ok_or("no existe ese programa")?;
            let destino = match (que.as_str(), indice) {
                ("web", _) => p.web.clone().ok_or("no tiene web")?,
                ("carpeta", None) => p.carpeta(&app.raiz).display().to_string(),
                ("carpeta", Some(i)) => p.carpeta_extra(&app.raiz, p.carpetas.get(i).ok_or("no tiene esa carpeta")?).display().to_string(),
                _ => return Err("¿abrir qué?".into()),
            };
            acciones::abrir(&destino).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Un trozo de un registro (ver `klab_core::registro`): la primera vez el final, luego lo nuevo desde `desde`.
        "registro" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?;
            let indice = a.get("indice").and_then(Value::as_u64).ok_or("falta el registro")? as usize;
            let desde = a.get("desde").and_then(Value::as_u64);
            let r = app.registros_de(id).ok_or("no existe ese programa")?.into_iter().nth(indice).ok_or("no tiene ese registro")?;
            if !r.existe {
                return Ok(Value::Null);
            }
            serde_json::to_value(klab_core::registro::leer(std::path::Path::new(&r.ruta), desde).map_err(|e| format!("{e:#}"))?).map_err(|e| e.to_string())
        }
        // Lo del propio K-Lab, para Ajustes.
        "klab" => Ok(json!({ "registros": app.registros_de(crate::YO), "respaldo": guardado::ultimo_respaldo(app.datos.dir()) })),
        // Lo que falla en la interfaz (en el PC, en el móvil), al registro de K-Lab.
        "fallo" => {
            static ANTES: Mutex<Option<Instant>> = Mutex::new(None);
            let corto = |k: &str, n: usize| a.get(k).and_then(Value::as_str).unwrap_or_default().chars().take(n).collect::<String>();
            // Uno que se repite sin parar no lo llena.
            if ANTES.lock().replace(Instant::now()).is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
                apunta!("fallo en la interfaz: {} [{}]\n{}", corto("que", 500), corto("donde", 200), corto("pila", 3000));
            }
            Ok(Value::Null)
        }
        // Quitar un aviso del propio K-Lab.
        "aviso_visto" => {
            avisos::quitar(a.get("tema").and_then(Value::as_str).ok_or("falta el aviso")?);
            Ok(Value::Null)
        }
        // Versión, dependencias y disco. Con `de_nuevo`, se vuelve a mirar y a medir.
        "detalle" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?;
            let de_nuevo = a.get("de_nuevo").and_then(Value::as_bool).unwrap_or(false);
            let p = app.programa(id).ok_or("no existe ese programa")?;
            serde_json::to_value(app.detalles.de(handle, &p, &app.raiz, app.datos.dir(), de_nuevo)).map_err(|e| e.to_string())
        }
        "modelos" => {
            let de_nuevo = a.get("de_nuevo").and_then(Value::as_bool).unwrap_or(false);
            let candidatos = crate::sandbox::candidatos_con(&app);
            let mut l = Vec::new();
            for m in app.detalles.modelos(&app.manifiestos(), &app.raiz, de_nuevo) {
                let mut v = serde_json::to_value(&m).map_err(|e| e.to_string())?;
                v["candidatos"] = json!(candidatos(&m));
                l.push(v);
            }
            Ok(json!(l))
        }
        // La carpeta de un modelo de la lista, en el Explorador.
        "abrir_modelo" => {
            let ruta = a.get("ruta").and_then(Value::as_str).ok_or("falta el modelo")?;
            let lista = app.detalles.modelos(&app.manifiestos(), &app.raiz, false);
            let m = lista.iter().find(|m| m.ruta == ruta).ok_or("no existe ese modelo")?;
            let r = std::path::Path::new(&m.ruta);
            let carpeta = if r.is_dir() { r } else { r.parent().unwrap_or(r) };
            acciones::abrir(&carpeta.display().to_string()).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Un modelo del disco. La interfaz ya ha preguntado.
        "modelo_borrar" => {
            crate::act_modelos::borrar(&app, a.get("ruta").and_then(Value::as_str).ok_or("falta el modelo")?).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "configuracion" | "configuracion_guardar" => {
            let c: Configuracion = args(a)?;
            let p = app.programa(&c.id).ok_or("no existe ese programa")?;
            let archivo = p.configuracion.get(c.indice).ok_or("no tiene esa configuración")?;
            let ruta = p.carpeta_extra(&app.raiz, archivo);
            let copias = detalle::copias(app.datos.dir(), &c.id, &archivo.ruta);
            let mal = |e: anyhow::Error| format!("{e:#}");
            if orden == "configuracion_guardar" {
                let (texto, marca) = (c.texto.ok_or("falta el texto")?, c.marca.ok_or("falta la marca")?);
                klab_core::configuracion::guardar(&ruta, &copias, &texto, &marca, &detalle::fecha()).map_err(mal)?;
                app.detalles.olvidar();
            } else if let Some(x) = c.copia {
                return Ok(json!(klab_core::configuracion::leer_copia(&copias, &x).map_err(mal)?));
            }
            serde_json::to_value(klab_core::configuracion::leer(&ruta, &copias).map_err(mal)?).map_err(|e| e.to_string())
        }
        // Lo que hay nuevo de un programa, con sus nodos y paquetes.
        "novedades" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?;
            let d = app.novedades.de(app.datos.dir(), id).unwrap_or_default();
            let mut v = serde_json::to_value(d).map_err(|e| e.to_string())?;
            v["nodos_con_copia"] = json!(actualizar::nodos_con_copia(app.datos.dir(), id));
            Ok(v)
        }
        // Vuelve a mirar si hay versiones nuevas: de uno, o de todos en segundo plano.
        "novedades_mirar" => {
            match a.get("id").and_then(Value::as_str) {
                Some(id) => app.novedades.mirar(handle, &app.programa(id).ok_or("no existe ese programa")?, novedades::Que::Todo),
                None => novedades::mirar_todos(handle),
            }
            Ok(Value::Null)
        }
        // De dónde salió cada modelo de este PC (datos\origenes.json), por su ruta.
        "origenes" => Ok(Value::Object(guardado::leer(&app.datos.dir().join("origenes.json")))),
        // Comprobar ahora si los modelos han cambiado en su página, en segundo plano.
        "modelos_mirar" => {
            let h = handle.clone();
            std::thread::spawn(move || {
                if let Err(e) = crate::act_modelos::mirar(&h, None) {
                    apunta!("no se han podido comprobar los modelos: {e:#}");
                }
            });
            Ok(Value::Null)
        }
        // Bajar el nuevo, volver al de antes, dar por bueno el nuevo (borra el de antes) o no querer lo que se ofrece.
        "modelos_actualizar" | "modelos_volver" | "modelos_confirmar" | "modelos_descartar" => {
            let que = a.get("que").and_then(Value::as_str).ok_or("falta el modelo")?;
            match orden {
                "modelos_actualizar" => crate::act_modelos::empezar(handle, que),
                "modelos_volver" => crate::act_modelos::volver(handle, que),
                "modelos_confirmar" => crate::act_modelos::confirmar(handle, que),
                _ => app.act_modelos.descartar(app.datos.dir(), que),
            }
            .map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Un modelo nuevo a partir de su enlace: qué hay, bajarlo, seguir una descarga a medias o quitarla.
        "modelo_mirar" => crate::act_modelos::descargar::mirar(&app, a.get("enlace").and_then(Value::as_str).ok_or("falta el enlace")?).map_err(|e| format!("{e:#}")),
        "modelo_descargar" => {
            crate::act_modelos::descargar::empezar(handle, &args(a)?).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "modelo_seguir" | "modelo_quitar" => {
            let que = a.get("que").and_then(Value::as_str).ok_or("falta la descarga")?;
            if orden == "modelo_seguir" { crate::act_modelos::descargar::seguir(handle, que) } else { crate::act_modelos::descargar::quitar(&app, que) }.map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // De qué página salió un modelo que K-Lab no ha reconocido. Se comprueba.
        "modelo_origen" => {
            let dato = |k: &str| a.get(k).and_then(Value::as_str).ok_or(format!("falta {k}"));
            crate::act_modelos::decir(&app, dato("ruta")?, dato("enlace")?).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Las cuentas: cómo están, poner la clave de una o quitarla. La clave nunca sale de aquí.
        "cuentas" => serde_json::to_value(crate::cuentas::ver()).map_err(|e| e.to_string()),
        "cuenta_poner" | "cuenta_quitar" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta la cuenta")?;
            match orden {
                "cuenta_poner" => crate::cuentas::poner(id, a.get("clave").and_then(Value::as_str).ok_or("falta la clave")?),
                _ => crate::cuentas::quitar(id),
            }
            .map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Los modelos y herramientas nuevos (la página «Novedades»), y buscarlos ahora.
        "noticias" => Ok(app.noticias.ver(app.datos.dir())),
        "noticias_pausa" => {
            app.noticias.pausar(app.datos.dir(), a.get("poner").and_then(Value::as_bool).unwrap_or(true));
            Ok(Value::Null)
        }
        "noticias_buscar" => {
            let h = handle.clone();
            std::thread::spawn(move || crate::noticias::buscar(&h));
            Ok(Value::Null)
        }
        // `que`: programa, nodos, paquetes, volver o volver_nodo. Con `cerrar`, se cierra antes si está en marcha.
        "actualizar" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?;
            let p = app.programa(id).ok_or("no existe ese programa")?;
            let cerrar = a.get("cerrar").and_then(Value::as_bool).unwrap_or(false);
            actualizar::empezar(handle, p, args(a)?, cerrar).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "actualizar_parar" => {
            app.trabajos.parar(a.get("id").and_then(Value::as_str).ok_or("falta el programa")?).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "actualizar_visto" => {
            app.trabajos.visto(a.get("id").and_then(Value::as_str).ok_or("falta el programa")?);
            Ok(Value::Null)
        }
        // El valor de cada ajuste del manifiesto, en su orden (`null`: el archivo no lo lleva). Con `valores`
        // (`{ "<posición>": "<valor>" }`), antes los cambia: una copia y una escritura por archivo.
        "ajustes" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?;
            let p = app.programa(id).ok_or("no existe ese programa")?;
            let nuevos: std::collections::BTreeMap<usize, String> = a.get("valores").map(args).transpose()?.unwrap_or_default();
            let mal = |e: anyhow::Error| format!("{e:#}");
            let mut valores = vec![Value::Null; p.ajustes.len()];
            for c in &p.configuracion {
                let suyos: Vec<_> = p.ajustes.iter().enumerate().filter(|(_, x)| x.en == c.ruta).collect();
                if suyos.is_empty() {
                    continue;
                }
                let (ruta, copias) = (p.carpeta_extra(&app.raiz, c), detalle::copias(app.datos.dir(), id, &c.ruta));
                let archivo = klab_core::configuracion::leer(&ruta, &copias).map_err(mal)?;
                let mut texto = archivo.texto.clone();
                for (i, x) in &suyos {
                    if let Some(v) = nuevos.get(i) {
                        texto = klab_core::ajustes::poner(x, &texto, v).map_err(mal)?;
                    }
                }
                if texto != archivo.texto {
                    klab_core::configuracion::guardar(&ruta, &copias, &texto, &archivo.marca, &detalle::fecha()).map_err(mal)?;
                }
                for (i, x) in suyos {
                    valores[i] = klab_core::ajustes::leer(x, &texto).map_err(mal)?.map_or(Value::Null, Value::String);
                }
            }
            Ok(json!(valores))
        }
        "elegir" => {
            let Elegir { id, indice } = args(a)?;
            let p = app.programa(&id).ok_or("no existe ese programa")?;
            if indice >= p.arrancar.len() {
                return Err("no tiene esa forma de arrancar".into());
            }
            app.datos
                .cambiar(|x| {
                    x.arrancar.insert(id, indice);
                })
                .map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "imagen" => {
            let Imagen { id, .. } = args(a)?;
            let p = app.programa(&id).ok_or("no existe ese programa")?;
            Ok(app.datos.icono_url(&p, &app.raiz).map_err(|e| format!("{e:#}"))?.map_or(Value::Null, Value::String))
        }
        "imagen_poner" => {
            let Imagen { id, datos } = args(a)?;
            app.programa(&id).ok_or("no existe ese programa")?;
            app.datos.poner_icono(&id, datos.as_deref()).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "cambiar" => {
            // Descripción, carpetas y trato en la gráfica de un programa. Un campo que no viene no se toca; `null`, vuelve al manifiesto.
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?.to_string();
            app.programa(&id).ok_or("no existe ese programa")?;
            let descripcion = match a.get("descripcion") {
                None => None,
                Some(Value::Null) => Some(None),
                Some(Value::String(t)) => Some(Some(t.trim().to_string())),
                _ => return Err("la descripción es un texto".into()),
            };
            let carpetas = match a.get("carpetas") {
                None => None,
                Some(Value::Null) => Some(None),
                Some(v) => {
                    let c: Vec<klab_core::manifiesto::Carpeta> = args(v)?;
                    if c.iter().any(|x| x.nombre.trim().is_empty() || x.ruta.trim().is_empty()) {
                        return Err("cada carpeta lleva nombre y ruta".into());
                    }
                    Some(Some(c.into_iter().map(|x| klab_core::manifiesto::Carpeta { nombre: x.nombre.trim().into(), ruta: x.ruta.trim().into() }).collect()))
                }
            };
            let prioridad = a.get("prioridad").map(hueco::nivel).transpose()?;
            let minutos = |k: &str| a.get(k).map(|v| v.as_u64().filter(|m| *m <= crate::reposo::MAX_MIN).map(|m| m as u32));
            let (liberar_min, cerrar_min) = (minutos("liberar_min"), minutos("cerrar_min"));
            app.datos
                .cambiar(|x| {
                    let c = x.programas.entry(id.clone()).or_default();
                    if let Some(p) = prioridad {
                        c.prioridad = p;
                    }
                    if let Some(m) = liberar_min {
                        c.liberar_min = m;
                    }
                    if let Some(m) = cerrar_min {
                        c.cerrar_min = m;
                    }
                    if let Some(d) = descripcion {
                        c.descripcion = d;
                    }
                    if let Some(k) = carpetas {
                        c.carpetas = k;
                    }
                    if c.vacio() {
                        x.programas.remove(&id);
                    }
                })
                .map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        "texto_categoria" => {
            let nombre = a.get("nombre").and_then(Value::as_str).ok_or("falta la categoría")?.to_string();
            if !klab_core::CATEGORIAS.contains(&nombre.as_str()) {
                return Err("no existe esa categoría".into());
            }
            let texto = a.get("texto").and_then(Value::as_str).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
            app.datos
                .cambiar(|x| match texto {
                    Some(t) => {
                        x.categorias.insert(nombre, t);
                    }
                    None => {
                        x.categorias.remove(&nombre);
                    }
                })
                .map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Quitar el aviso de un programa que no arrancó.
        "caido_visto" => {
            crate::notificar::olvidar_caido(a.get("id").and_then(Value::as_str).ok_or("falta el programa")?);
            Ok(Value::Null)
        }
        // La app de Android, que deja aquí `android/compilar.ps1 -Publicar`; la sirve web.rs en /app/K-Lab.apk.
        "app_android" => {
            let dir = app.datos.dir().join("android");
            let version = std::fs::read(dir.join("version.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["version"].as_str().map(str::to_string));
            Ok(version.zip(std::fs::metadata(dir.join("K-Lab.apk")).ok()).map_or(Value::Null, |(v, m)| json!({ "version": v, "bytes": m.len() })))
        }
        "remota" => {
            let url = a.get("url").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
            if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://") {
                return Err("la dirección empieza por https://".into());
            }
            app.datos.cambiar(|x| x.remota = Some(url).filter(|u| !u.is_empty())).map_err(|e| format!("{e:#}"))?;
            Ok(Value::Null)
        }
        // Las notificaciones de Windows que se quieren; con `cambios`, antes los guarda.
        "notificaciones" => {
            if let Some(c) = a.get("cambios").filter(|c| !c.is_null()) {
                let c = serde_json::from_value(c.clone()).map_err(|e| e.to_string())?;
                app.datos.cambiar(|x| x.notificaciones = c).map_err(|e| format!("{e:#}"))?;
            }
            serde_json::to_value(app.datos.preferencias().notificaciones).map_err(|e| e.to_string())
        }
        "notificacion_probar" => crate::notificar::probar(handle).map(|()| Value::Null).map_err(|e| format!("{e:#}")),
        "entorno_leer" => klab_core::entorno::crudo(&app.raiz).map_err(|e| format!("{e:#}")),
        "entorno_guardar" => {
            let EntornoGuardar { seccion, indice, entrada } = args(a)?;
            klab_core::entorno::guardar(&app.raiz, &seccion, indice, entrada).map_err(|e| format!("{e:#}"))?;
            serde_json::to_value(app.revisar_entorno(false, false)).map_err(|e| e.to_string())
        }
        "entorno" => {
            let arreglar = a.get("arreglar").and_then(Value::as_bool).unwrap_or(false);
            serde_json::to_value(app.revisar_entorno(arreglar, arreglar)).map_err(|e| e.to_string())
        }
        "recargar" => {
            app.cargar();
            Ok(Value::Null)
        }
        "autostart" => {
            if let Some(on) = a.get("poner").and_then(Value::as_bool) {
                if crate::copia_de_pruebas() {
                    return Err("es una copia de pruebas: no cambia el arranque con Windows".into());
                }
                let al = handle.autolaunch();
                if on { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
            }
            Ok(json!(handle.autolaunch().is_enabled().unwrap_or(false)))
        }
        // Los modelos de lenguaje: lo cargado y quién pide qué (llm.rs).
        "llm" => serde_json::to_value(crate::llm::estado(&app)).map_err(|e| e.to_string()),
        "voz" => serde_json::to_value(crate::llm::estado_voz(&app, a.get("id").and_then(Value::as_str).ok_or("falta el programa")?)).map_err(|e| e.to_string()),
        // Un motor de voz, fuera de la memoria. El que usa la gráfica, solo si ningún turno lo está usando.
        "voz_descargar" => {
            let id = a.get("id").and_then(Value::as_str).ok_or("falta el programa")?;
            let v = app.manifiestos().into_iter().find(|p| p.id == id).and_then(|p| p.voz).ok_or("no es un motor de voz")?;
            match v.recurso {
                Some(r) => {
                    if tauri::async_runtime::block_on(app.reparto.liberar(&app, Some(&[r]))).is_empty() {
                        return Err("lo está usando un programa".into());
                    }
                }
                None => crate::gpu::enviar_a(&format!("http://127.0.0.1:{}/descargar", v.motor), None).map_err(|e| format!("no se ha podido descargar: {e:#}"))?,
            }
            Ok(Value::Null)
        }
        // Los modelos del archivo de Llama-Swap; con `cambiar`, `poner` o `quitar`, antes lo cambia.
        "llm_modelos" => crate::llm::modelos(&app, a).map_err(|e| format!("{e:#}")),
        "llm_descargar" => {
            crate::llm::descargar(&app, a.get("modelo").and_then(Value::as_str).ok_or("falta el modelo")?)?;
            Ok(Value::Null)
        }
        "gpu_pausa" => {
            let poner = a.get("poner").and_then(Value::as_bool).unwrap_or(true);
            let minutos = a.get("minutos").and_then(Value::as_u64).map(|m| m as u32);
            app.reparto.con(|r| if poner { r.pausar(minutos.map(f64::from)) } else { r.reanudar() });
            Ok(Value::Null)
        }
        // Los programas abiertos en el PC, para elegir uno.
        "abiertos" => serde_json::to_value(app.con_sondeo(|s, _, _| s.abiertos())).map_err(|e| e.to_string()),
        // Lo que se espera para descargar un modelo y para cerrar un motor sin uso; con `cambios`, antes lo cambia.
        "sin_uso" => crate::reposo::generales(&app, a.get("cambios")),
        // Los ajustes del reparto; con `cambios`, antes los cambia.
        "gpu_ajustes" => app.reparto.ajustes(a.get("cambios")),
        "gpu_olvidar" => {
            app.reparto.olvidar(a.get("recurso").and_then(Value::as_str).ok_or("falta el recurso")?)?;
            Ok(Value::Null)
        }
        // La cuenta atrás de un programa: sin `parado`, adelante.
        "gpu_aviso" => {
            let id = a.get("id").and_then(Value::as_u64).ok_or("falta el turno")?;
            crate::reparto::contestar(handle, id, a.get("parado").and_then(Value::as_str).filter(|p| ["cancelado", "pospuesto"].contains(p)));
            Ok(Value::Null)
        }
        // Hacer sitio en la gráfica: la respuesta a una pregunta.
        "gpu_hueco" => {
            let id = a.get("id").and_then(Value::as_u64).ok_or("falta la pregunta")?;
            hueco::contestar(handle, id, a.get("si").and_then(Value::as_bool).unwrap_or(false))?;
            Ok(Value::Null)
        }
        // Para los programas que generan con ComfyUI (K-Studio): abrirlo, si no lo está, y esperar a que responda. Si lo abre K-Lab, se
        // cierra solo a los minutos de no usarse.
        "comfyui_abrir" => crate::sandbox::Comfy::abrir(handle).map(|_| Value::Null).map_err(|e| format!("{e:#}")),
        // Uno de sus flujos, en el formato que se lanza.
        "comfyui_flujo" => {
            let ruta = a.get("ruta").and_then(Value::as_str).ok_or("falta la ruta del flujo")?;
            crate::sandbox::para_lanzar(handle, ruta).map(Value::Object).map_err(|e| format!("{e:#}"))
        }
        o if o.starts_with("sandbox") => crate::sandbox::orden(handle, o, a).map_err(|e| format!("{e:#}")),
        _ => Err(format!("orden desconocida: {orden}")),
    }
}
