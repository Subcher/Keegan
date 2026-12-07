# Keegan

Simulation d'écologie évolutive : des espèces émergent et évoluent sur une
planète hexagonale générée. Le calcul est local et strictement déterministe
(même graine + mêmes paramètres = même histoire, sur tous les OS).

Le plan de développement de référence est dans [PLAN.md](PLAN.md).

## Organisation

- `crates/keegan-core` : moteur de simulation (bibliothèque, sans aucune dépendance).
- `crates/keegan-cli` : exécutable `keegan` qui lance un run et affiche des statistiques.
- `app/` : application Tauri (à partir de l'étape 4).

### Modules du moteur

| Module | Rôle |
|---|---|
| `rng` | xoshiro256** initialisé par SplitMix64, état explicite |
| `hash` | hash FNV-1a de l'état (test de déterminisme) |
| `hex` | grille pointy-top, coordonnées axiales, stockage plat, bouclage horizontal |
| `noise` | bruit de valeurs fractal, périodique en x |
| `params` | tous les paramètres, documentés (unité, défaut, effet) |
| `planet`, `biome` | relief, climat, fertilité, biomes |
| `plants` | biomasse par hexagone, repousse logistique |
| `genome` | génome de taille fixe : copie, mutation, distance |
| `creature` | phénotype (expression du génome) et bilan énergétique |
| `behavior` | perception, action, interface `DecisionPolicy` et règles simples |
| `world` | état complet et boucle de simulation |
| `stats` | statistiques instantanées |

## Lancer un run

```bash
cargo run --release -p keegan-cli -- --seed 1 --ticks 20000 --report-every 1000
```

```bash
cargo run --release -p keegan-cli -- --help
```

Le CLI affiche la planète (part de terre, biomes), puis une ligne de
statistiques par intervalle : effectif, naissances et morts (faim, vieillesse),
biomasse en pourcentage de la capacité, énergie moyenne, et moyenne ± écart-type
de chaque trait en valeurs physiques. Il termine par le hash de l'état final.

## Modèle (étape 1)

- **Planète** : relief par bruit fractal, niveau de la mer fixé par la fraction
  d'océan, montagnes au-dessus d'une altitude seuil ; température selon la
  latitude et l'altitude ; humidité selon la distance à l'océan et un bruit ;
  fertilité selon température, humidité et altitude. L'océan est infranchissable,
  la montagne coûte plus de points de mouvement et d'énergie.
- **Plantes** : `b ← b + r·(b + s·K)·(1 − b/K)` sur chaque hexagone, `K` proportionnel
  à la fertilité.
- **Herbivores** : cinq gènes normalisés (taille, vitesse, vision, investissement
  reproductif, température préférée). Coût par tick : métabolisme de base
  (taille^0,75), entretien musculaire (vitesse × taille), vision, écart au climat
  préféré ; coût par hexagone parcouru (taille × terrain). La vitesse donne des
  points de mouvement par tick. Reproduction asexuée au-dessus d'un seuil
  d'énergie, enfant muté sur un hexagone voisin. Mort de faim ou de vieillesse.
- **Comportement** : aller vers l'hexagone visible qui offre le plus de nourriture
  par occupant (corrigé de la distance), sinon errer ; derrière l'interface
  `DecisionPolicy`, remplaçable plus tard.

## Déterminisme

Règles (section 3 du plan) : un seul thread de simulation, générateur maison,
aucune `HashMap`, flottants limités à `+ − × ÷` et `sqrt`, bruit écrit dans le
projet. Deux tests y veillent :

- `crates/keegan-core/tests/determinism.rs` compare le hash de l'état après un run
  de référence à une valeur enregistrée, dans la CI sur Linux, macOS et Windows.
  Si le modèle change volontairement, mettre à jour `EXPECTED_HASH` avec la valeur
  affichée par l'échec et le dire dans le message de commit.
- `crates/keegan-core/tests/forbidden.rs` refuse les fonctions et types interdits
  dans le code du moteur.

## Compiler et tester

La version de Rust est épinglée dans `rust-toolchain.toml`.

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo fmt --all --check
```
