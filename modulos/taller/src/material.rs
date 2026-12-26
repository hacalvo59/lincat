//! El material de la pieza: su grupo. Manda en los datos de corte de cada herramienta (la
//! misma fresa va mucho más rápido en aluminio que en acero) y en el refrigerante.
//!
//! Los datos de siempre de una ficha son los de la madera; los de los otros grupos viven en la
//! tabla de cortes de la biblioteca ([`crate::biblioteca::CorteMaterial`]).

/// El grupo del material de la pieza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrupoMaterial {
    /// Madera y tableros: los datos de siempre de cada ficha.
    #[default]
    Madera,
    Plastico,
    Aluminio,
    /// Cobre, bronce y latón.
    Cobre,
    Fundicion,
    Acero,
    Inoxidable,
}

/// Cómo se enfría el corte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enfriado {
    Seco,
    /// Niebla (M7): aceite en aire, lo justo para que la viruta no se pegue.
    Niebla,
    /// Inundación (M8): chorro de refrigerante.
    Inundacion,
}

/// Los grupos en orden: el grupo, su clave en los archivos y su nombre en pantalla.
pub const GRUPOS: [(GrupoMaterial, &str, &str); 7] = [
    (GrupoMaterial::Madera, "madera", "Madera y tableros"),
    (GrupoMaterial::Plastico, "plastico", "Plástico"),
    (GrupoMaterial::Aluminio, "aluminio", "Aluminio"),
    (GrupoMaterial::Cobre, "cobre", "Cobre, bronce y latón"),
    (GrupoMaterial::Fundicion, "fundicion", "Fundición"),
    (GrupoMaterial::Acero, "acero", "Acero"),
    (GrupoMaterial::Inoxidable, "inoxidable", "Acero inoxidable"),
];

impl GrupoMaterial {
    /// Su lugar en [`GRUPOS`].
    pub fn indice(self) -> usize {
        GRUPOS.iter().position(|(g, _, _)| *g == self).unwrap_or(0)
    }

    pub fn de_indice(i: usize) -> Option<GrupoMaterial> {
        GRUPOS.get(i).map(|(g, _, _)| *g)
    }

    /// La clave en los archivos.
    pub fn clave(self) -> &'static str {
        GRUPOS[self.indice()].1
    }

    /// El nombre en pantalla.
    pub fn nombre(self) -> &'static str {
        GRUPOS[self.indice()].2
    }

    /// El nombre dentro de una frase («datos para el acero»).
    pub fn en_frase(self) -> &'static str {
        match self {
            GrupoMaterial::Madera => "la madera",
            GrupoMaterial::Plastico => "el plástico",
            GrupoMaterial::Aluminio => "el aluminio",
            GrupoMaterial::Cobre => "el cobre, bronce o latón",
            GrupoMaterial::Fundicion => "la fundición",
            GrupoMaterial::Acero => "el acero",
            GrupoMaterial::Inoxidable => "el acero inoxidable",
        }
    }

    pub fn de_clave(c: &str) -> Option<GrupoMaterial> {
        GRUPOS.iter().find(|(_, k, _)| *k == c).map(|(g, _, _)| *g)
    }

    /// ¿Es un metal?
    pub fn es_metal(self) -> bool {
        !matches!(self, GrupoMaterial::Madera | GrupoMaterial::Plastico)
    }

    /// El enfriado que se usa si la operación no dice otro: seco la madera, el plástico y la
    /// fundición (su viruta es polvo); niebla el aluminio y el cobre (que no se pegue);
    /// inundación los aceros (el calor).
    pub fn enfriado(self) -> Enfriado {
        match self {
            GrupoMaterial::Madera | GrupoMaterial::Plastico | GrupoMaterial::Fundicion => Enfriado::Seco,
            GrupoMaterial::Aluminio | GrupoMaterial::Cobre => Enfriado::Niebla,
            GrupoMaterial::Acero | GrupoMaterial::Inoxidable => Enfriado::Inundacion,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_grupos_y_sus_claves() {
        for (i, (g, k, _)) in GRUPOS.iter().enumerate() {
            assert_eq!(g.indice(), i);
            assert_eq!(GrupoMaterial::de_indice(i), Some(*g));
            assert_eq!(GrupoMaterial::de_clave(k), Some(*g));
            assert_eq!(g.clave(), *k);
        }
        assert_eq!(GrupoMaterial::de_clave("vidrio"), None);
        assert_eq!(GrupoMaterial::default(), GrupoMaterial::Madera);
        assert!(!GrupoMaterial::Plastico.es_metal() && GrupoMaterial::Fundicion.es_metal());
        assert_eq!(GrupoMaterial::Acero.enfriado(), Enfriado::Inundacion);
        assert_eq!(GrupoMaterial::Aluminio.enfriado(), Enfriado::Niebla);
        assert_eq!(GrupoMaterial::Madera.enfriado(), Enfriado::Seco);
    }
}
