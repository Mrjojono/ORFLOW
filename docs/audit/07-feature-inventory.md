# 07 — Inventaire des fonctionnalités

« Annoncé » : README ou CHANGELOG. L'état vient du code ou de l'exécution, pas de la documentation.

## Workflow Studio

| Fonction | Annoncé | État | Remarque |
|---|:-:|---|---|
| Canvas, zoom, déplacement, minimap | ✓ | **Fonctionnelle** | Lent à partir de 250 nœuds (C1) |
| Ajout, suppression, configuration de nœuds | ✓ | **Fonctionnelle** | C6 et D11 corrigés au sprint 1 |
| Sélection multiple, copier-coller | ✓ | Partielle | Copie d'un seul nœud |
| Annuler, rétablir | ✓ | **Fonctionnelle** | D2 corrigé au sprint 1 |
| Disposition automatique | ✓ | **Fonctionnelle** | |
| Validation avant exécution | ✓ | **Fonctionnelle** | U2 corrigé au sprint 3 |
| Sauvegarde | ✓ | **Fonctionnelle** | D1, D4, D7 corrigés au sprint 1 |
| Modèles de départ | ✓ (5) | **Fonctionnelle** | 8 présents |
| Import, export JSON | — | Partielle | Import sans validation complète, écrase sans prévenir |
| Génération de pipeline par IA | — | À vérifier | Non lancée, demande un appel Claude |
| Connexions typées | — | Absente | |
| Exécution partielle | — | **Fonctionnelle** | Une étape, jusqu'à une étape ou à partir d'elle, avec les derniers résultats ; données d'essai (7.3) |
| Revue des changements non sauvegardés | ✓ | **Fonctionnelle** | `pipelineDiff.ts`, ouverte depuis la barre du haut ; non testée à l'écran |
| Historique des versions | — | Absente | Git reste le seul recours |

## Types de nœuds

| Nœud du cahier des charges | Existant | État |
|---|---|---|
| AI Agent | `ai-task` | Fonctionnelle avec le CLI Claude seulement ; non testée avec le vrai CLI |
| Shell | `shell` | **Fonctionnelle**, S2 corrigé au sprint 3 |
| Git | `git` | Fonctionnelle : opérations explicites avec aperçu et confirmation (7.2) |
| Parallel | `parallel` | **Fonctionnelle**, M1 corrigé au sprint 2 |
| Loop | `loop` | **Fonctionnelle** : liste ou « tant que », limite, tours simultanés (sprint 7) |
| Approval | `approval-gate` | **Fonctionnelle** : message, commentaire et délai (sprint 7) |
| Sub-workflow | `sub-pipeline` | **Fonctionnelle**, avec entrées et sorties (sprint 7) |
| Condition | `condition`, et conditions sur les liens | **Fonctionnelle** : plusieurs branches et règles (sprint 7) |
| Fusion | `merge` | **Fonctionnelle** (sprint 7) |
| LLM, HTTP Request | `llm`, `http` | Fonctionnelle (7.2) ; l'API Claude réelle n'a pas été essayée |
| Trigger | `trigger` | **Fonctionnelle** : manuel, à heure fixe, à intervalle, sur changement de fichier (7.3), tant que l'app est ouverte |
| Webhook entrant | — | Absente |
| — | `comment` | Fonctionnelle |

## Exécution et supervision

| Fonction | Annoncé | État | Remarque |
|---|:-:|---|---|
| Exécution avec états en direct | ✓ | **Fonctionnelle** | M1 à M3 corrigés au sprint 2 |
| Logs en direct | ✓ | **Fonctionnelle** | 2 000 lignes par nœud |
| Annulation « à tout moment » | ✓ | **Fonctionnelle** | M4 et M6 corrigés au sprint 2 ; Windows non essayé |
| Reprise après échec | ✓ | **Fonctionnelle** | M7 corrigé au sprint 2 ; aussi après une fermeture |
| Nouvel essai, délai par nœud | ✓ | **Fonctionnelle** | Attente annulable depuis le sprint 2 |
| Cache des résultats | ✓ | **Fonctionnelle** | Propre à chaque projet : son chemin fait partie de la clé (D5) |
| Coûts et budget | ✓ | **Fonctionnelle** | M8 corrigé au sprint 2 ; par projet, workflow et modèle (8.2) |
| Tokens | `llm`, `ai-task` | Fonctionnelle : par étape, dans l'historique (7.2) | |
| Historique | `core/src/db.rs` (`search_runs`), `components/pages/HistoryPage.tsx`, `RunPanel.tsx` | Fonctionnelle (sprints 6 et 8.2) | Recherche, filtres et pages sur tout l'historique ; rapport, nettoyage réglable |
| Chronologie et fichiers modifiés | `lib/runDetails.ts`, `core/src/watch.rs` | Fonctionnelle (8.2) | Inclut ce que d'autres programmes ont changé pendant l'exécution ; inconnu pour une exécution interrompue ou un très grand projet |
| Comparaison de deux exécutions | `components/modals/CompareRuns.tsx` | Fonctionnelle (8.2) | Même workflow seulement |
| Alertes de budget mensuel | `lib/budgets.ts`, `stores/budgetStore.ts` | Fonctionnelle (8.2) | À 80 % et 100 % ; avertit sans arrêter |
| Pause | — | **Fonctionnelle** | L'étape en cours se termine, les suivantes attendent (7.3) |
| Plusieurs exécutions | — | **Fonctionnelle** | M10 corrigé au sprint 6 : file d'attente, limite réglable, plusieurs projets |
| Tableau de suivi des agents | `components/pages/Monitor.tsx`, `AgentPanel.tsx`, `core/src/work.rs` | Fonctionnelle (sprint 8.1) | Activité, outils, tokens lus en direct ; coût connu à la fin seulement |

## Projets, agents, intégrations, plateforme

| Fonction | Annoncé | État | Remarque |
|---|:-:|---|---|
| Changement de projet | ✓ | **Fonctionnelle** | D3 corrigé au sprint 1 |
| Bibliothèque et éditeur d'agents | ✓ | Partielle | Plantage sur accents (M3) corrigé au sprint 2 |
| Surveillance des fichiers | ✓ | **Fonctionnelle** | Conflits gérés depuis le sprint 1 (D9) |
| Variables secrètes dans le trousseau | ✓ | **Fonctionnelle** | S1 corrigé au sprint 3 ; réglées dans la page du projet (9.1) |
| Journal d'erreurs dans l'application | ✓ | **Fonctionnelle** | U1 corrigé au sprint 2 |
| Thème clair | ✓ en 0.2.0, retiré en 0.2.2 | Absente | CSS resté dans le code |
| Mise à jour automatique | ✓ | **Fonctionnelle** sous Linux | `src-tauri/src/updates.rs` (11.2), essayée avec l'AppImage ; installation du deb simulée ; Windows et macOS non essayés |
| Notifications | ✓ | À vérifier | Code présent, non testé |
| Mode simple / avancé | — | Partielle | Le compteur de réussites n'est jamais incrémenté |
| Page de projet, instructions et documents pour les agents | — | **Fonctionnelle** | `core/src/brief.rs`, `components/pages/Projects.tsx`, `ProjectOverview.tsx`, `panels/ProjectContext.tsx` (9.1) |
| Tâches, retours et activité par projet | — | **Fonctionnelle** | `core/src/tasks.rs`, `stores/taskStore.ts`, `components/pages/Tasks.tsx`, `TaskPanel.tsx`, `FeedbackPage.tsx`, `ActivityList.tsx` (9.2). Gardés sur l'ordinateur, pas partagés avec le projet |
| Interface commune des agents | `core/src/runtimes/` | Fonctionnelle (10.1) : un seul agent réel, Claude Code ; l'interface est validée par un agent fictif dans les tests | |
| Autres fournisseurs de modèles | `core/src/providers/` | Fonctionnelle (10.1) : Ollama, LM Studio, Mistral, OpenAI, OpenRouter ou tout service compatible, pour l'étape LLM ; essayée avec un faux service | |
| Essais de bout en bout | `e2e/` | **Fonctionnels** (11.1) : 19 parcours dans l'app réelle et 4 mesures, sous Linux, avec un faux Claude | |
| GitHub, webhooks entrants, n8n, MCP | — | Absente : proposé après la 1.0. L'étape HTTP Request peut déjà appeler leurs API | |
| Extension Claude Code, serveur MCP | plan seulement | Absente | `docs/plans/2026-02-27…` |
| Windows, macOS | ✓ | À vérifier | Compilés par la CI amont ; `bash` requis sous Windows |

## Écarts de documentation
- Le README annonce 6 types de nœuds ; il y en a 8.
- Le fichier d'agent généré est annoncé `{name}.md` ; il s'appelle `_pipeline--{name}.md`.
- Le CHANGELOG décrit la version 0.2.2, le code et le seul tag sont en `0.2.0-beta.1`.
- Les liens de téléchargement visent `v0.2.0`, dont le tag n'existe pas dans le dépôt cloné.
