//! Documentation des paramètres, extraite des commentaires de `params.rs` du cœur :
//! la documentation n'existe qu'à un seul endroit.

use std::collections::BTreeMap;

const SOURCE: &str = include_str!("../../keegan-core/src/params.rs");

/// Section JSON correspondant à chaque structure de paramètres.
const SECTIONS: [(&str, &str); 6] = [
    ("WorldParams", "world"),
    ("ClimateParams", "climate"),
    ("PlantParams", "plants"),
    ("CreatureParams", "creatures"),
    ("BehaviorParams", "behavior"),
    ("SpeciesParams", "species"),
];

/// `section → champ → documentation`. Un champ sans commentaire propre (ex.
/// `size_max` après `size_min`) reprend celui du champ précédent.
pub fn param_docs() -> BTreeMap<&'static str, BTreeMap<String, String>> {
    let mut out: BTreeMap<&'static str, BTreeMap<String, String>> = BTreeMap::new();
    let mut section: Option<&'static str> = None;
    let mut doc: Vec<&str> = Vec::new();
    let mut last = String::new();
    for line in SOURCE.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("pub struct ") {
            let name = rest.split_whitespace().next().unwrap_or("");
            section = SECTIONS.iter().find(|(s, _)| *s == name).map(|(_, k)| *k);
            doc.clear();
            last.clear();
            continue;
        }
        if t == "}" {
            section = None;
            continue;
        }
        let Some(sec) = section else {
            doc.clear();
            continue;
        };
        if let Some(d) = t.strip_prefix("///") {
            doc.push(d.trim());
        } else if let Some(rest) = t.strip_prefix("pub ") {
            if let Some((name, _)) = rest.split_once(':') {
                if !doc.is_empty() {
                    last = doc.join(" ");
                }
                doc.clear();
                out.entry(sec)
                    .or_default()
                    .insert(name.trim().to_string(), last.clone());
            }
        } else if t.is_empty() {
            doc.clear();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use keegan_core::SimParams;

    /// Chaque champ sérialisé a une documentation non vide, et réciproquement.
    #[test]
    fn tous_les_parametres_documentes() {
        let docs = super::param_docs();
        let v = serde_json::to_value(SimParams::default()).unwrap();
        let sections = v.as_object().unwrap();
        assert_eq!(sections.len(), docs.len());
        for (sec, fields) in sections {
            let d = &docs[sec.as_str()];
            let fields = fields.as_object().unwrap();
            assert_eq!(fields.len(), d.len(), "section {sec}");
            for name in fields.keys() {
                let text = d
                    .get(name)
                    .unwrap_or_else(|| panic!("{sec}.{name} sans doc"));
                assert!(!text.is_empty(), "{sec}.{name} : doc vide");
            }
        }
    }

    /// Nombres écrits après « Défaut : » (espaces de milliers et signe − admis).
    fn documented_numbers(doc: &str) -> Vec<f64> {
        let Some(pos) = doc.find("Défaut") else {
            return Vec::new();
        };
        let text: String = doc[pos..]
            .chars()
            .filter(|c| !matches!(c, ' ' | '\u{202f}' | '\u{a0}'))
            .map(|c| if c == '−' { '-' } else { c })
            .collect();
        let mut out = Vec::new();
        let mut cur = String::new();
        for c in text.chars().chain(std::iter::once(' ')) {
            if c.is_ascii_digit() || c == '.' || (c == '-' && cur.is_empty()) {
                cur.push(c);
            } else {
                if let Ok(v) = cur.trim_end_matches('.').parse::<f64>() {
                    out.push(v);
                }
                cur.clear();
                if c == '-' {
                    cur.push(c);
                }
            }
        }
        out
    }

    /// La valeur par défaut écrite dans la documentation est la vraie.
    #[test]
    fn defauts_documentes_exacts() {
        let docs = super::param_docs();
        let v = serde_json::to_value(SimParams::default()).unwrap();
        for (sec, fields) in v.as_object().unwrap() {
            for (name, value) in fields.as_object().unwrap() {
                let doc = &docs[sec.as_str()][name];
                assert!(
                    doc.contains("Défaut"),
                    "{sec}.{name} : défaut non documenté"
                );
                if let Some(x) = value.as_f64() {
                    let nums = documented_numbers(doc);
                    assert!(
                        nums.iter().any(|n| (n - x).abs() < 1e-9),
                        "{sec}.{name} = {x}, documentation : {doc}"
                    );
                }
            }
        }
    }
}
