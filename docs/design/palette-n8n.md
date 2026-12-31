# Palette dark-n8n

Couleurs du thème sombre de n8n, relevées dans son code le 31 décembre 2026 :
`packages/frontend/@n8n/design-system/src/css/{_primitives,_tokens}.scss` (branche `master`).
Les valeurs sources sont en `oklch` ; les codes ci-dessous en sont la conversion.

À appliquer dans le sprint 4 (tâche 4.1.2). On reprend les couleurs, **pas** le logo, le nom ni les icônes de n8n.

## Surfaces et texte

| Rôle | Variable n8n | Code |
|---|---|---|
| Fond du canvas | `neutral-950` | `#171717` |
| Points de la grille | `neutral-700` | `#444444` |
| Panneaux, menu | `neutral-900` | `#262626` |
| Nœud | `neutral-850` | `#2b2b2b` |
| Surface discrète, désactivé | `neutral-800` | `#323232` |
| Nœud en exécution | `neutral-700` | `#444444` |
| Bordure | `white-alpha-150` | `#ffffff` à 15 % |
| Bordure forte | `white-alpha-200` | `#ffffff` à 20 % |
| Texte | `neutral-white` | `#ffffff` |
| Texte secondaire | `neutral-200` | `#e5e5e5` |
| Texte discret | `neutral-400` | `#bbbbbb` |
| Texte désactivé | `neutral-600` | `#737373` |

## Accent

| Rôle | Variable n8n | Code |
|---|---|---|
| Bouton principal | `pink-500` | `#ff91ac` |
| Survol | `pink-600` | `#e26d8c` |
| Appui | `pink-700` | `#c84b70` |
| Focus | `pink-400` | `#ffa7bb` |
| Accent secondaire | `orange-500` | `#ff6900` |

L'accent rose est la version actuelle de n8n. Les anciennes versions utilisaient un corail, encore très associé à la marque. Le choix se fera sur maquette en 4.1.1.

## États

| État | Fond | Bordure | Texte ou icône |
|---|---|---|---|
| Succès | `#032e15` | `#016630` | `#00c950`, clair `#7bf1a8` |
| Attention | `#733e0a` | `#894b00` | `#f0b100` |
| Échec | `#460809` | `#9f0712` | `#fb2c36`, clair `#ffa2a2` |
| Information | `#1c398e` | `#193cb8` | `#51a2ff` |
| En cours | — | `#ffffff` | `#f4d8ae` |
| En attente | — | `#8e51ff` | `#c4b4ff` |

## Application (sprint 4)

Les valeurs utilisées sont dans `src/styles/globals.css`. Les surfaces et les textes viennent des tableaux ci-dessus, la bordure est le blanc à 15 %. L'accent rose et l'état « en attente » violet sont écartés : pas de violet, pas de couleur principale claire, que des aplats.

| Rôle | Sombre | Clair |
|---|---|---|
| Bouton principal | `#c24e00` | `#b84a00` |
| Survol | `#a84300` | `#9c3f00` |
| Focus et sélection | `#d4651f` | `#b84a00` |
| Succès | `#7dab8a` | `#2f6b45` |
| Échec | `#df7f77` | `#a8322c` |
| Attention | `#cba45a` | `#7a560d` |
| En cours | `#8aabc8` | `#2f5f8a` |

L'orange principal est `#ff6900` assombri : le blanc n'y atteint que 2,9:1, contre 4,8:1 sur `#c24e00`. Les couleurs d'état ne servent que sur une icône, un point, un texte court ou le contour fin d'une étape, jamais en fond.
