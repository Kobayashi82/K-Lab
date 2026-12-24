//! El núcleo de K-Lab, sin ventana: los manifiestos de los programas, su estado y el entorno (junctions, variables y
//! ajustes que K-Lab necesita fuera de los programas). Lo usa el programa (`app`) y se prueba sin él.

pub mod ajustes;
pub mod llamaswap;
pub mod atributos;
pub mod avisos;
pub mod configuracion;
pub mod dependencias;
pub mod diario;
pub mod disco;
pub mod entorno;
pub mod estado;
pub mod grafica;
pub mod guardado;
pub mod hueco;
pub mod juegos;
pub mod manifiesto;
pub mod modelos;
pub mod red;
pub mod registro;
pub mod rutas;
pub mod turnos;
pub mod version;

pub use manifiesto::{CATEGORIAS, Programa};
pub use rutas::Raiz;
