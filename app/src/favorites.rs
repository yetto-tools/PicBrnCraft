//! PIC favoritos: los que la persona marca con la estrella del selector.
//!
//! Van en su propio archivo (`%APPDATA%\PicBrnCraft\favoritos.txt`, un nombre por línea) y no
//! en `config.json`: una copia anterior del programa (la de la extensión de VS Code) reescribe
//! `config.json` sin los campos que no conoce y los borraría.

use crate::chipdb::Chip;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Títulos de los grupos especiales del selector.
pub const FAVORITES: &str = "★ Favoritos";
pub const OWN: &str = "✏ Chips propios";

#[derive(Clone, Debug, Default)]
pub struct Favorites(BTreeSet<String>);

impl Favorites {
    fn path() -> PathBuf {
        crate::settings::data_dir().join("favoritos.txt")
    }

    fn parse(text: &str) -> Favorites {
        Favorites(text.lines().map(|l| l.trim().to_ascii_uppercase()).filter(|l| !l.is_empty()).collect())
    }

    fn to_text(&self) -> String {
        self.0.iter().map(|n| format!("{n}\n")).collect()
    }

    pub fn load() -> Favorites {
        Self::load_from(&Self::path())
    }

    fn load_from(p: &std::path::Path) -> Favorites {
        std::fs::read_to_string(p).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    /// Lista separada por comas, para las capturas.
    pub fn from_list(list: &str) -> Favorites {
        Self::parse(&list.replace(',', "\n"))
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::path())
    }

    fn save_to(&self, p: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(p, self.to_text())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains(&name.trim().to_ascii_uppercase())
    }

    /// Marca o desmarca; devuelve si quedó marcado.
    pub fn toggle(&mut self, name: &str) -> bool {
        let n = name.trim().to_ascii_uppercase();
        if self.0.remove(&n) {
            return false;
        }
        self.0.insert(n)
    }
}

/// Grupo del selector al que pertenece un chip (aparte de Favoritos).
pub fn own_group(c: &Chip) -> String {
    if c.user {
        OWN.to_string()
    } else {
        c.family_group()
    }
}

/// Grupos del selector: favoritos, propios y familias (10F, 12C, 12CE, 12F, 16C, 16F, 18F...).
/// Un favorito sale también en su familia, salvo al buscar, para no repetir resultados. Los
/// favoritos ocultos (INCLUDE=N) se ven siempre en su sección.
pub fn groups(chips: &[Chip], favs: &Favorites, filter: &str, show_hidden: bool) -> Vec<(String, Vec<usize>)> {
    let f = filter.trim().to_ascii_uppercase();
    let mut groups: Vec<(String, Vec<usize>)> = vec![];
    let mut add = |key: String, i: usize| match groups.iter_mut().find(|(k, _)| *k == key) {
        Some((_, v)) => v.push(i),
        None => groups.push((key, vec![i])),
    };
    for (i, c) in chips.iter().enumerate() {
        if !f.is_empty() && !c.name.to_ascii_uppercase().contains(&f) {
            continue;
        }
        // Un oculto no sale en ningún grupo, tampoco en Favoritos.
        if !show_hidden && !c.include {
            continue;
        }
        let fav = favs.has(&c.name);
        if fav {
            add(FAVORITES.to_string(), i);
        }
        if !fav || f.is_empty() {
            add(own_group(c), i);
        }
    }
    groups.sort_by_key(|(k, _)| {
        let digits: String = k.chars().take_while(char::is_ascii_digit).collect();
        match (k.as_str(), digits.parse::<u32>()) {
            (FAVORITES, _) => (0, 0, String::new()),
            (OWN, _) => (1, 0, String::new()),
            (_, Ok(n)) => (2, n, k[digits.len()..].to_string()),
            _ => (3, 0, k.clone()),
        }
    });
    for (_, v) in groups.iter_mut() {
        v.sort_by(|a, b| chips[*a].name.cmp(&chips[*b].name));
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(chips: &[Chip], name: &str) -> usize {
        chips.iter().position(|c| c.name == name).unwrap()
    }

    #[test]
    fn toggles_and_survives_a_round_trip() {
        let mut f = Favorites::default();
        assert!(f.toggle("16f887"));
        assert!(f.toggle("16F886"));
        assert!(!f.toggle("16F886"));
        let p = std::env::temp_dir().join(format!("picbrncraft-favoritos-{}.txt", std::process::id()));
        f.save_to(&p).unwrap();
        let g = Favorites::load_from(&p);
        let _ = std::fs::remove_file(&p);
        assert!(g.has("16F887") && !g.has("16F886"));
        assert!(!Favorites::load_from(&p).has("16F887")); // sin archivo: lista vacía
    }

    #[test]
    fn favorites_come_first_and_also_stay_in_their_family() {
        let mut chips = crate::chipdb::builtin();
        let (a, b) = (index(&chips, "16F887"), index(&chips, "16F882"));
        chips[b].include = false;
        chips[index(&crate::chipdb::builtin(), "16F883")].user = true;
        let favs = Favorites::from_list("16F887,16F882,NOEXISTE");
        let g = groups(&chips, &favs, "", false);
        assert_eq!(g[0], (FAVORITES.to_string(), vec![a])); // el oculto no, aunque sea favorito
        assert_eq!(g[1].0, OWN);
        let family = &g.iter().find(|(k, _)| k == "16F").unwrap().1;
        assert!(family.contains(&a) && !family.contains(&b));
    }

    #[test]
    fn search_does_not_repeat_favorites() {
        let chips = crate::chipdb::builtin();
        let g = groups(&chips, &Favorites::from_list("16F887"), "16f88", true);
        let all: Vec<usize> = g.iter().flat_map(|(_, v)| v.clone()).collect();
        assert_eq!(all.iter().filter(|i| chips[**i].name == "16F887").count(), 1);
        assert_eq!(all[0], index(&chips, "16F887"));
        assert!(groups(&chips, &Favorites::default(), "", true).iter().all(|(k, _)| k != FAVORITES));
    }
}
