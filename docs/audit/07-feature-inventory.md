# 07 — Inventaire des fonctionnalités

« Annoncé » : README ou CHANGELOG. L'état vient du code ou de l'exécution, pas de la documentation.

## Workflow Studio

| Fonction | Annoncé | État | Remarque |
|---|:-:|---|---|
| Canvas, zoom, déplacement, minimap | ✓ | **Fonctionnelle** | Lent à partir de 250 nœuds (C1) |
| Ajout, suppression, configuration de nœuds | ✓ | **Fonctionnelle** | Référence fantôme après suppression (C6) |
| Sélection multiple, copier-coller | ✓ | Partielle | Copie d'un seul nœud |
| Annuler, rétablir | ✓ | Partielle | **Peut écraser un autre pipeline** (D2) |
| Disposition automatique | ✓ | **Fonctionnelle** | |
| Validation avant exécution | ✓ | Partielle | Contournée par Ctrl+R (U2) |
| Sauvegarde | ✓ | Partielle | **Perte avec les noms accentués** (D1) |
| Modèles de départ | ✓ (5) | **Fonctionnelle** | 8 présents |
| Import, export JSON | — | Partielle | Import sans validation complète, écrase sans prévenir |
| Génération de pipeline par IA | — | À vérifier | Non lancée, demande un appel Claude |
| Connexions typées | — | Absente | |
| Exécution partielle | — | Absente | |
| Revue des changements non sauvegardés | ✓ | **Fonctionnelle** | `pipelineDiff.ts`, ouverte depuis la barre du haut ; non testée à l'écran |
| Historique des versions | — | Absente | Git reste le seul recours |

## Types de nœuds

| Nœud du cahier des charges | Existant | État |
|---|---|---|
| AI Agent | `ai-task` | Fonctionnelle avec le CLI Claude seulement ; non testée avec le vrai CLI |
| Shell | `shell` | Fonctionnelle, dangereuse (S2) |
| Git | `git` | Partielle : simple alias de Shell |
| Parallel | `parallel` | **Incorrecte** : double exécution (M1) |
| Loop | `loop` | **Incorrecte** : exécution supplémentaire (M1) |
| Approval | `approval-gate` | Partielle (M4, M5) |
| Sub-workflow | `sub-pipeline` | Partielle : coût doublé (M8), secrets absents |
| Condition | conditions sur arêtes | Partielle : succès ou échec, pas d'expression |
| LLM, HTTP Request, Webhook, Trigger | — | Absente |
| — | `comment` | Fonctionnelle |

## Exécution et supervision

| Fonction | Annoncé | État | Remarque |
|---|:-:|---|---|
| Exécution avec états en direct | ✓ | Partielle | Voir M1–M3 |
| Logs en direct | ✓ | **Fonctionnelle** | 2 000 lignes par nœud |
| Annulation « à tout moment » | ✓ | Partielle | Pas pendant une approbation ; processus restants |
| Reprise après échec | ✓ | Partielle | **Données perdues** (M7) |
| Nouvel essai, délai par nœud | ✓ | **Fonctionnelle** | Attente non annulable |
| Cache des résultats | ✓ | Partielle | Partagé entre projets (D5) |
| Coûts et budget | ✓ | Partielle | Doublés avec sous-pipelines (M8) |
| Tokens | — | Absente | |
| Historique | ✓ | Partielle | Durées d'étapes nulles, 50 entrées |
| Pause | — | Absente | |
| Plusieurs exécutions | — | Absente | Une dans toute l'application (M10) |
| Tableau de suivi des agents | — | Absente | Un panneau de logs seulement |

## Projets, agents, intégrations, plateforme

| Fonction | Annoncé | État | Remarque |
|---|:-:|---|---|
| Changement de projet | ✓ | Partielle | **Sauvegarde dans le mauvais projet** (D3) |
| Bibliothèque et éditeur d'agents | ✓ | Partielle | Peut planter sur une description accentuée (M3) |
| Surveillance des fichiers | ✓ | **Fonctionnelle** | Sans gestion de conflit (D9) |
| Variables secrètes dans le trousseau | ✓ | **Non fonctionnelle** | S1 |
| Journal d'erreurs dans l'application | ✓ | **Non fonctionnelle sous Linux** | U1 |
| Thème clair | ✓ en 0.2.0, retiré en 0.2.2 | Absente | CSS resté dans le code |
| Mise à jour automatique | ✓ | À vérifier | Pointe vers l'amont (S4) |
| Notifications | ✓ | À vérifier | Code présent, non testé |
| Mode simple / avancé | — | Partielle | Le compteur de réussites n'est jamais incrémenté |
| Tâches, retours, documents par projet | — | Absente | Project Hub entier à créer |
| Autres fournisseurs IA, GitHub, HTTP, webhooks, n8n | — | Absente | |
| Extension Claude Code, serveur MCP | plan seulement | Absente | `docs/plans/2026-02-27…` |
| Windows, macOS | ✓ | À vérifier | Compilés par la CI amont ; `bash` requis sous Windows |

## Écarts de documentation
- Le README annonce 6 types de nœuds ; il y en a 8.
- Le fichier d'agent généré est annoncé `{name}.md` ; il s'appelle `_pipeline--{name}.md`.
- Le CHANGELOG décrit la version 0.2.2, le code et le seul tag sont en `0.2.0-beta.1`.
- Les liens de téléchargement visent `v0.2.0`, dont le tag n'existe pas dans le dépôt cloné.
