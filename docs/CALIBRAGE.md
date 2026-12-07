# Calibrage

Objectif (étape 2 du plan) : sur au moins 5 graines, un écosystème avec plusieurs
niches qui coexistent longtemps ; de la diversité, des cycles proies-prédateurs,
des extinctions et des recolonisations, ni super-espèce unique ni effondrement
systématique.

Les chiffres ci-dessous viennent de runs `keegan` en `--release`, avec les
paramètres par défaut sauf mention contraire. Notation : *herbivores / carnivores,
espèces vivantes*.

## Valeurs retenues

| Paramètre | Valeur | Pourquoi |
|---|---|---|
| `creatures.carcass_per_size` | 8 | à 25, les carnivores vidaient les proies puis mouraient de faim |
| `creatures.meat_digestion` | **0,8** | à 0,7, les carnivores s'éteignaient sur 2 graines sur 5 avant 200 000 ticks (voir ci-dessous) |
| `creatures.hunt_base` | 0,28 | succès de chasse de base modéré |
| `creatures.initial_carnivore_fraction` | 0,15 | un régime uniforme au départ produisait surtout des omnivores qui digèrent mal les deux ressources |
| `plants.initial_fraction` | 0,5 | à 0,3, l'effondrement initial emportait les carnivores sur certaines graines |
| `creatures.speed_upkeep` | 0,09 (coût en vitesse² × taille) | avec un coût linéaire, vitesse et taille montaient au maximum |
| `creatures.camouflage_cost` | 0,2 (coût en camouflage²) | idem pour le camouflage |

Tous les paramètres sont documentés dans `crates/keegan-core/src/params.rs`.

## Validation : carte par défaut (128×80), 200 000 ticks

Avec `meat_digestion` = 0,8 (défaut actuel), échantillons tous les 20 000 ticks :

| Graine | 40 k | 100 k | 160 k | 200 k |
|---|---|---|---|---|
| 1 | 892 / 228, 4 | 738 / 141, 4 | 603 / 140, 4 | 468 / 113, 4 |
| 2 | 338 / 94, 3 | 518 / 163, 4 | 306 / 167, 4 | 559 / 90, 3 |
| 3 | 308 / 130, 2 | 265 / 99, 2 | 427 / 137, 2 | 326 / 114, 3 |
| 4 | 345 / 193, 4 | 356 / 162, 4 | 337 / 194, 5 | 285 / 156, 3 |
| 5 | 937 / 71, 4 | 879 / 40, 5 | 915 / 99, 5 | 944 / 52, 5 |
| 6 | 421 / 244, 4 | 409 / 148, 3 | 388 / 216, 2 | 378 / 141, 2 |

**6 graines sur 6** gardent herbivores et carnivores pendant 200 000 ticks, avec
des fluctuations fortes (cycles), 2 à 7 espèces vivantes selon le moment, des
extinctions et des scissions régulières (voir l'onglet Analyse d'un run
enregistré). Les traits restent à des valeurs intermédiaires et diffèrent d'une
graine à l'autre (à 200 000 ticks, camouflage moyen de 0,26 à 0,93 et taille moyenne de 0,9 à 1,9 selon la graine).

Avec l'ancienne valeur 0,7, la même validation donnait : graines 1, 2 et 4 avec
coexistence jusqu'à 200 000 ticks ; graine 3 sans carnivores vers 180 000 ticks,
graine 5 vers 80 000 ticks. Deux autres corrections ont été essayées sur ces deux
graines : `hunt_base` 0,31 et `carcass_per_size` 10 sauvaient la graine 3 mais pas
la graine 5.

Le test `crates/keegan-core/tests/population.rs` vérifie en CI une version courte
de ce résultat (coexistence sur la graine 1, herbivores seuls stables).

## Limite connue : les petites cartes

Sur une carte de 80×50, les carnivores s'éteignent sur 6 graines sur 6 en 10 000 à
20 000 ticks (les herbivores, eux, se stabilisent). Leur population y est de
quelques dizaines d'individus : une mauvaise passe suffit à l'éteindre. Réduire
la fraction initiale de carnivores, la biomasse initiale ou l'effectif de départ
n'y change rien. Le préréglage « Petite planète » le signale ; pour étudier la
prédation, utiliser la carte par défaut ou plus grande.

## Reproduire

```bash
cargo build --release -p keegan-cli
```

```bash
target/release/keegan --seed 3 --ticks 200000 --report-every 20000
```

Pour tester une variante sans modifier le code, écrire les paramètres modifiés
dans un fichier JSON (les autres gardent leur défaut), par exemple
`{"creatures": {"meat_digestion": 0.7}}`, et le passer avec `--params`.
