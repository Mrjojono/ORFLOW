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
