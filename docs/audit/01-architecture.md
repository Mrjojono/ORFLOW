# 01 — Architecture existante

Audit en lecture seule du commit `112728a` (tag `v0.2.0-beta.1`). Aucun fichier suivi n'a été modifié.

## Conventions communes aux huit rapports

| Étiquette | Signification |
|---|---|
| **[Exécuté]** | Comportement observé en exécutant le vrai code dans une copie jetable |
| **[Lu]** | Établi par lecture du code, non exécuté |
| **[Hypothèse]** | Plausible, à confirmer |

Criticité : **critique** (perte de données, résultat faux présenté comme bon, faille directe), **élevée**, **moyenne**, **faible**.
Chaque constat porte un identifiant (`M` moteur, `D` données, `S` sécurité, `C` canvas, `U` UX, `A` architecture), repris dans [09-sprint-plan.md](09-sprint-plan.md).

## Vue d'ensemble

```mermaid
flowchart TB
  subgraph Webview["Webview — React 19 / TypeScript"]
    UI["Canvas · panneaux · barres · modales"]
    ST["7 stores Zustand<br/>pipeline, run, agent, project, settings, ui, errorLog"]
    IPC["src/lib/tauri.ts<br/>façade unique des commandes"]
    UI <--> ST
    ST --> IPC
  end
  subgraph Rust["Backend — Rust / Tokio / Tauri 2"]
    LIB["lib.rs : ~38 commandes"]
    EX["executor.rs<br/>moteur, processus, résultats"]
    PE["pipeline_engine.rs<br/>fichiers pipelines"]
    AM["agent_manager.rs"]
    PM["project_manager.rs"]
    DB["db.rs"]
    SEC["secrets.rs"]
    GW["git_watcher.rs"]
    LIB --> EX & PE & AM & PM & SEC & GW
    EX --> DB & SEC & PE
  end
  IPC -- "invoke" --> LIB
  EX -- "run-update, run-update-delta,<br/>node-log(-batch), approval-requested" --> ST
  GW -- "file-changed" --> ST
  PE --> F1[(".claude/pipelines/*.pipeline.json")]
  AM --> F2[(".claude/agents/*.md")]
  DB --> F3[("agentflow.db : runs, run_steps")]
  EX --> P1["claude CLI"]
  EX --> P2["bash -c"]
```

**À retenir :** les workflows sont des fichiers JSON dans le projet de l'utilisateur ; SQLite ne contient que l'historique d'exécution.

## Inventaire des modules

### Backend (`src-tauri/src/`, 6 194 lignes)

| Module | Lignes | Responsabilité | Décision |
|---|---:|---|---|
| `executor.rs` | 3 861 | Moteur, lancement de processus, analyse des sorties, commandes IPC, tests | **REFACTOR** |
| `db.rs` | 764 | Schéma, historique, coûts, cache | **REFACTOR** |
| `pipeline_engine.rs` | 562 | Lecture/écriture des pipelines, génération Markdown et IA | IMPROVE |
| `settings.rs` | 225 | Réglages, détection du CLI | IMPROVE |
| `project_manager.rs` | 170 | Projets récents, initialisation | IMPROVE |
| `agent_manager.rs` | 164 | CRUD des fichiers d'agents | IMPROVE |
| `error_log.rs` | 152 | Lecture du journal | IMPROVE (cassé sous Linux, U1) |
| `lib.rs` | 100 | Enregistrement des commandes et plugins | KEEP |
| `secrets.rs` | 95 | Trousseau système | **REPLACE** (S1) |
| `git_watcher.rs` | 95 | Surveillance de `.claude/` | KEEP |

### Frontend (`src/`, environ 11 500 lignes avec les tests)

| Zone | Contenu | Décision |
|---|---|---|
| `components/canvas/` | `Canvas.tsx` (939 l.), `BaseNode`, `ConditionalEdge`, palette | IMPROVE |
| `components/panels/` | 10 panneaux exclusifs dans un tiroir droit | REFACTOR (navigation) |
| `components/topbar`, `bottombar` | Actions, choix du pipeline et du projet | REPLACE par une vraie navigation |
| `components/modals/` | Assistant, entrées, modèles, génération IA | KEEP |
| `stores/pipelineStore.ts` (529 l.) | Pipeline courant, undo, sauvegarde | **REFACTOR** (D1–D3) |
| `stores/runStore.ts` | État d'exécution, logs, approbation | IMPROVE |
| `lib/validatePipeline.ts` | Validation, 49 tests | KEEP |
| `lib/autoLayout*.ts` | dagre, dans un worker au-delà de 50 nœuds | KEEP |

## Problèmes d'architecture

### A1 — Types de nœuds codés en dur (élevée) [Lu]
Ajouter un type oblige à modifier au moins six endroits : `match` de `execute_node` (`executor.rs:890-998`), cas particuliers de `run_pipeline_loop` (`parallel` l. 1461, `loop` l. 1508, `sub-pipeline` l. 1970), `types/pipeline.ts`, `BaseNode.tsx`, `Canvas.tsx` (`MINIMAP_NODE_COLORS`) et `NodeConfig.tsx`.
De plus, un type inconnu renvoie **Success sans rien faire** (`executor.rs:998`) : une faute de frappe passe inaperçue.
→ Un registre de nœuds : manifeste (type, schéma de configuration, ports, icône) et trait Rust `NodeExecutor`. Type inconnu = erreur.

### A2 — Fonction centrale de 1 550 lignes (élevée) [Lu]
`run_pipeline_loop` (`executor.rs:1191-2742`) mélange ordonnancement, groupes, boucles, sous-pipelines, cache, budget, persistance et événements. La logique est dupliquée entre la boucle principale et la ré-exécution, et entre `start_run` et `resume_run`. Les bogues M1, M7 et M8 viennent de cette structure.
→ Séparer planificateur, exécuteurs, gestion de processus, journal d'événements.

### A3 — Moteur lié à Tauri (moyenne) [Lu]
Le moteur reçoit directement un `AppHandle` ; il n'est pas testable sans simuler Tauri. Le document `docs/plans/2026-02-27-claude-code-plugin.md` prévoyait déjà d'extraire un crate `agent-flow-core` : l'idée est bonne et reste à faire.

### A4 — Aucun test de la boucle d'exécution (élevée) [Lu]
Les tests Rust couvrent des fonctions pures. Aucun n'exécute un workflow, ce qui explique que M1 ait échappé à l'auteur. La CI ne lance pas Vitest (`ci.yml` : `tsc`, `cargo check`, `clippy`, `cargo test`).

### A5 — Liens restants vers le projet amont (élevée pour un fork) [Lu]
Mise à jour automatique (`tauri.conf.json:31-34`), workflow de publication (`release.yml:91`), et signalement de bogue vers un troisième dépôt, `anthropics/agent-flow` (`errorReporter.ts:41`). Voir S4 et S8.

## Points forts
- Façade IPC unique (`src/lib/tauri.ts`), stores séparés par domaine.
- Pipelines lisibles et versionnables avec Git.
- TypeScript compile sans erreur, 64 tests frontend et toute la suite Rust d'origine passent [Exécuté].
- Mises à jour incrémentales et logs groupés entre Rust et l'interface.
