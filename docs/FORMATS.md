# Formats de fichiers

Tous les entiers et flottants sont en **petit-boutiste**. Les flottants de la
sauvegarde sont des `f64` écrits bit à bit (relecture exacte) ; ceux de
l'historique, qui ne servent qu'à l'analyse, sont des `f32`.

Notations : `u8`, `u16`, `u32`, `u64`, `f32`, `f64` ; `str` = `u32` longueur
puis octets UTF-8 ; `opt_u32` / `opt_u64` = valeur, ou la valeur maximale du
type pour « absent » ; `genes` = `GENE_COUNT` × `f64` (8 traits exprimés, dans
l'ordre : taille, vitesse, vision, régime, température préférée, investissement
reproductif, agressivité, camouflage ; valeurs normalisées dans `[0, 1]`) ;
`dna` = `u32` nombre de bases `n`, puis `⌈n/4⌉` octets, 4 bases par octet (A = 0,
C = 1, G = 2, T = 3 ; la première base dans les 2 bits de poids faible).

## Dossier de run

| Fichier | Contenu |
|---|---|
| `state.kgs` | dernière sauvegarde complète (écrite de façon atomique) |
| `history.kgh` | historique, complété au fil du run |
| `export/` | exports CSV et Newick produits par `keegan export` |

## Sauvegarde (`state.kgs`, version 2)

```
"KGNSAVE\0"              8 octets
version                  u32 = 2
seed                     u64
tick                     u64   ticks déjà simulés
next_id                  u64   prochain identifiant de créature
rng                      4 × u64 (état de xoshiro256**)
compteurs                6 × u64 : naissances, morts de faim, de vieillesse,
                                   par prédation, par catastrophe, attaques
climate_tick             u64   tick du dernier calcul du climat
params                   str   SimParams en JSON
n                        u32   nombre d'hexagones
biomasse                 n × f64
capacité                 n × f64
gene_count               u32 = 8
créatures                u32 nombre, puis pour chacune :
    id u64, parent opt_u64, birth_tick u64, hex u32, energy f64,
    age u32, max_age u32, move_points f64, dna, species u32
espèces                  (voir « Registre des espèces »)
```

La planète et le climat ne sont pas stockés : ils sont régénérés depuis la graine,
les paramètres et `climate_tick`. Les traits et le phénotype sont recalculés en
transcrivant l'ADN. La version 1 (génome à 8 valeurs, avant l'ADN) n'est plus lue.

### Registre des espèces

```
espèces      u32 nombre, puis pour chacune (identifiants consécutifs depuis 0) :
    id u32, parent opt_u32, born_tick u64, extinct_tick opt_u64,
    centroid genes, population u32, peak_population u32
candidats    u32 nombre, puis : parent u32, streak u32, centroid genes
événements   u32 nombre, puis : kind u8 (0 fondation, 1 scission, 2 extinction),
             tick u64, species u32, parent u32 (u32::MAX si sans objet)
```

## Historique (`history.kgh`, version 1)

En-tête :

```
"KGNHIST\0"   8 octets
version       u32 = 1
seed          u64
params        str (JSON)
interval      u32   ticks entre deux échantillons
map_every     u32   une carte tous les `map_every` échantillons (0 = jamais)
bins          u32   classes des histogrammes
gene_count    u32 = 8
```

Puis une suite d'enregistrements `tag u8`, `longueur u32`, `contenu` :

| tag | contenu |
|---|---|
| 1 | échantillon |
| 2 | carte |
| 3 | `tick u64` puis registre des espèces (le dernier fait foi) |

Un enregistrement final tronqué est ignoré. Un tag inconnu est sauté. Quand un
échantillon ou une carte a un tick inférieur ou égal à des données déjà lues
(run repris depuis une sauvegarde plus ancienne), ces données sont remplacées.

Échantillon :

```
tick u64, population u32, herbivores u32, omnivores u32, carnivores u32,
biomass f32, biomass_capacity f32, mean_temperature f32, season f32,
global_offset f32, compteurs 6 × u64,
espèces u32 nombre, puis : species u32, count u32, mean_genes 8 × f32,
bins u32, puis 8 histogrammes de `bins` × u32
```

Carte : `tick u64`, `n u32`, densité `n × u16` (créatures par hexagone),
biomasse `n × u16` (fraction de `max_biomass`, × 65 535).

## Exports CSV (`keegan export`)

| Fichier | Une ligne par |
|---|---|
| `global.csv` | échantillon : effectifs, biomasse, climat, compteurs cumulés |
| `species_series.csv` | échantillon × espèce : effectif et gènes moyens |
| `trait_histograms.csv` | échantillon × gène : histogramme |
| `species_tree.csv` | espèce : parent, apparition, extinction, centroïde |
| `events.csv` | événement : fondation, scission, extinction |
| `tree.nwk` | arbre Newick, branches en ticks |

## Interface : API et messages binaires (`keegan-view`)

L'interface (application Tauri ou navigateur avec `keegan-serve`) passe par un
seul point d'entrée : `call(nom, arguments JSON) → octets`. La liste des appels
est en tête de `crates/keegan-view/src/api.rs`. Les réponses structurées sont du
JSON UTF-8 ; les données volumineuses sont binaires, petit-boutistes :

**Planète `KGP1`** (une fois par monde) : `"KGP1"`, génération `u32`, largeur
`u32`, hauteur `u32`, bouclage `u8`, biomasse maximale `f32`, puis par hexagone :
terrain `u8` (0 océan, 1 plaine, 2 montagne), biome `u8`, altitude `i16`
(× 1/32767).

**Image `KGF1`** (~30 par seconde) : précédée, dans la réponse de `frame`, d'un
numéro d'image `u64`. `"KGF1"`, génération `u32`, tick `u64`, effectifs
(population, herbivores, omnivores, carnivores, espèces vivantes : `u32`),
biomasse, capacité, température moyenne, facteur saisonnier, écart global
(`f32`), compteurs (naissances, morts de faim, de vieillesse, par prédation, par
catastrophe, attaques : `u64`), puis :

- `n_hex u32`, biomasse `u8 × n` (fraction de la biomasse maximale × 255),
  température `i8 × n` (°C) ;
- `n_espèces u32`, par espèce vivante : id `u32`, mère `u32` (`u32::MAX` sinon),
  effectif `u32`, gènes moyens `8 × u8` ;
- `n_individus u32`, par individu (21 octets) : hexagone `u32`, espèce `u32`,
  id `u32` (32 bits bas), gènes `8 × u8` (× 1/255), énergie `u8` (fraction de la
  réserve × 255).

**Carte d'historique `KGM1`** : `"KGM1"`, tick `u64`, `n u32`, densité `u16 × n`,
biomasse `u16 × n` (fraction × 65535).

Les décodeurs côté interface sont dans `app/src/backend/snapshot.ts`.
