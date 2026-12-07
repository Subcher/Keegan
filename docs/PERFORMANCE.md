# Performance

Mesures du 7 décembre 2026, conteneur Linux x86-64 (processeur virtuel partagé),
compilation `--release`. Les chiffres comptent surtout les uns par rapport aux
autres : une machine de bureau récente sera en général plus rapide.

## Simulation (cœur)

| Scénario | Carte | Individus | Ticks/s | Coût par individu et par tick |
|---|---|---|---|---|
| Défaut (graine 4) | 128×80 | ~650 | ~1 500 | ~1 µs |
| Herbivores seuls, végétation ×5 | 256×160 | ~6 700 | ~105 | ~1,4 µs |
| Herbivores seuls, végétation ×7,5 | 400×250 | ~24 000 | ~19 | ~2,2 µs |

L'effectif n'est pas fixé par le plafond (`max_population`) mais par la
végétation : pour atteindre des dizaines de milliers d'individus, il faut une
grande carte et une végétation plus productive (préréglage « Grande planète », ou
`plants.max_biomass` et `plants.growth_rate` plus élevés).

Avec des dizaines de milliers d'individus la simulation reste utilisable (une
vingtaine de ticks par seconde), mais ce n'est plus du temps réel confortable.

### Profil

Profil `perf` du scénario à 6 700 individus :

| Part | Fonction |
|---|---|
| ~62 % | boucle d'action (`act_all`, perception comprise, en ligne dans `step`) |
| ~10 % | `step_toward` (choix du pas vers une cible) |
| ~9 % | énumération du disque de vision |
| ~7 % | décision (`RuleBased::decide`) |
| ~4 % | tri du disque de vision par distance |

Dans la boucle d'action, une seule instruction concentre plus d'un quart du
temps : la première lecture des données d'un **voisin perçu** (`creatures[s]`),
c'est-à-dire un défaut de cache. Les individus sont rangés dans l'ordre des
naissances ; deux voisins sur la carte sont donc loin l'un de l'autre en mémoire,
et chaque `Creature` occupe 224 octets.

### Optimisation appliquée

- **Disques de vision pré-triés** : l'ordre de `HexGrid::disk` ne dépend que des
  décalages axiaux, donc l'ordre trié par distance est le même pour tous les
  centres. Il est calculé une fois par rayon (`sorted_disk_offsets`) au lieu
  d'être retrié pour chaque individu à chaque tick. Résultat **identique** (hash
  de référence inchangé, test d'équivalence), **~16 %** plus rapide.

### Essayé, non appliqué

| Essai | Gain mesuré | Pourquoi ce n'est pas appliqué |
|---|---|---|
| Trier les individus par hexagone à chaque recensement (tous les 100 ticks) | ~6 % | gain faible ; change l'ordre d'action |
| Trier les individus par hexagone à chaque tick | +18 % (6 700 ind.), **+47 %** (24 000 ind.) | les individus agiraient toujours du nord-ouest au sud-est : biais spatial systématique (qui mange en premier). C'est une règle du modèle de vie : à décider explicitement |
| Structure de tableaux (un tableau par champ) | non mesuré | le coût vient de l'accès dispersé aux voisins, pas de la largeur des structures : un tableau par champ ne rapproche pas deux voisins en mémoire. Le gain viendrait du tri spatial ci-dessus |

**Piste recommandée** si l'objectif « dizaines de milliers en temps réel » devient
prioritaire : trier spatialement à chaque tick **et** tirer l'ordre d'action au
hasard par blocs (ou alterner le sens du parcours) pour supprimer le biais. Le
hash de référence changera ; le calibrage doit être revérifié.

## Rendu (interface)

Mesures dans Chromium (préparation JavaScript seule, sans le GPU) :

| Étape | Taille | Temps |
|---|---|---|
| Préparation des individus (`drawCreatures`, à chaque image) | 6 000 individus | ~3,3 ms |
| Mise à jour de la carte (`setFrame`, ~30 fois/s) | 256×160 = 41 000 hexagones | ~3,5 ms |

- Un individu = 13 à 17 instances (corps, tête, museau, 4 pattes, 2 yeux, crocs et
  cornes éventuels) réparties dans 7 `InstancedMesh` : 7 appels de dessin pour
  tous les individus, quel que soit leur nombre. Les matrices sont écrites
  directement dans les tampons, sans objet intermédiaire (7,4 → 3,3 ms).
- Tuiles : un seul `InstancedMesh` ; arbres : un par type de forêt.
- Instantané envoyé à l'interface : 21 octets par individu et 2 par hexagone,
  soit ~125 Ko pour 5 000 individus sur 128×80, ~3,8 Mo/s à 30 images/s.

Le coût GPU n'a pas pu être mesuré ici (rendu logiciel dans le conteneur, quelques
images par seconde quel que soit le contenu). Le critère « 5 000 individus
fluides » est tenu côté processeur (moins de 4 ms par image) ; il reste à le
confirmer sur une machine avec carte graphique, où le nombre d'appels de dessin
(une dizaine) ne devrait pas poser de problème.
