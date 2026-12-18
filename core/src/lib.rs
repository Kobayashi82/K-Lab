//! El núcleo de K-Lab, sin ventana: los manifiestos de los programas, su estado y el entorno (junctions, variables y
//! ajustes que K-Lab necesita fuera de los programas). Lo usa el programa (`app`) y se prueba sin él.

pub mod atributos;
pub mod entorno;
pub mod estado;
pub mod grafica;
pub mod manifiesto;
pub mod red;
pub mod registro;
pub mod rutas;

pub use manifiesto::{CATEGORIAS, Programa};
pub use rutas::Raiz;
