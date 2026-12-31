# 04 — Persistance et données

Fichiers : `src-tauri/src/{db.rs, pipeline_engine.rs, project_manager.rs, settings.rs}`, `src/stores/{pipelineStore,projectStore}.ts`, `src/lib/layoutCache.ts`.

## Où sont les données

| Donnée | Emplacement | Partagée par Git |
|---|---|---|
| Pipelines (nœuds, arêtes, variables) | `<projet>/.claude/pipelines/*.pipeline.json` | oui |
| Agents | `<projet>/.claude/agents/*.md` (générés : `_pipeline--*.md`) | oui |
| Exécutions et étapes | `agentflow.db` (dossier de l'application) | non |
| Projets récents, réglages | `recent_projects.json`, `settings.json` | non |
| Dispositions, mode, astuces vues | `localStorage` | non |
| Logs complets | **nulle part** (100 Ko par étape au maximum) | — |

## Schéma actuel (`db.rs:130-208`)

```mermaid
erDiagram
  runs ||--o{ run_steps : contient
  runs {
    TEXT id PK
    TEXT pipeline_name
    TEXT started_at
    TEXT finished_at
    TEXT status
    TEXT trigger_input
    TEXT resumed_from
    TEXT failed_node_id
    TEXT pipeline_hash
  }
  run_steps {
    INTEGER id PK
    TEXT run_id FK
    TEXT node_id
    TEXT node_name
    TEXT started_at
    TEXT finished_at
    TEXT status
    INTEGER exit_code
    TEXT log_output
    INTEGER attempt
    REAL cost_usd
    TEXT model
    TEXT approval_state
    TEXT instructions_hash
    INTEGER iteration_index
    TEXT loop_parent_id
  }
```

Index : `run_id`, `(instructions_hash, status)`, `cost_usd` (partiel), `started_at`, `pipeline_name`, `status`. Mode WAL activé.
Aucune relation en base entre workflows et nœuds : tout est dans le JSON.

## Problèmes

### D1 — Modifier un pipeline au nom accentué fait perdre les modifications (critique) [Exécuté + Lu]
1. JavaScript calcule le nom de fichier en ASCII (`pipelineStore.ts:144`) ; Rust garde les accents (`Déploiement-été.pipeline.json` observé).
2. Les deux noms diffèrent toujours, donc chaque sauvegarde passe par `renamePipeline`, à laquelle seuls le chemin et le nom sont transmis.
3. Côté Rust, le renommage relit **l'ancien contenu sur le disque** (`pipeline_engine.rs:266-289`).
4. L'interface affiche « sauvegardé ».

Même perte lors d'un vrai renommage accompagné d'autres modifications. **C'est le premier bogue qu'un utilisateur francophone rencontrera.**
→ Identifiant stable par pipeline ; sauvegarder d'abord le contenu, puis renommer.

### D2 — Annuler (Ctrl+Z) peut écraser un autre pipeline (critique) [Exécuté]
Ouvrir B après A ne vide pas l'historique d'annulation. Ctrl+Z affiche alors le contenu de A sous le chemin de B. La sauvegarde appelle `rename B → A` : selon le code Rust [Lu], le fichier de B prend le nom de A, écrase A, et B disparaît.
→ Un historique par document, vidé à l'ouverture.

### D3 — Après un changement de projet, on sauvegarde dans le mauvais projet (critique) [Exécuté]
`openProject` ne ferme pas le pipeline ouvert. Après passage de A à B, la sauvegarde écrit le pipeline de A dans B. « Exécuter » le lancerait aussi dans le dossier de B [Lu].
→ Fermer le pipeline au changement, avec confirmation s'il est modifié. Bloquer le changement pendant une exécution.

### D4 — Deux noms différents, un seul fichier (élevée) [Exécuté]
« a b » et « a.b » donnent le même fichier ; le second écrase le premier sans prévenir. L'import écrase de la même façon un pipeline existant (`PipelineSelector.tsx:262-269`) [Lu].

### D5 — Aucune notion de projet en base (élevée) [Lu]
`runs` n'a pas de colonne projet. Historique, coûts et statistiques sont mélangés. Le **cache** aussi : un résultat du projet A peut être réutilisé dans le projet B si les instructions sont identiques (`find_cached_step`).

### D6 — Pas de migrations versionnées (élevée) [Lu]
`CREATE IF NOT EXISTS` et `ALTER TABLE` dont les erreurs sont ignorées. Pas de numéro de version, ni de sauvegarde avant migration. Impossible de faire évoluer le schéma sans risque.

### D7 — Écritures fragiles (moyenne) [Lu]
`fs::write` direct : un arrêt au mauvais moment laisse un fichier tronqué. Les écritures SQLite sont lancées sans attendre et leurs erreurs ignorées. → Fichier temporaire puis renommage atomique ; erreurs remontées.

### D8 — Historique pauvre (moyenne) [Lu]
- Durée des étapes toujours nulle en base : début et fin reçoivent l'heure d'insertion (`db.rs:409`).
- Le contenu du pipeline exécuté n'est pas conservé, seulement son empreinte.
- 50 exécutions affichées, sans pagination, ni purge, ni export.
- Pas de nombre de tokens.

### D9 — Modification externe d'un pipeline ouvert (moyenne) [Lu]
Après un `git pull`, la liste est rafraîchie mais pas le pipeline ouvert : la prochaine sauvegarde écrase la version récupérée.

### D10 — « Annuler » n'annule pas (critique) [Lu, trouvé au sprint 1]
Le greffon de dialogue de Tauri remplace `window.confirm` par une fonction asynchrone. Son résultat, une promesse, est toujours « vrai » : supprimer un workflow, vider les journaux ou abandonner des modifications se faisait quelle que soit la réponse.
→ Boîte de dialogue de l'application (`useUIStore.ask`). Ne plus jamais utiliser `confirm()`.

### D11 — Texte affiché mais pas enregistré (critique) [Exécuté, trouvé au sprint 1]
Les panneaux gardaient un brouillon jusqu'au clic sur « Apply Changes ». Ctrl+S, l'exécution, un clic sur un autre nœud ou la fermeture du panneau l'ignoraient ou le perdaient.
→ `useDraft` : le brouillon est appliqué avant toute action.

### État après le sprint 2
Corrigés : **D1, D2, D3, D4, D9, D10, D11**, et D7 pour les fichiers. D8 en partie : durées réelles, workflow exécuté et projet conservés en base. Restent D5, D6, la suite de D8 (pagination, purge, export, tokens) et la partie SQLite de D7 (sprint 6).

### État après l'itération 6.1
- **D5 corrigé** : chaque exécution appartient à un projet ; historique et coûts sont séparés. Le cache l'était déjà depuis le sprint 2, un test le garantit maintenant. Les exécutions sans projet connu sont à part (« Unsorted »).
- **D6 corrigé** (`core/src/migrations.rs`) : changements numérotés dans `user_version`, appliqués entièrement ou pas du tout. Avant, la base est copiée dans `agentflow.v<numéro>.db`. Une base plus récente que l'application n'est ni lue ni modifiée.
- **D8 en partie** : chaque question posée (approbation, commande sensible) est enregistrée avec sa réponse. Le workflow exécuté n'est gardé qu'une fois par version. Tous les événements et logs d'une exécution sont dans `runs/<id>.jsonl` (200 Mo au plus), relisibles depuis l'historique ; les anciens résultats peuvent être supprimés selon un réglage (6.2.4). Restent la pagination et les tokens.
- **Sous-workflows** : une étape garde l'identité du workflow appelé (format de fichier 3). Le renommer met à jour ceux qui l'appellent encore par son nom. L'export remet les noms.
- **SQLite** : version à jour, sans l'alerte RUSTSEC-2026-0459.

Tables actuelles : `projects`, `workflow_snapshots`, `runs`, `run_steps`, `approvals`.

## Schéma cible proposé

Les pipelines **restent des fichiers JSON** (KEEP : c'est un atout). SQLite gère les projets, l'exécution et l'historique.

```sql
projects(id PK, name, path UNIQUE, trusted_at, settings_json, created_at, archived_at)
workflow_snapshots(hash PK, workflow_id, project_id FK, name, content_json, created_at)
runs(id PK, project_id FK, workflow_id, snapshot_hash FK, trigger_kind, status,
     started_at, finished_at, parent_run_id, resumed_from, input_json,
     cost_usd, tokens_in, tokens_out, error)
run_steps(id PK, run_id FK ON DELETE CASCADE, node_id, path, iteration, attempt, status,
     started_at, finished_at, exit_code, output_json, cost_usd, tokens_in, tokens_out,
     provider, model, session_id, error)
run_events(run_id FK, seq, ts, kind, step_id, payload_json, PRIMARY KEY(run_id, seq))
approvals(id PK, run_id FK, step_id, requested_at, decided_at, decision, comment)
artifacts(id PK, run_id FK, step_id, kind, path, size)      -- logs complets sur disque
tasks(id PK, project_id FK, title, body, status, source, run_id, created_at, updated_at)
triggers(id PK, project_id FK, workflow_id, kind, config_json, enabled, last_fired_at)
```

- `path` identifie un nœud dans un sous-workflow (`parent/enfant`), ce qui évite les collisions.
- Les secrets n'apparaissent jamais dans la base ; ils sont masqués dans les événements.
- Migrations numérotées avec `sqlx::migrate!`, copie de la base avant chacune.
- Purge configurable (âge, taille) et pagination par curseur.

**Anciennes données :** les exécutions existantes n'ont pas de projet. Proposition : les rattacher à un projet « Non classé », sans deviner.
