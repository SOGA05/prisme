//! Protocoles des écrans : Thermalright, Lian Li, Corsair, Turing et compatibles.
//! Code repris de Cryo ; voir le README de ce dossier pour l'origine et les modifications.

pub mod corsair;
pub mod ecrans;
pub mod encodage;
pub mod erreur;
pub mod image;
pub mod lianli;
pub mod materiel;
pub mod profil;
pub mod registre;
pub mod scsi;
pub mod thermalright;
pub mod turing;

pub use erreur::{Erreur, Resultat};
pub use image::Image;
