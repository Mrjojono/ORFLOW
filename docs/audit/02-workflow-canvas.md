# 02 — Workflow Canvas

Fichiers : `src/components/canvas/{Canvas.tsx, nodes/BaseNode.tsx, edges/ConditionalEdge.tsx, NodePalette.tsx}`, `src/stores/pipelineStore.ts`, `src/lib/{autoLayout,autoLayoutAsync,layoutCache,validatePipeline}.ts`.

## Fonctionnement [Lu]
- Bibliothèque : `@xyflow/react` 12.10. Un seul type de nœud React (`pipelineNode` → `BaseNode`) et une seule arête (`conditional`).
- Le modèle est dans `pipelineStore` ; `Canvas.tsx` le convertit en nœuds React Flow (`pipelineNodesToFlow`, `pipelineEdgesToFlow`).
- Les statuts arrivent de `runStore` et sont réinjectés dans les nœuds (`Canvas.tsx:515-534`).
- Les positions sont enregistrées dans le JSON **et** dans `localStorage` (20 dispositions au maximum), la seconde étant prioritaire.

## Performance mesurée [Exécuté]

Composant `Canvas` réel, build de production, Chromium sans interface, rendu logiciel, fenêtre 1440×900. Deux passages sur machine disponible (les deux valeurs sont données). Un temps d'image normal est de 16,6 ms.

| Médiane par action | 50 nœuds | 100 | 250 | 500 |
|---|---:|---:|---:|---:|
| Ouverture | 145 / 157 ms | 205 / 250 | 411 / 442 | 846 / 844 |
| Disposition dagre | 50 / 37 ms | 75 / 89 | 179 / 206 | 604 / 624 |
| **Changement d'état d'un nœud** | 17 / 19 ms | 36 / 64 | **103 / 125** | **356 / 396** |
| **Déplacement d'un nœud** | 17 / 17 ms | 17 / 28 | **52 / 62** | **169 / 197** |
| Déplacement du canvas | 17 / 17 ms | 17 / 16 | 25 / 29 | 60 / 66 |
| Zoom | 17 / 17 ms | 17 / 22 | 25 / 30 | 62 / 67 |
| Éléments DOM | 1 540 | 2 898 | 7 008 | 13 915 |

Lecture : **fluide jusqu'à 100 nœuds environ, gênant à 250, inutilisable à 500** pendant une exécution (moins de 3 images par seconde à chaque changement d'état).

Limites : l'application réelle utilise WebKitGTK sous Linux, pas Chromium ; les valeurs absolues différeront. La tendance vient du code, pas du navigateur.

### Après le sprint 4 [Exécuté]

Même banc, même machine, juste avant et juste après l'itération 4.3 (médiane / 95e centile).

| Par action | 100 avant | 100 après | 250 avant | 250 après | 500 avant | 500 après |
|---|---:|---:|---:|---:|---:|---:|
| Ouverture | 190 ms | 133 | 395 | 252 | 1 324 | 400 |
| **Changement d'état d'un nœud** | 32 / 41 | 16 / 23 | 171 / 205 | 17 / 30 | **365 / 525** | **23 / 53** |
| **Déplacement d'un nœud** | 17 / 26 | 17 / 20 | 60 / 111 | 17 / 25 | **159 / 304** | **31 / 46** |
| Déplacement du canvas | 17 / 20 | 16 / 20 | 21 / 29 | 17 / 25 | 60 / 74 | 28 / 45 |
| Zoom | 17 / 20 | 17 / 20 | 35 / 51 | 17 / 28 | 60 / 78 | 36 / 64 |
| Éléments DOM | 3 287 | 1 697 | 7 887 | 3 867 | 15 617 | 7 605 |

Dans l'application réelle (WebKitGTK, sans carte graphique), 300 étapes qui s'exécutent laissent 16 ms par image, et de 35 à 71 ms selon les passages avec le panneau de sortie ouvert. Le plus coûteux y était l'icône qui tourne à côté de chaque étape en cours : elle est maintenant fixe.

## Problèmes

### C1 — Coût d'un changement d'état proportionnel à tout le graphe (élevée) [Exécuté] — corrigé au sprint 4
Un seul nœud change, mais `setNodes` parcourt tous les nœuds, `Canvas` entier se rend de nouveau (il s'abonne à `runState`, l. 395) et React Flow réconcilie l'ensemble.
→ Que chaque `BaseNode` s'abonne à son propre statut (`useRunStore(s => s.runState?.node_results[id])`), sans toucher au tableau de nœuds. Regrouper les deltas par image.

### C2 — Pas de rendu limité à la zone visible (élevée) [Lu] — corrigé au sprint 4
`onlyRenderVisibleElements` n'est pas activé ; les 500 nœuds restent dans le DOM. → L'activer au-delà d'un seuil, et prévoir une version simplifiée des nœuds à faible zoom.

### C3 — Recalcul complet des arêtes (moyenne) [Lu] — corrigé au sprint 4
`computeRouteOffsets` compare chaque arête à chaque nœud et repart de zéro à chaque changement de structure. `buildChildParentMap` fait un `find` par enfant. → Index par position, recalcul limité aux arêtes touchées.

### C4 — Connexions non typées (élevée pour la cible) [Lu]
Une entrée et une sortie implicites ; rien n'empêche de relier deux nœuds incompatibles. Conditions limitées à `success`, `failure`, `always` ou rien. → Ports déclarés dans le registre de nœuds (A1) et contrôle par `isValidConnection`.

### C10 — La fenêtre se redessine sans arrêt (moyenne) [Exécuté, trouvé au sprint 3] — corrigé au sprint 4
Les pointillés animés des liens font redessiner le canvas même au repos. Sans carte graphique, une commande interne qui prend 0,01 s sans workflow ouvert en prend de 0,05 à plus de 12 avec le canvas affiché, et environ 0,1 une fois les animations coupées.
→ Animer seulement les étapes en cours (4.3.4).

### C5 — L'arête par défaut ignore l'échec (critique, voir M2) [Exécuté] — corrigé au sprint 2
Une arête tracée à la main n'a pas de condition et se déclenche même si l'étape précédente échoue.

### C6 — Enfants fantômes (moyenne) [Exécuté] — corrigé au sprint 1
Supprimer un nœud enfant laisse son identifiant dans `children` du groupe ; la validation ne signale rien (0 erreur). → Nettoyer dans `removeNode`, et le signaler dans `validatePipeline`.

### C7 — Édition limitée (moyenne) [Lu] — copie et suppression groupées au sprint 4
Copier-coller d'un seul nœud, suppression multiple annulée nœud par nœud, pas de groupes visuels, pas d'exécution partielle.

### C8 — Les statuts disparaissent après une modification (moyenne) [Lu] — corrigé au sprint 4
Modifier la structure reconstruit les nœuds sans statut (l. 504-507), et l'effet qui les restaure ne dépend pas de la structure. Réglé par C1.

### C9 — Undo par copies complètes (faible) [Lu]
30 copies du pipeline. Borné, donc acceptable à court terme. Le vrai problème de l'undo est D2.

## Conclusion
**IMPROVE, pas de réécriture.** React Flow convient. C1 et C2 sont des changements localisés, à refaire mesurer avec le même banc. Objectif proposé : 250 nœuds fluides en exécution, 500 utilisables (moins de 50 ms par changement d'état).
