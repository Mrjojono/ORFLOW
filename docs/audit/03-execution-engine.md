# 03 — Moteur d'exécution

Fichier principal : `src-tauri/src/executor.rs`. Les constats [Exécuté] viennent de 15 sondes lancées contre le vrai moteur, avec un faux CLI et des dossiers temporaires. **Aucun appel réel à Claude n'a été fait.**

## Cycle de vie

```mermaid
sequenceDiagram
  participant UI
  participant S as start_run
  participant L as run_pipeline_loop
  participant N as execute_node
  participant P as Processus
  UI->>S: pipeline + entrées + chemin CLI + projet
  S->>S: refuse si une exécution est active
  S->>L: tâche Tokio
  loop chaque niveau topologique
    L->>N: JoinSet, un par nœud exécutable
    N->>P: bash -c / claude --print
    P-->>UI: node-log-batch (50 ms)
    N-->>L: NodeResult
    L-->>UI: run-update-delta
    L->>L: attend TOUS les nœuds du niveau
  end
  L-->>UI: run-update (statut final)
```

## Réponses aux huit questions

1. **Représentation.** JSON : `nodes`, `edges`, `variables`, plus `shared_session`, `default_model`, `max_cost_usd`. Le type de nœud est une chaîne libre.
2. **Dépendances.** `build_execution_order` (l. 1126) trie le graphe en niveaux. Les arêtes de retour sont détectées à part et rejouées trois fois au maximum.
3. **Parallélisme.** Un `JoinSet` par niveau. Une barrière sépare les niveaux : une branche lente bloque les autres, même indépendantes.
4. **Erreurs.** Par condition d'arête. Défaut dangereux : voir M2.
5. **Interrompre, reprendre.** Annulation oui, mais incomplète (M4, M6). Pause absente. Reprise après échec seulement, et incorrecte (M7).
6. **Processus.** `tokio::process::Command`, sortie lue ligne à ligne. Ni groupe de processus, ni nettoyage à la fermeture.
7. **Résultats vers l'interface.** Événements Tauri. `get_run_state` existe mais l'interface ne l'appelle jamais : recharger la fenêtre fait perdre l'exécution en cours (U4).
8. **Délais et annulation.** Délai par nœud oui, délai global non. L'attente entre deux essais n'est pas annulable.

## Problèmes

### M1 — Les enfants d'un groupe parallèle ou d'une boucle s'exécutent deux fois (critique) [Exécuté] — corrigé au sprint 2
- Groupe parallèle de `c1` et `c2` : attendu 2 exécutions, observé `c1, c2, c2, c1`.
- Boucle sur `a, b` : attendu `[a] [b]`, observé `[a] [b] []`, la dernière avec un `$LOOP_ITEM` vide.

Cause : des arêtes implicites groupe → enfant placent les enfants au niveau suivant (l. 1145-1156), alors que le groupe les a déjà exécutés. **Conséquence : deux commits, deux déploiements, double facturation.**
→ Les enfants appartiennent au groupe et ne sont jamais planifiés au premier niveau.

### M2 — La suite s'exécute même après un échec (critique) [Exécuté] — corrigé au sprint 2
`should_execute_edge` renvoie vrai sans condition (l. 1029). « test échoue → deploy » relié par l'arête par défaut a bien produit `deployed`.
→ Sans condition = `success`. Migration explicite des anciens fichiers vers `always` si l'utilisateur le souhaite.

### M3 — Un nœud qui plante est ignoré et l'exécution est déclarée réussie (critique) [Exécuté] — corrigé au sprint 2
Quand la sortie d'une étape dépasse 4 096 octets et que la coupe tombe au milieu d'un caractère accentué, le nœud IA suivant plante (`executor.rs:850`). Observé : le nœud reste `Running`, Claude n'est jamais appelé, statut final **`success`**. Se produit lorsque la session n'est pas partagée ou pour le premier nœud IA. En français, ce cas arrivera.

Deux défauts : la coupe non sûre, et surtout `if let Ok(result)` (l. 2246), qui ignore **tout** plantage. Même coupe dans `agent_manager.rs:51` (la liste des agents plante si le 120ᵉ octet d'une description est au milieu d'un caractère [Exécuté]) et `pipeline_engine.rs:434` [Lu].
→ Coupe sur frontière de caractère ; plantage = nœud `Failed`.

### M4 — « Annuler » ne fonctionne pas pendant une approbation (élevée) [Exécuté] — corrigé au sprint 2
L'attente n'écoute que la réponse (l. 961-995). Quatre secondes après l'annulation, l'exécution n'était pas terminée. Sans délai configuré, elle reste active et bloque tout nouveau lancement.

### M5 — Deux approbations simultanées : l'une est refusée toute seule (élevée) [Exécuté] — corrigé au sprint 2
Un seul emplacement `approval_tx`. Deux demandes, une acceptation, aucun refus : la première est `Failed`, l'exécution aussi. L'interface ne garde également qu'une demande.
→ Une table de demandes, indexée par exécution et nœud, et conservée en base.

### M6 — Des processus survivent à l'annulation (élevée) [Exécuté] — corrigé au sprint 2
Seul `bash` est tué (l. 653-673). Un sous-processus tournait encore après l'annulation. Un serveur ou un script lancé par un agent continue donc en arrière-plan.
→ Groupe de processus (Unix), Job Object (Windows), nettoyage à la fermeture.

### M7 — La reprise perd les résultats précédents (élevée) [Exécuté] — corrigé au sprint 2
Les étapes réutilisées ont une sortie vide (l. 2951). L'étape suivante a reçu littéralement `{output.a}` au lieu de la valeur. La reprise continue donc sur de mauvaises données, avec un statut `success`. Elle utilise en outre le pipeline ouvert à l'écran, quel que soit son nom [Lu].

### M8 — Coûts des sous-pipelines comptés deux fois (élevée) [Exécuté] — corrigé au sprint 2
Un appel à 0,10 $ dans un sous-pipeline donne 0,20 $ à l'écran et en base. Le budget peut donc arrêter une exécution trop tôt. À l'inverse, le coût des essais échoués est perdu [Lu]. Aucun nombre de tokens n'est stocké.

### M9 — Session Claude partagée par défaut (élevée) [Lu, effet en hypothèse] — corrigé au sprint 2
`--continue` reprend « la conversation la plus récente du dossier ». Si l'utilisateur travaille au même moment avec Claude Code dans ce projet, l'agent pourrait reprendre **sa** conversation. Plusieurs nœuds simultanés peuvent aussi viser la même.
→ Identifiants de session explicites (`--session-id` / `--resume`), à vérifier dans la documentation du CLI.

### M10 — Une seule exécution à la fois dans toute l'application (élevée pour la cible) [Lu]
`ExecutorState.active_run` est unique (l. 2756-2762). Incompatible avec un Agent Monitor et plusieurs projets. Le contrôle puis l'affectation se font en deux temps, donc deux lancements très rapprochés peuvent passer.

### M11 — Autres points
| Constat | Criticité | Preuve |
|---|---|---|
| Une tâche de vidage des logs par nœud ne se termine jamais (l. 481-497) : 2 → 21 tâches après 20 nœuds | moyenne | Exécuté |
| `a` échoue, `b` ignoré, `c` (après `b`) s'exécute quand même | élevée | Exécuté |
| Après un arrêt brutal, l'exécution reste `running` à jamais en base | moyenne | Lu |
| Sorties limitées à 100 Ko, logs complets non conservés | moyenne | Lu |
| Les secrets ne sont pas transmis aux sous-pipelines | moyenne | Lu |
| `$KEY` remplace aussi le début de `$KEY_2`, dans un ordre variable | moyenne | Lu |
| `bash` obligatoire, y compris sous Windows | moyenne | Lu |
| Collision d'identifiants de nœuds entre parent et sous-pipeline | moyenne | Lu |

### État après le sprint 2
Corrigés : **M1 à M9** et, dans M11, les tâches de logs, les descendants d'un nœud ignoré, les exécutions restées `running`, le remplacement de `$KEY` et les collisions d'identifiants. Les numéros de ligne ci-dessus renvoient à l'ancien `executor.rs`.

Le moteur est découpé en `graph.rs` (ordre et liens), `runner.rs` (exécution) et `process.rs` (processus). Règles actuelles :
- Une étape démarre si au moins une entrée l'autorise et si aucune n'est bloquée par un échec non traité.
- Un lien sans condition signifie « si succès ». `failure` et `always` se choisissent sur le lien.
- La reprise repart du workflow et des entrées enregistrés, ou de la version à l'écran si c'est le même workflow.

Corrigé au sprint 6 : M10 (plusieurs exécutions, file d'attente). Restent : la barrière entre niveaux (5.2.4), les secrets des sous-pipelines (sprint 3), `bash` obligatoire et les sorties limitées à 100 Ko. L'arrêt des processus sous Windows (`taskkill`) est écrit mais n'a pas été essayé à la main. Un programme laissé en arrière-plan par une étape **terminée** continue de tourner.

## Recommandation : REFACTOR du noyau, pas du langage

Rust, Tokio et le lancement de processus conviennent. L'ordonnancement doit être réécrit derrière des tests :

1. **Planificateur par dépendances** : un nœud démarre dès que ses propres entrées sont prêtes, sans barrière.
2. **Trait `NodeExecutor`** et registre : `execute(ctx, config, inputs) -> NodeOutput`.
3. **`ProcessManager`** unique : groupes de processus, délais, arrêt progressif, nettoyage.
4. **Journal d'événements en base**, source commune de l'interface, de la reprise et de l'historique.
5. **`RunManager`** : plusieurs exécutions, identifiées par `run_id`, avec limite de concurrence.
6. **Données typées** entre nœuds, transmises par variables d'environnement ou entrée standard, jamais par collage dans une commande (S2).
