# Keegan

Simulation d'écologie évolutive. Sur une planète hexagonale générée, des
animaux mangent, chassent, fuient, se reproduisent avec mutation et meurent ;
des espèces émergent, se séparent et s'éteignent sous l'effet de la sélection
naturelle, de la prédation et du climat.

- **Déterministe** : même graine + mêmes paramètres = même histoire, au bit près,
  sur Linux, macOS et Windows (vérifié en CI).
- **Application de bureau** (Tauri) : rendu 3D low poly en vue isométrique,
  individus modelés d'après leur génome, analyse et comparaison de runs.
- **Ligne de commande** : runs longs, enregistrement, reprise, export CSV et
  Newick.

Le plan de développement de référence est dans [PLAN.md](PLAN.md).

## Installer

Les installateurs (Linux `.deb`, `.rpm`, `.AppImage` ; macOS `.dmg` ; Windows
`.msi` et `.exe`) sont construits par le workflow GitHub Actions
**Installateurs** (`.github/workflows/release.yml`) :

- lancé à la main depuis l'onglet *Actions* : installateurs téléchargeables dans
  les artefacts du run ;
- lancé par une étiquette `v*` (par exemple `v0.1.0`) : brouillon de version
  GitHub avec les installateurs attachés.

Les installateurs ne sont pas signés : macOS et Windows affichent un
avertissement au premier lancement.

## L'application

![Vue de simulation : planète en vue isométrique, individus et panneau de statistiques](docs/capture.jpg)

**Simulation** : *Nouvelle planète…* (préréglages, graine, taille, climat, et
éditeur de tous les paramètres avec leur documentation), lecture / pause
(barre d'espace), pas à pas, vitesse de 1 à 2 000 ticks/s ou maximale.

- Vue isométrique à angle fixe : glisser pour se déplacer, molette pour zoomer.
  Un clic sur un individu affiche ses traits, ses gènes et sa séquence d'ADN
  annotée (promoteurs, codes, codons, stops).
- Tuiles en prismes (hauteur = altitude), arbres selon le biome et la biomasse.
- Individus générés à partir du génome : taille → gabarit, vitesse → longueur des
  pattes, vision → yeux, régime → museau et crocs, température préférée →
  silhouette trapue à petites oreilles et queue courte (froid) ou élancée à grandes
  oreilles et longue queue (chaud), investissement reproductif → ventre plus ou
  moins gros, agressivité → cornes, camouflage → couleur rapprochée de celle du
  sol. Petites animations : trot, respiration, broutage, regard, queue, oreilles,
  clignement des yeux, virages progressifs.
- Couleurs : naturel, espèces, biomes, biomasse, température.
- Panneaux : statistiques en direct, espèces vivantes, **événements**
  (changement de température global, catastrophe), **enregistrement** (dossier de
  run, réouverture d'un run).

**Analyse** : ouvre un dossier de run (même pendant l'enregistrement) :
population par espèce ou par régime, arbre phylogénétique interactif,
distribution de chaque gène au cours du temps, climat et végétation, cartes de
densité et de biomasse avec curseur temporel, liste des événements, export CSV +
Newick.

**Comparaison** : jusqu'à 4 runs enregistrés superposés (population, régimes,
espèces, biomasse, température, prédation, gène moyen) et tableau des paramètres
qui les distinguent.

### Dans un navigateur

Sans webview (ou pour le développement), `keegan-serve` sert l'interface et la
même API en HTTP local :

```bash
cd app && npm ci && npm run build && cd ..
```

```bash
cargo run --release -p keegan-view --bin keegan-serve -- --static app/dist
```

puis ouvrir <http://127.0.0.1:7878/>. Les chemins de dossiers (enregistrement,
ouverture) sont alors ceux de la machine qui exécute le serveur.

## Ligne de commande

```bash
cargo run --release -p keegan-cli -- --seed 1 --ticks 20000 --report-every 1000
```

```bash
cargo run --release -p keegan-cli -- --seed 1 --ticks 200000 --out runs/r1
```

```bash
cargo run --release -p keegan-cli -- --resume runs/r1 --ticks 400000
```

```bash
cargo run --release -p keegan-cli -- export runs/r1
```

```bash
cargo run --release -p keegan-cli -- --help
```

`--out` enregistre le run (sauvegarde complète tous les `--save-every` ticks,
historique échantillonné tous les `--sample-every` ticks) ; `--resume` le
reprend exactement là où il s'était arrêté ; `export` écrit `global.csv`,
`species_series.csv`, `trait_histograms.csv`, `species_tree.csv`, `events.csv` et
`tree.nwk`. `--params FICHIER` charge des paramètres JSON (les champs absents
gardent leur défaut) ; `--dump-params` affiche les paramètres effectifs.

## Modèle

- **Planète** : grille d'hexagones (sommet pointu, coordonnées axiales, bouclage
  horizontal facultatif) ; relief par bruit fractal, océan infranchissable,
  montagnes coûteuses ; température selon latitude et altitude, humidité selon la
  distance à l'océan, fertilité et biomes qui en découlent.
- **Climat** : fixe, saisonnier (hémisphères opposés) ou dérivant, plus un écart
  global déclenchable ; la fertilité suit la température.
- **Plantes** : une biomasse par hexagone, repousse logistique
  `b ← b + r·(b + s·K)·(1 − b/K)`.
- **Génome** : un ADN (bases A, C, G, T) transcrit à la naissance en 8 traits
  dans `[0, 1]` — taille, vitesse, vision, régime, température préférée,
  investissement reproductif, agressivité, camouflage. Un gène = un promoteur
  `TATAAA` (une erreur tolérée), un code de 4 bases désignant le trait, des
  codons lus jusqu'à un stop ; l'activité du gène est la somme des poids des
  codons. Plusieurs copies d'un gène s'additionnent avec saturation
  (`1 − Π(1 − aᵢ)`), un trait sans gène vaut 0. Reproduction asexuée ; à la
  copie : substitutions, insertions et délétions (décalage du cadre de lecture),
  duplication et perte de segments. Voir `crates/keegan-core/src/genome.rs`.
  Âge maximal selon la taille.
- **Énergie** : métabolisme `taille^0,75`, entretien `vitesse² × taille`,
  vision, camouflage², inadéquation climatique (la taille protège du froid),
  déplacement. Digestion des plantes `(1 − régime)²`, de la viande `régime²` : un
  généraliste digère mal les deux.
- **Comportement** (règles derrière l'interface `DecisionPolicy`) : fuir une
  menace repérée (probabilité = prudence), aller vers la meilleure nourriture
  visible, chasser quand on a faim, sinon errer. Le camouflage réduit la
  probabilité d'être repéré, par un prédateur comme par une proie.
- **Espèces** : recensement périodique, rattachement au centroïde de génome le
  plus proche sous un seuil ; un groupe divergent persistant devient une espèce
  fille (scission) ; arbre phylogénétique et événements.

Chaque paramètre est documenté (nom, unité, défaut, effet) dans
`crates/keegan-core/src/params.rs` ; l'application affiche cette même
documentation, et un test vérifie que les défauts écrits sont les vrais.

## Organisation

| Dossier | Rôle |
|---|---|
| `crates/keegan-core` | moteur de simulation (dépend seulement de serde) |
| `crates/keegan-cli` | exécutable `keegan` |
| `crates/keegan-view` | fil de simulation, instantanés binaires, API de l'interface, `keegan-serve` |
| `app/` | interface React + TypeScript + three.js (Vite) |
| `app/src-tauri` | application Tauri 2 (hors de l'espace de travail Cargo) |
| `docs/` | [formats](docs/FORMATS.md), [calibrage](docs/CALIBRAGE.md), [performance](docs/PERFORMANCE.md) |

## Déterminisme

Un seul fil de simulation, générateur maison (xoshiro256**), aucune
`HashMap`/`HashSet`, flottants limités à `+ − × ÷` et `sqrt`, bruit écrit dans le
projet. Tests :

- `tests/determinism.rs` : hash de l'état après un run de référence, comparé à
  une valeur enregistrée, en CI sur les trois OS. Si le modèle change
  volontairement, mettre à jour `EXPECTED_HASH` et le dire dans le commit.
- `tests/save_load.rs` : sauvegarder, recharger et continuer donne exactement le
  même état qu'un run ininterrompu.
- `tests/forbidden.rs` : refuse les fonctions et types interdits dans le moteur.

Le fil de l'interface ne change rien au calcul (test dans `keegan-view`).

## Développer

Prérequis : Rust (version épinglée dans `rust-toolchain.toml`), Node.js 22 et,
sous Linux, les bibliothèques de la webview :

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev librsvg2-dev
```

Moteur, CLI et pont :

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo fmt --all --check
```

Interface et application :

```bash
cd app && npm ci
```

```bash
npm run tauri dev
```

```bash
npm run tauri build
```

La CI (`.github/workflows/ci.yml`) exécute fmt, clippy et les tests sur Linux,
macOS et Windows, puis construit l'interface et vérifie l'application Tauri.
