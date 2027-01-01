# 09 — Plan de sprints

Liste complète des tâches prévues. Plan validé le 31 décembre 2026. Chaque sprint attend ton accord avant de démarrer.

**Avancement :** depuis le 1er janvier 2027, l'app s'appelle ORFLOW (AgentFlow avant) et le dépôt worknest ; les documents d'audit gardent l'ancien nom. sprints 0 à 3, sprint 4 (style, navigation, canvas) et sprint 5 fusionnés dans `main` (PR 1 à 11, vérifications GitHub réussies sous Linux, Windows et macOS, y compris l'arrêt des programmes). L'isolation des étapes (5.1.4) reste à évaluer, et 59 tests de workflows complets ne tournent que sous Linux. Canvas : 23 ms par changement d'état à 500 nœuds sur le banc (365 avant). Sprint 6 terminé et fusionné (PR 10 et 11). Le journal des événements est un fichier par exécution, et non une table : les logs peuvent être volumineux et se suppriment sans toucher à la base. Après un plantage, les programmes restés actifs ne sont arrêtés que sous Linux. Sprint 7 : la logique (7.1) est fusionnée (PR 12) ; les actions (7.2) aussi (PR 13) ; les déclencheurs (7.3) sont dans la PR 14. Sprint 8 : le suivi (8.1) est terminé sur `sprint-8/suivi`, et le critère de sortie est vérifié dans l'app avec un faux Claude : trois agents suivis, l'un arrêté sans toucher aux autres. Le coût et les tokens écrits par un agent ne sont connus qu'à la fin : ceux d'un agent arrêté restent inconnus, seuls les tokens lus sont comptés. La pause concerne toute l'exécution, pas un agent seul. L'historique (8.2) est terminé sur `sprint-8/historique` : recherche dans tout l'historique, chronologie, fichiers modifiés, comparaison, relance depuis une étape, coûts par modèle et budgets du mois. Les fichiers modifiés comprennent ce que d'autres programmes ont changé pendant l'exécution ; les anciens coûts n'ont pas de modèle connu ; les budgets du mois avertissent sans arrêter. Sprint 9 : les projets (9.1) sont terminés sur `sprint-9/projets`. Instructions, documents et modèle habituel sont dans `.claude/agentflow.json`, donc partagés avec le projet ; règles et budget restent sur l'ordinateur, secrets dans le trousseau. Un document doit être dans le projet, même à travers un lien. Le travail (9.2) est terminé sur `sprint-9/taches`, et le critère de sortie est vérifié dans l'app avec un faux Claude : un retour utilisateur devient une tâche, un workflow échoue, reprend, réussit, et la tâche est validée avec son résultat et son coût. Une réussite met la tâche « à vérifier » ; seul l'utilisateur la termine. Tâches et retours sont dans la base de l'app, donc sur un seul ordinateur. Le texte d'une tâche est transmis comme une donnée, jamais exécuté sans demander. Sprint 10 : les agents et modèles (10.1) sont terminés sur `sprint-10/agents-modeles`, sauf le deuxième agent (10.1.2), reporté : l'interface commune est validée par un agent fictif. Une étape LLM peut interroger un autre service que Claude, décrit sur l'ordinateur et jamais dans le projet. Son coût reste inconnu. Chaque agent ou service se teste sans rien payer, et peut être désactivé. La partie 10.2 est proposée après la 1.0. Sprint 11 : la qualité (11.1) est terminée, sauf l'essai à la main sous Windows et macOS (11.1.3) : GitHub y compile l'app, et y essaie le moteur (en entier sous macOS, l'arrêt des programmes sous Windows). La publication (11.2) est faite : la 0.3.0-beta.1 est publiée depuis le 1er janvier 2027, avec des mises à jour signées, un guide et les étapes de publication (`docs/RELEASING.md`). Ses paquets Linux ont passé les parcours ; ceux de Windows et macOS n'ont été essayés par personne. Reste la 1.0 (11.2.4), après des essais réels et une mise à jour d'une bêta à la suivante. Les parcours dans l'app sont dans `e2e/`. Tenue vérifiée avec 20 000 exécutions dans l'historique, 400 000 lignes de sortie et 200 exécutions d'affilée. La revue de sécurité a trouvé et corrigé quatre défauts (`05-security.md`). Une nouvelle étape se place à droite de la précédente. Le panneau de sortie ouvert pendant une exécution de 300 étapes reste à la limite de fluidité (54 à 102 ms par image, comme avant le sprint 9). Un workflow de référence utilise les 14 types d'étapes, essayé de bout en bout dans l'app sous Linux avec un faux Claude. Un déclencheur ne marche que si l'app est ouverte ; son activation est gardée par l'app, jamais dans le projet. Un fichier supprimé ne déclenche rien, et ce qui change pendant une exécution du projet est ignoré, pour éviter les boucles sans fin. Les étapes Git qui changent quelque chose demandent toujours, sauf réglage contraire. L'API Claude réelle n'a pas été essayée : les tests utilisent un faux serveur. Si un modèle décline, l'API peut faire répondre un autre modèle (repli activé par défaut). Limites de 7.1 : une étape qui échoue ne transmet pas son résultat à sa branche « échec », sauf une approbation, et un échec rattrapé à l'intérieur d'une boucle fait quand même échouer la boucle. À vérifier au sprint 11 : sous Windows, `bash` peut désigner celui de WSL plutôt que Git Bash.

## Méthode

- Un **sprint** livre un résultat visible. Il est découpé en **itérations**, chacune utilisable et testée.
- À la fin de chaque itération : démonstration, résultats de tests, écarts, puis ta décision : continuer, ajuster ou s'arrêter.
- Un sprint ne démarre pas tant que le critère de sortie du précédent n'est pas atteint.
- Une branche par itération ; rien n'est fusionné, poussé ou publié sans ton accord.

**Une tâche est terminée quand :** un test échoue avant et passe après (pour un bogue), `tsc`, Vitest, `clippy` et `cargo test` passent, le comportement est vérifié dans l'application, et la documentation concernée est à jour.

Priorité : **P0** bloquant, **P1** nécessaire à la version 1, **P2** peut attendre. Taille relative : S, M, L.

```mermaid
flowchart LR
  S0[0 Fondations] --> S1[1 Données] --> S2[2 Moteur fiable] --> S3[3 Sécurité]
  S3 --> S4[4 Interface dark-n8n]
  S3 --> S5[5 Noyau moteur]
  S5 --> S6[6 Persistance et exécutions multiples] --> S7[7 Nouveaux nœuds]
  S4 --> S8[8 Agent Monitor]
  S6 --> S8
  S6 --> S9[9 Project Hub]
  S7 --> S10[10 Intégrations]
  S8 & S9 & S10 --> S11[11 Distribution]
```

---

## Sprint 0 — Fondations
**But :** un fork propre, où chaque régression se voit.

**Itération 0.1 — Fork**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 0.1.1 | Créer le fork GitHub, garder l'amont en lecture, protéger `main` | — | P0 | S |
| 0.1.2 | Choisir nom, identifiant d'application et dossier de données distincts de l'original | S4 | P0 | S |
| 0.1.3 | Désactiver la mise à jour automatique amont, corriger l'adresse des rapports de bogue | S4, S8 | P0 | S |
| 0.1.4 | Lancer l'application sur ta session, avec un projet d'essai, et relever démarrage et mémoire | 06 | P0 | S |

**Itération 0.2 — Filet de sécurité**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 0.2.1 | Ajouter Vitest, `npm audit` et `cargo audit` à la CI | A4 | P0 | S |
| 0.2.2 | Banc de test du moteur avec faux CLI (reprendre les sondes de l'audit) | A4 | P0 | M |
| 0.2.3 | Banc de performance du canvas à 50, 100, 250, 500 nœuds | C1 | P1 | S |
| 0.2.4 | Mettre à jour les dépendances ayant une alerte, versions mineures seulement | S10 | P1 | S |

**Sortie :** CI verte ; les bogues critiques sont chacun reproduits par un test.

## Sprint 1 — Ne plus perdre de données
**But :** ce qui est sauvegardé est exactement ce qui est à l'écran.

**Itération 1.1 — Sauvegarde**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 1.1.1 | Identifiant stable par workflow, indépendant du nom | D1, D4 | P0 | M |
| 1.1.2 | Renommage qui conserve toutes les modifications, accents compris | D1 | P0 | S |
| 1.1.3 | Refuser ou renommer en cas de collision, y compris à l'import | D4 | P0 | S |
| 1.1.4 | Écriture atomique avec copie de secours | D7 | P0 | S |

**Itération 1.2 — Documents et projets**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 1.2.1 | Historique d'annulation propre à chaque workflow | D2 | P0 | S |
| 1.2.2 | Changement de projet : confirmer, fermer, bloquer pendant une exécution | D3 | P0 | S |
| 1.2.3 | Détecter une modification externe et proposer recharger, garder ou comparer | D9 | P1 | M |
| 1.2.4 | Nettoyer les références d'enfants supprimés et les signaler | C6 | P1 | S |
| 1.2.5 | Tests de sauvegarde et rechargement avec accents, emoji et noms longs | D1 | P0 | S |
| 1.2.6 | Afficher les workflows existants à l'ouverture d'un projet | U9 | P1 | S |

**Ajouté en cours de sprint**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 1.2.7 | Vraie boîte de confirmation : « Annuler » n'annulait rien | D10 | P0 | S |
| 1.2.8 | Ne plus perdre le texte saisi dans un panneau sans cliquer sur « Apply » | D11 | P0 | M |
| 1.2.9 | Champ de nom : l'application ne permettait pas de renommer | D1 | P1 | S |
| 1.2.10 | Demander avant de fermer la fenêtre s'il reste des modifications | D3 | P0 | S |

**Sortie :** D1 à D4 corrigés, vérifiés dans l'application. **Atteinte** (17 vérifications dans l'application réelle sous Linux).

## Sprint 2 — Un moteur qui dit la vérité
**But :** chaque nœud s'exécute une fois, et « success » signifie succès.

**Itération 2.1 — Résultats justes**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 2.1.1 | Exécuter une seule fois les enfants de `parallel` et `loop` | M1 | P0 | M |
| 2.1.2 | Arête sans condition = succès ; outil de conversion des anciens fichiers | M2, C5 | P0 | S |
| 2.1.3 | Coupes de texte sûres ; un nœud qui plante devient `Failed` | M3 | P0 | S |
| 2.1.4 | Ne pas exécuter les descendants d'un nœud ignoré | M11 | P0 | S |
| 2.1.5 | Reprise avec les sorties précédentes et le workflow d'origine | M7 | P0 | M |
| 2.1.6 | Coûts exacts : sous-pipelines, boucles, essais échoués | M8 | P1 | M |

**Itération 2.2 — Contrôle réel**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 2.2.1 | Annulation effective pendant approbation et attente | M4 | P0 | S |
| 2.2.2 | Tuer tout l'arbre de processus ; nettoyage à la fermeture | M6 | P0 | M |
| 2.2.3 | Plusieurs approbations simultanées | M5 | P0 | M |
| 2.2.4 | Arrêter les tâches de logs terminées | M11 | P1 | S |
| 2.2.5 | Au démarrage, marquer « interrompues » les exécutions restées actives | M11 | P1 | S |
| 2.2.6 | Sessions Claude explicites, partage désactivé par défaut | M9 | P0 | M |
| 2.2.7 | Réparer le journal d'erreurs sous Linux | U1 | P1 | S |

**Ajouté en cours de sprint**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 2.1.7 | Une étape attend toutes ses entrées ; un échec non traité bloque la suite | M2 | P0 | M |
| 2.1.8 | Une boucle ne saute plus les répétitions identiques | M1 | P0 | S |
| 2.1.9 | Étapes de même identifiant dans un sous-pipeline : plus de mélange | M11 | P1 | S |
| 2.2.8 | Une commande qui attend une saisie, écrit du binaire ou laisse un serveur en fond ne bloque plus l'exécution | M6 | P0 | S |
| 2.2.9 | Demander avant de fermer pendant une exécution ; elle peut ensuite être reprise | M6 | P0 | S |

**Sortie :** toutes les sondes du moteur donnent le résultat attendu. **Atteinte** (92 tests Rust, 102 tests d'interface, 22 vérifications dans l'application réelle sous Linux).

## Sprint 3 — Sécurité
**But :** ouvrir un projet inconnu ne met pas la machine en danger.

**Itération 3.1 — Données et secrets**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 3.1.1 | Vrai trousseau système, relecture testée, message honnête si indisponible | S1 | P0 | M |
| 3.1.2 | Données transmises par l'environnement, plus par collage dans Shell | S2 | P0 | L |
| 3.1.3 | Conversion assistée des workflows et modèles existants | S2 | P0 | M |
| 3.1.4 | Masquer les secrets dans logs, événements et base | S1, S9 | P0 | S |

**Itération 3.2 — Interface et permissions**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 3.2.1 | Assainir le Markdown, ajouter une CSP | S3 | P0 | S |
| 3.2.2 | Retirer les droits globaux sur les fichiers et `shell:default` | S3 | P0 | M |
| 3.2.3 | Limiter les chemins aux projets ouverts | S6 | P0 | S |
| 3.2.4 | Confiance par projet à la première ouverture | S5 | P0 | S |
| 3.2.5 | Règles : autorisé, à confirmer, interdit ; aperçu avant action critique | S5 | P0 | L |
| 3.2.6 | Ctrl+R suit le même chemin que le bouton Run | U2 | P0 | S |

**Sortie :** aucun risque critique ouvert ; revue de sécurité relue ensemble.

## Sprint 4 — Interface dark-n8n
**But :** la nouvelle identité, sur une navigation adaptée à cinq modules.

**Itération 4.1 — Design system**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 4.1.1 | Style plat et sobre : ni violet, ni vert, ni couleur claire en couleur principale, aucun dégradé ni halo ; surfaces de la [palette n8n](../design/palette-n8n.md) | — | P0 | M |
| 4.1.5 | Bordures fines et cohérentes ; panneaux latéraux et fenêtres repris (en-tête, sections, actions) | U5 | P0 | M |
| 4.1.2 | Variables de couleurs (palette n8n), espacements, typographie ; vert réservé au succès | U5 | P0 | M |
| 4.1.3 | Composants de base façon shadcn/ui et Obsidian UI, sans contrôle natif : bouton, champ, liste de choix, menu, onglet, tableau, dialogue, badge d'état | U5 | P0 | L |
| 4.1.4 | États vide, chargement et erreur communs | U6 | P1 | M |

**Itération 4.2 — Navigation**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 4.2.1 | Barre latérale : Studio, Monitor, Projets, Historique, Intégrations | U3 | P0 | M |
| 4.2.2 | Tableau de bord : exécutions actives, échecs, approbations en attente | U3 | P1 | M |
| 4.2.3 | Panneaux redimensionnables ; configuration et logs visibles ensemble | U3 | P1 | M |
| 4.2.4 | Palette de commandes et raccourcis | — | P2 | M |

**Itération 4.3 — Canvas**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 4.3.1 | Statut abonné par nœud, mises à jour groupées par image | C1, C8 | P0 | M |
| 4.3.2 | Rendu limité à la zone visible, nœuds simplifiés à faible zoom | C2 | P0 | S |
| 4.3.3 | Recalcul des arêtes limité à la zone modifiée | C3 | P1 | M |
| 4.3.4 | Nouveaux nœuds compacts, grille discrète, animations d'état seulement | — | P0 | M |
| 4.3.5 | Copie et suppression de plusieurs nœuds en une seule annulation | C7 | P1 | S |
| 4.3.6 | Configuration appliquée sans bouton « Apply » | U7 | P1 | M |
| 4.3.7 | Clavier, libellés accessibles, contrastes, tailles de texte | U5 | P1 | M |

**Sortie :** moins de 50 ms par changement d'état à 500 nœuds sur le même banc.

## Sprint 5 — Noyau du moteur
**But :** ajouter un nœud sans toucher au moteur.

**Itération 5.1 — Extraction**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 5.1.1 | Crate `core` indépendant de Tauri | A3 | P0 | L |
| 5.1.4 | Isoler les étapes d'un projet (worktree Git, bac à sable) : à évaluer | S5 | P2 | L |
| 5.1.2 | `ProcessManager` commun Linux, macOS, Windows | M6 | P0 | M |
| 5.1.3 | Format de workflow versionné avec conversion automatique | A1 | P0 | M |

**Itération 5.2 — Registre et planificateur**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 5.2.1 | Trait `NodeExecutor`, manifeste et registre ; type inconnu = erreur | A1 | P0 | L |
| 5.2.2 | Migrer les huit nœuds actuels | A1 | P0 | L |
| 5.2.3 | Formulaire de configuration généré depuis le manifeste | A1 | P0 | M |
| 5.2.4 | Planificateur par dépendances, sans barrière de niveau | A2 | P0 | L |
| 5.2.5 | Ports et connexions typés | C4 | P1 | M |

**Sortie :** un nœud de démonstration ajouté sans modifier planificateur, canvas ni panneau.

## Sprint 6 — Persistance et exécutions multiples
**But :** plusieurs projets, plusieurs exécutions, un historique fiable.

**Itération 6.1 — Base**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 6.1.1 | Migrations numérotées, copie de la base avant chacune | D6 | P0 | M |
| 6.1.2 | Schéma cible : projets, instantanés, événements, approbations | D5, D8 | P0 | L |
| 6.1.3 | Reprise des anciennes exécutions dans « Non classé » | D5 | P0 | S |
| 6.1.4 | Cache et coûts séparés par projet | D5 | P0 | S |
| 6.1.6 | Sous-workflows référencés par identifiant : renommer un workflow casse encore ceux qui l'appellent par son nom | D1 | P1 | S |
| 6.1.5 | Passer à une version de `sqlx` avec un SQLite à jour | S10 | P1 | M |

**Itération 6.2 — Exécutions**
| ID | Tâche | Réf. | P | T |
|---|---|---|---|---|
| 6.2.1 | `RunManager` : exécutions simultanées, file d'attente, limites | M10 | P0 | L |
| 6.2.2 | Journal d'événements ; l'interface se reconstruit après rechargement | U4 | P0 | M |
| 6.2.3 | Reprise après fermeture ou plantage | M7 | P1 | M |
| 6.2.4 | Logs complets sur disque, purge configurable | D8 | P1 | M |

**Sortie :** deux projets exécutés en même temps sans mélange ; reprise après arrêt forcé.

## Sprint 7 — Nouveaux nœuds
**But :** la palette du cahier des charges.

| Itération | ID | Tâche | P | T |
|---|---|---|---|---|
| 7.1 Logique | 7.1.1 | Condition avec expressions, plusieurs branches | P0 | M |
| | 7.1.2 | Boucle : liste, tant que, limite, parallélisme borné | P0 | M |
| | 7.1.3 | Fusion de branches, sous-workflow avec entrées et sorties | P0 | M |
| | 7.1.4 | Approbation avec commentaire et délai | P1 | S |
| 7.2 Actions | 7.2.1 | HTTP Request | P0 | M |
| | 7.2.2 | LLM : appel direct, réponse structurée, tokens | P0 | L |
| | 7.2.3 | Git par opérations explicites, avec aperçu | P1 | M |
| 7.3 Déclencheurs | 7.3.1 | Manuel et planifié | P0 | M |
| | 7.3.2 | Changement de fichier | P2 | S |
| | 7.3.3 | Pause et reprise, exécution partielle, données d'essai figées | P1 | L |

**Sortie :** un workflow de référence utilise tous les nœuds P0, testé de bout en bout.

## Sprint 8 — Agent Monitor et historique
**But :** comprendre en un regard ce que font les agents.

| Itération | ID | Tâche | P | T |
|---|---|---|---|---|
| 8.1 Suivi | 8.1.1 | Liste des agents : rôle, tâche, état, durée, coût, tokens | P0 | L |
| | 8.1.2 | Détail : logs en direct, outils utilisés, résultats intermédiaires | P0 | L |
| | 8.1.3 | Actions : arrêter, suspendre, reprendre, relancer | P0 | M |
| | 8.1.4 | Boîte d'approbations commune à toutes les exécutions | P0 | M |
| 8.2 Historique | 8.2.1 | Recherche, filtres, pagination | P0 | M |
| | 8.2.2 | Chronologie d'une exécution, fichiers modifiés | P1 | L |
| | 8.2.3 | Comparer deux exécutions, relancer depuis une étape | P2 | M |
| | 8.2.4 | Coûts par projet, workflow et modèle ; alertes de budget | P1 | M |

**Sortie :** trois agents simultanés suivis, l'un arrêté sans affecter les autres.

## Sprint 9 — Project Hub
**But :** un contexte par projet.

| Itération | ID | Tâche | P | T |
|---|---|---|---|---|
| 9.1 Projets | 9.1.1 | Accueil par projet, changement sans mélange | P0 | M |
| | 9.1.2 | Réglages, règles, instructions et secrets par projet | P0 | M |
| | 9.1.3 | Fichiers et documents de contexte pour les agents | P1 | M |
| 9.2 Travail | 9.2.1 | Tâches : liste et tableau | P0 | L |
| | 9.2.2 | Retours utilisateurs convertibles en tâches | P1 | M |
| | 9.2.3 | Lancer un workflow depuis une tâche et y rattacher le résultat | P0 | M |
| | 9.2.4 | Fil d'activité | P2 | S |

**Sortie :** une tâche suivie de sa création à son résultat.

## Sprint 10 — Intégrations
**But :** s'ouvrir, sans dépendre d'aucun service.

| Itération | ID | Tâche | P | T |
|---|---|---|---|---|
| 10.1 Agents et modèles | 10.1.1 | Interface commune de runtime d'agent ; Claude Code en premier | P0 | L |
| | 10.1.2 | Un deuxième runtime pour valider l'interface | P1 | M |
| | 10.1.3 | Fournisseurs de modèles, clés, test de connexion | P0 | M |
| 10.2 Services | 10.2.1 | GitHub : issues, pull requests | P1 | L |
| | 10.2.2 | Webhooks entrants locaux avec signature, sortants | P1 | M |
| | 10.2.3 | n8n, facultatif : appeler et être appelé | P2 | M |
| | 10.2.4 | Serveur MCP pour piloter AgentFlow | P2 | L |

**Sortie :** chaque intégration peut être désactivée sans casser l'application.

## Sprint 11 — Tests et distribution
**But :** une version installable.

| Itération | ID | Tâche | P | T |
|---|---|---|---|---|
| 11.1 Qualité | 11.1.1 | Parcours de bout en bout dans l'application réelle | P0 | L |
| | 11.1.2 | Test d'endurance : exécutions longues, gros historique | P0 | M |
| | 11.1.3 | Vérification sous Windows et macOS | P1 | L |
| | 11.1.4 | Revue de sécurité finale | P0 | M |
| 11.2 Publication | 11.2.1 | Clés de signature propres, mise à jour réactivée | P0 | M |
| | 11.2.2 | Paquets Linux, puis Windows et macOS | P0 | M |
| | 11.2.3 | Documentation, licence MIT et mention de l'auteur d'origine | P0 | M |
| | 11.2.4 | Version bêta, puis 1.0 | P0 | S |

**Sortie :** installation, usage et mise à jour vérifiés sur une machine vierge.

---

## Jalons

| Jalon | Après | Ce que tu peux faire |
|---|---|---|
| **Utilisable sans danger** | Sprint 3 | Travailler sur tes vrais projets |
| **Nouveau visage** | Sprint 4 | Utiliser la nouvelle interface |
| **Orchestrateur** | Sprint 8 | Lancer et superviser plusieurs agents |
| **Version 1** | Sprint 11 | Distribuer |

Le contenu détaillé des sprints 5 à 11 sera revu à la fin du sprint 3, avec ce qu'on aura appris.
