# Keegan : simulation d'écologie évolutive (plan de développement)

Ce document est la référence du projet. À lire en entier avant de commencer. Les décisions de la section 1 sont figées : ne pas les remettre en cause sans me demander. Les valeurs numériques de la section 4 sont des points de départ à calibrer, pas des vérités.

## 0. Idée du projet

Application de bureau (Windows, macOS, Linux) qui simule des espèces évoluant sur une planète générée. Le calcul se fait en local sur la machine de l'utilisateur. On regarde l'évolution en direct, puis on analyse l'histoire après coup. Usage personnel, mais le code doit rester propre et testé.

## 1. Décisions figées

- **Cœur de simulation en Rust**, sans aucune dépendance au rendu ni à l'interface (crate `keegan-core`).
- **Application en Tauri** (backend Rust) avec une **interface React + TypeScript** (Vite).
- **Carte 2D hexagonale** : hexagones « pointy-top », coordonnées axiales, stockage en tableaux plats. Bouclage horizontal activable dans les paramètres.
- **Rendu 3D low poly en vue isométrique** (décision du 7 décembre 2026) : la simulation reste sur la carte 2D ; seul l'affichage est en 3D. Tuiles en prismes dont la hauteur suit l'altitude, caméra orthographique sous un angle isométrique **fixe** (déplacement et zoom, pas de rotation). La forme et la couleur des animaux découlent de leur génome (taille, vitesse, vision, régime, camouflage…).
- **Modèle hybride** : plantes = ressource en grille (une biomasse par hexagone) ; animaux = agents individuels, sur un hexagone précis (plusieurs individus possibles par hexagone).
- **Espèces émergentes** (jamais définies à la main) : regroupement par proximité génétique, arbre phylogénétique.
- **Reproduction asexuée** au départ (un parent, un enfant muté).
- **Planète terrestre** seulement (l'océan est infranchissable).
- **Durée de vie maximale** : les individus meurent de faim, de prédation ou de vieillesse.
- **Climat paramétrable** : fixe, saisonnier (cycle) ou dérive lente.
- **Déterminisme strict** : même graine + mêmes paramètres = exactement la même histoire, sur tous les OS.
- **Visualisation en direct** ET **enregistrement de l'histoire** pour l'analyse après coup.
- Échelle visée : au minimum quelques milliers d'individus, avec une marge pour des dizaines de milliers.
- Plus tard, sans y penser maintenant : cerveau évolutif (petit réseau de neurones dans le génome), reproduction sexuée, espèces aquatiques. Ne pas fermer ces portes (génome et comportement derrière des interfaces claires).

## 2. Structure du dépôt

```
Keegan/
  Cargo.toml                (workspace)
  PLAN.md
  README.md
  crates/
    keegan-core/            moteur de simulation (lib, sans dépendance graphique)
    keegan-cli/             exécutable en ligne de commande : lance un run, affiche des stats
  app/                      application Tauri
    src-tauri/              backend Rust (thread de simulation, commandes)
    src/                    frontend React + TypeScript
  .github/workflows/ci.yml  tests sur Linux, macOS, Windows
```

## 3. Règles de déterminisme (à respecter dès la première ligne)

1. Un seul thread pour la logique de simulation. Le parallélisme ne sert qu'à l'interface et à l'enregistrement.
2. Générateur aléatoire maison, simple et à état explicite (par exemple xoshiro256** ou PCG), jamais l'aléatoire du système. Tout l'état aléatoire fait partie de l'état sauvegardé.
3. Ordre de parcours toujours identique : pas d'itération sur `HashMap`/`HashSet`. Utiliser `Vec` indexés, ou `BTreeMap` si une table associative est nécessaire.
4. Flottants : n'utiliser que `+ - * /` et `sqrt` (exacts selon IEEE 754) dans la logique de simulation. Éviter `powf`, `exp`, `ln`, `sin`, `cos` dont le résultat peut varier d'une plateforme à l'autre. Si une puissance ou une exponentielle est nécessaire, utiliser une table précalculée ou une approximation polynomiale écrite dans le projet. Pas d'optimisation de type « fast-math ».
5. Génération de la planète elle aussi déterministe (bruit écrit dans le projet).
6. **Test de référence** : une graine fixe, N ticks, et un hash de l'état final comparé à une valeur enregistrée. Ce test tourne dans la CI sur les trois OS. S'il échoue sur un OS, c'est un bug à corriger tout de suite.

## 4. Modèle de vie (spécification)

Principe : **chaque avantage a un coût**, sinon tout converge vers une seule super-espèce.

### 4.1 Génome (traits continus, chacun borné)
| Trait | Effet utile | Coût |
|---|---|---|
| taille | gagne les combats, résiste au froid, plus de réserve | métabolisme plus lourd, plus de nourriture requise |
| vitesse | fuit, chasse, trouve la nourriture plus loin | énergie dépensée à chaque déplacement |
| vision | repère nourriture et prédateurs de loin | coût permanent proportionnel au rayon |
| régime (0 herbivore, 1 carnivore) | accès à des ressources différentes | efficacité de digestion : un généraliste digère mal les deux |
| température préférée | prospère dans son climat | pénalité quand le climat local s'en écarte |
| investissement reproductif | peu de petits bien dotés, ou beaucoup de petits | compromis nombre/qualité |
| prudence/agressivité | meilleure chasse ou meilleure fuite | risque et dépense d'énergie |
| camouflage | moins souvent repéré (par un prédateur comme par une proie) | coût permanent (pigmentation, comportement) |

Commencer avec 6 ou 7 traits au plus. Le camouflage a été ajouté le 7 décembre 2026 (8 traits au total). Le génome est une structure isolée (copie, mutation, distance entre deux génomes) pour pouvoir le remplacer ou l'étendre plus tard.

Décision du 7 décembre 2026 : le génome à 8 valeurs est **remplacé par un ADN**. Les traits sont lus par transcription (promoteurs, code du trait, codons, stops) ; les mutations sont des substitutions, des insertions/délétions et des duplications ou pertes de segments ; plusieurs copies d'un gène s'additionnent avec saturation. La distance génétique reste calculée sur les traits exprimés.

### 4.2 Énergie
Chaque individu a une réserve d'énergie. À chaque tick il paie : métabolisme de base (fonction de la taille), déplacement (vitesse × taille), perception (vision), inadéquation climatique. Il gagne de l'énergie en mangeant. Énergie à zéro = mort. Mort aussi à l'âge maximal (durée de vie dépendant de la taille, avec un peu de variation).

### 4.3 Nourriture
- **Plantes** : biomasse par hexagone, repousse de façon logistique selon la fertilité (température, humidité, relief). Brouter réduit la biomasse, donc la surexploitation appauvrit une zone et provoque des migrations.
- **Chasse** : un carnivore repère une proie dans son rayon de vision (en hexagones), s'en approche, et l'attaque quand elle est à portée. Le succès dépend de l'écart de taille et de vitesse. Une proie plus rapide peut s'échapper.
- L'énergie obtenue en mangeant dépend du régime (efficacité).

### 4.4 Reproduction
Quand l'énergie dépasse un seuil (lié au trait de reproduction), l'individu donne naissance à un enfant sur un hexagone voisin : coût en énergie pour le parent, transfert d'une partie de sa réserve à l'enfant, mutation de l'ADN (taux réglables dans les paramètres). Plafond de population configurable pour protéger les performances.

### 4.5 Environnement
- Relief : océan infranchissable, montagnes coûteuses à traverser.
- Climat : température et humidité par hexagone, calculées à partir de la latitude, de l'altitude et du bruit ; recalculées tous les N ticks selon le mode de climat (fixe, saisonnier, dérive).
- Biomes déduits du climat (utiles pour l'affichage et l'analyse).
- Perception simple : chaque individu connaît les hexagones dans son rayon de vision (nourriture, autres individus). Comportement par règles simples (aller vers la meilleure nourriture, fuir les prédateurs plus gros, chasser), derrière une interface « décision » qu'on pourra remplacer plus tard par un réseau de neurones.

### 4.6 Espèces émergentes
- Distance génétique entre deux génomes (traits normalisés).
- Tous les N ticks, regroupement des individus en espèces ; une espèce hérite de l'identifiant de son groupe parent ; une scission durable en deux groupes crée une nouvelle espèce avec lien de parenté ; une espèce sans individu est marquée éteinte.
- Le résultat est un arbre phylogénétique (identifiant, parent, tick d'apparition, tick d'extinction, génome moyen).
- Méthode à choisir et justifier : assignation incrémentale au centroïde le plus proche avec seuil, plutôt qu'un clustering complet à chaque fois.

## 5. Étapes de développement

Chaque étape se termine par : tests qui passent, CI verte, commit clair. S'arrêter et me montrer l'état à la fin de chaque étape.

### Étape 1 : fondations du cœur (CLI uniquement)
- Workspace Cargo, CI GitHub Actions (Linux, macOS, Windows : `cargo test`, `cargo clippy`, `cargo fmt --check`).
- Générateur aléatoire, grille hexagonale (coordonnées axiales, voisins, distance, bouclage horizontal), génération de planète (relief, température, humidité, fertilité, biomes).
- Plantes qui poussent. Herbivores avec génome, énergie, mouvement, reproduction, mutation, âge maximal.
- `keegan-cli` : lance un run avec graine et nombre de ticks, affiche des statistiques périodiques (effectifs, moyennes des traits, biomasse).
- Test de déterminisme par hash d'état (section 3.6).
- **Critère de réussite** : une population d'herbivores se stabilise sans s'éteindre ni exploser, et les moyennes des traits dérivent de façon plausible.

### Étape 2 : carnivores, compromis, calibrage
- Régime, chasse, coûts des traits, climat paramétrable (fixe, saisonnier, dérive).
- Structure de paramètres de simulation unique (sérialisable), avec valeurs par défaut documentées.
- Calibrage : plusieurs graines, runs longs (centaines de milliers de ticks). On veut de la diversité, des cycles proies-prédateurs, des extinctions et des recolonisations, et pas une super-espèce unique ni un effondrement systématique.
- **Critère de réussite** : sur au moins 5 graines différentes, un écosystème avec plusieurs niches coexiste sur de longues durées.

### Étape 3 : espèces, enregistrement, sauvegarde
- Détection des espèces et arbre phylogénétique (section 4.6).
- Enregistreur : tous les K ticks, effectifs par espèce, moyennes des traits, événements (apparition, extinction, scission). Format compact documenté, avec lecture simple.
- Sauvegarde et rechargement complets de l'état (reprendre un run donne exactement la même suite que ne pas l'avoir interrompu : test dédié).
- **Critère de réussite** : le CLI exporte un arbre des espèces et des séries temporelles lisibles, et le test sauvegarde/rechargement est vert.

### Étape 4 : coquille Tauri et rendu en direct
- Projet Tauri + React + TypeScript (Vite).
- Thread de simulation séparé, avec commandes : nouvelle planète (graine, taille, paramètres), lancer, pause, pas à pas, vitesse.
- Instantanés binaires compacts (pas de JSON) envoyés à environ 30 Hz : état des plantes, positions et espèces des individus.
- Rendu 3D low poly des hexagones et des individus avec WebGL (instanciation), caméra isométrique à angle fixe avec zoom et déplacement, couleur par espèce ou par biome ou par biomasse. Modèles d'animaux générés à partir du génome ; le camouflage rapproche la couleur de l'animal de celle du biome.
- Panneau latéral : paramètres de la simulation, statistiques en direct.
- **Critère de réussite** : 5 000 individus affichés de façon fluide, simulation pilotable depuis l'interface.

### Étape 5 : analyse après coup
- Vues dans l'application : courbes d'effectifs par espèce, arbre phylogénétique interactif, distribution des traits dans le temps, cartes de chaleur (densité, biomasse), liste des événements.
- Chargement d'un run enregistré, lecture de son histoire, export CSV.
- **Critère de réussite** : on peut laisser tourner un run, le fermer, le rouvrir et analyser son histoire.

### Étape 6 : expériences et finitions
- Comparaison de deux runs (mêmes graines, paramètres différents), préréglages de paramètres, événements déclenchables (changement de climat, catastrophe).
- Performance : profilage, passage des créatures en structure de tableaux (un tableau par champ) si nécessaire, objectif de dizaines de milliers d'individus.
- Installateurs pour les trois OS via Tauri, README complet.

## 6. Consignes de travail pour Claude Code

- Travailler une étape à la fois, dans l'ordre. Ne pas anticiper les étapes suivantes.
- Le 7 décembre 2026, après l'étape 1, consigne d'enchaîner toutes les étapes restantes sans s'arrêter entre chacune.
- Pas de dépendances inutiles dans `keegan-core` (idéalement uniquement `serde` pour la sérialisation).
- Tout ce qui touche à la logique de simulation est couvert par des tests unitaires ; les règles de déterminisme (section 3) ne se négocient pas.
- Documenter chaque paramètre de simulation (nom, unité, valeur par défaut, effet).
- Commits petits et clairs, en français ou en anglais mais de façon cohérente.
- En cas de doute sur une règle du modèle de vie ou de choix d'architecture : poser la question plutôt que d'improviser.
- Avant de commencer l'étape 1, proposer en quelques lignes la liste exacte des fichiers et modules prévus, et attendre mon accord.
