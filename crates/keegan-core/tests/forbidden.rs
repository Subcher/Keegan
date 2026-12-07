//! Garde-fou des règles de déterminisme (PLAN.md, section 3) : le code du moteur
//! ne doit utiliser ni fonctions flottantes non exactes, ni tables de hachage
//! (ordre d'itération non fixé), ni aléatoire système, ni fils d'exécution.

use std::fs;
use std::path::Path;

const FORBIDDEN: &[&str] = &[
    ".powf(",
    ".powi(",
    ".exp(",
    ".exp2(",
    ".exp_m1(",
    ".ln(",
    ".ln_1p(",
    ".log(",
    ".log2(",
    ".log10(",
    ".sin(",
    ".cos(",
    ".tan(",
    ".sin_cos(",
    ".asin(",
    ".acos(",
    ".atan(",
    ".atan2(",
    ".sinh(",
    ".cosh(",
    ".tanh(",
    ".cbrt(",
    ".hypot(",
    ".mul_add(",
    "HashMap",
    "HashSet",
    "RandomState",
    "thread_rng",
    "std::thread",
    "SystemTime",
    "Instant",
];

fn scan(dir: &Path, violations: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            scan(&path, violations);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                for pat in FORBIDDEN {
                    if code.contains(pat) {
                        violations.push(format!("{}:{} : {pat}", path.display(), n + 1));
                    }
                }
            }
        }
    }
}

#[test]
fn aucune_construction_interdite_dans_le_moteur() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut violations = Vec::new();
    scan(&src, &mut violations);
    assert!(
        violations.is_empty(),
        "constructions interdites :\n{}",
        violations.join("\n")
    );
}
