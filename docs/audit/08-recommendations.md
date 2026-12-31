# 08 — Synthèse et recommandations

## Verdict

**On garde AgentFlow comme base.** Le choix technique est bon et le canvas est récupérable. Mais l'application **ne doit pas servir sur de vrais projets en l'état** : elle peut perdre des modifications, exécuter deux fois une étape, et annoncer « succès » après un plantage. Ces bogues sont localisés ; aucun ne justifie de repartir de zéro.

C'est un prototype d'une semaine (11 commits, un auteur, dernière activité le 27 février 2026). Il faut donc considérer que **le fork vivra seul**.

## Réponses aux cinq questions

### 1. Le moteur peut-il supporter une orchestration multi-agents fiable ?
**Non, pas aujourd'hui.** Les enfants des groupes s'exécutent deux fois (M1), un plantage est déclaré réussi (M3), une seule exécution est possible dans toute l'application (M10). Le lancement de processus et la lecture des sorties sont réutilisables ; l'ordonnancement est à refaire.

### 2. Le canvas peut-il évoluer sans réécriture ?
**Oui.** Il est fluide jusqu'à 100 nœuds environ. À 500, un changement d'état prend 356 à 396 ms, pour des causes connues et localisées (C1, C2).

### 3. La persistance peut-elle gérer plusieurs projets et un historique conséquent ?
**Non.** La base ne connaît pas les projets (D5), n'a pas de migrations fiables (D6), et la sauvegarde des workflows perd des données (D1 à D3). Le format JSON dans le projet est en revanche à conserver.

### 4. Processus et permissions sont-ils assez sûrs ?
**Non.** Injection de commandes démontrée (S2), secrets non enregistrés (S1), processus survivants (M6), aucun contrôle avant une action critique (S5).

### 5. Qu'est-ce qui demande vraiment une refonte ?
L'ordonnanceur, le schéma SQLite, les secrets, la transmission de données aux commandes, et la navigation. **Pas** React, React Flow, Zustand, Tauri ni Rust.

## Matrice de décision

| Élément | Décision | Raison |
|---|---|---|
| Tauri 2, React 19, TypeScript, Zustand, Tokio | **KEEP** | Adaptés, aucune limite rencontrée |
| React Flow | **KEEP** | Les lenteurs viennent de son usage |
| Pipelines en JSON versionnables | **KEEP** | Atout du projet ; ajouter identifiant et version |
| dagre dans un worker, validation, modèles | **KEEP** | Fonctionnent |
| Rendu du canvas | **IMPROVE** | C1, C2, C3 |
| Lancement et lecture des processus | **IMPROVE** | M6, M11 |
| Agents, surveillance des fichiers | **IMPROVE** | M3, D9 |
| `run_pipeline_loop` | **REFACTOR** | M1, M7, M8, A2 |
| Types de nœuds | **REFACTOR** | Registre extensible, A1 |
| `pipelineStore` : sauvegarde et annulation | **REFACTOR** | D1, D2, D3 |
| SQLite | **REFACTOR** | Même moteur, nouveau schéma, D5, D6 |
| Navigation | **REFACTOR** | U3 |
| Secrets | **REPLACE** | S1 |
| Substitution de texte dans Shell | **REPLACE** | S2 |
| Mise à jour amont | **REPLACE** | S4 |
| Couleurs codées en dur | **REPLACE** | Variables de design, U5 |
| Condition, LLM, HTTP, Webhook, Trigger | **ADD** | Absents |
| Agent Monitor, Project Hub, Intégrations | **ADD** | Absents |
| Exécutions multiples, pause, permissions | **ADD** | Absents |

## Points forts
- Socle moderne et cohérent, code lisible, frontière claire entre interface et Rust.
- Compile sans erreur ; tous les tests existants passent.
- Pipelines et agents versionnables, compatibles avec Claude Code.
- Bonnes idées déjà présentes : budget, cache, modèles, comparaison avant sauvegarde, mode simple.

## Faiblesses architecturales
- Ordonnancement, règles métier, persistance et événements dans une seule fonction.
- Types de nœuds répartis dans au moins six endroits.
- Aucun test n'exécutait un workflow.
- État global unique : un pipeline ouvert, une exécution, une approbation.

## Risques techniques
| Risque | Réponse |
|---|---|
| Corriger M2 change le comportement d'anciens workflows | Format versionné et conversion annoncée |
| Le CLI Claude évolue (options, format de sortie) | Couche d'adaptation et tests de contrat |
| Différences entre systèmes | Linux d'abord ; Windows et macOS vérifiés avant d'être annoncés |
| WebKitGTK plus lent que Chromium | Mesurer aussi dans l'application |
| Périmètre très large | Jalon utilisable dès le sprint 3 |

## Dépendances à surveiller
| Dépendance | Version | Remarque |
|---|---|---|
| `keyring` | 3.6.3 | Mal configurée (S1) |
| `vite`, `vitest` et leurs dépendances | 7.3.1, 4.0.18 | 13 alertes, développement seulement ; correctifs mineurs disponibles |
| `@xyflow/react` | 12.10 | Une version 13 existe : à évaluer, pas dans l'immédiat |
| `@dagrejs/dagre`, `marked` | 2.0, 17.0 | Versions majeures disponibles ; `marked` n'assainit pas le HTML |
| Dépendances Rust | — | Non auditées, prévu en 0.2.1 |

## Ordre d'intervention
1. **Données** (D1–D4) : sinon on perd aussi notre propre travail de test.
2. **Exactitude du moteur** (M1–M8), derrière des tests.
3. **Sécurité** (S1–S6).
4. **Interface**, puis **noyau du moteur et base**, puis les nouveaux modules.

Les tâches sont dans [09-sprint-plan.md](09-sprint-plan.md).

## Limites de cet audit
- Aucun appel au vrai CLI Claude, donc aucune vérification de la qualité ni du coût réels.
- L'application réelle a démarré mais sa fenêtre est restée blanche sur l'écran virtuel ; son affichage reste à vérifier (0.1.4).
- Aucun test sous Windows ou macOS.
- Performance du canvas mesurée dans Chromium, pas dans WebKitGTK.
- S3 et M9 établis par lecture, sans démonstration.
- Dépendances Rust non analysées.
