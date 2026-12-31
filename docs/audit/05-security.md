# 05 — Sécurité et fiabilité

Aucune opération dangereuse n'a été testée. L'injection a été vérifiée avec une simple écriture de texte dans un dossier temporaire.

## Modèle de menace retenu
Application de bureau locale. Trois entrées non fiables : **un dépôt cloné** contenant `.claude/pipelines/`, **un pipeline importé**, **la sortie d'un agent ou d'une commande** (page web, ticket, dépendance).

## Registre des risques

| ID | Risque | Criticité | Preuve | Correctif |
|---|---|---|---|---|
| S1 | Les secrets ne sont jamais enregistrés | critique | Exécuté | Activer un vrai trousseau |
| S2 | La sortie d'un agent est exécutée comme une commande | critique | Exécuté | Passer les données par l'environnement |
| S3 | Un Markdown piégé peut mener à l'accès au disque | critique | Lu | Assainir, CSP, retirer les droits globaux |
| S4 | Le fork s'installerait les mises à jour de l'auteur d'origine | élevée | Lu | Désactiver, puis clés propres |
| S5 | Aucun contrôle avant une action critique | élevée | Lu | Confiance par projet, règles d'approbation |
| S6 | Commandes internes acceptant n'importe quel chemin | élevée | Lu | Limiter aux projets ouverts |
| S7 | Processus survivant à l'annulation | élevée | Exécuté | M6 |
| S8 | Rapport de bogue envoyé vers un dépôt tiers public | moyenne | Lu | Corriger l'adresse, prévisualiser |
| S9 | Entrées et sorties en clair dans SQLite | moyenne | Lu | Masquage, purge |
| S10 | Dépendances de développement vulnérables | moyenne | Exécuté | Mise à jour |

## Détail

### S1 — Les secrets sont perdus, alors que l'interface annonce le contraire (critique) [Exécuté]
`Cargo.toml` demande `keyring = "3"` sans activer de trousseau. La bibliothèque utilise alors un stockage factice en mémoire. Observé : écriture « réussie », relecture `NoEntry`. `Cargo.lock` le confirme (`keyring` ne dépend que de `log` et `zeroize`). L'interface affiche « Stored in OS keychain ».

Même réparé, le mécanisme collerait le secret dans la ligne de commande, visible des autres programmes par `ps` [Lu].
→ Activer les trousseaux natifs (Secret Service, Keychain, Credential Manager), tester la relecture, transmettre par variable d'environnement, masquer dans les logs.

### S2 — Injection de commandes (critique) [Exécuté]
Les valeurs `{output.x}`, `{input.x}` et `$VAR` sont collées dans le texte passé à `bash -c` (`executor.rs:779-791`, puis `443`). Une sortie contenant une commande a bien été exécutée (`INJECTED`).

Cas réel : un agent lit un ticket malveillant, produit un résumé, et l'étape Shell suivante exécute ce que l'attaquant y a écrit. Le modèle fourni « Bug Fix » contient ce motif : `git commit -m "fix: $bug_description"`.
→ Exposer les données dans l'environnement (`"$AF_OUTPUT_x"`), ne plus les substituer dans les nœuds Shell et Git. Avertir sur les anciens workflows.

### S3 — Du Markdown à l'accès au disque (critique) [Lu, non exploité]
Trois éléments se combinent :
1. `marked.parse` injecté sans assainissement (`NodeConfig.tsx:352`, `AgentEditor.tsx:129`) ;
2. `"csp": null` (`tauri.conf.json:26`) ;
3. droits `fs:read-all` et `fs:write-all` (`capabilities/default.json`).

Prévisualiser les instructions d'un pipeline ou d'un agent récupéré pourrait donc exécuter du code avec accès à tous les fichiers et à `start_run`.
→ DOMPurify, CSP stricte, suppression des droits globaux (import et export passent par Rust après choix de l'utilisateur).

### S4 — Mises à jour de l'amont (élevée) [Lu]
L'adresse et la clé publique sont celles de `jadessoriano/agent-flow` (`tauri.conf.json:31-34`), et l'application vérifie au démarrage (`App.tsx:51`). Une nouvelle version amont remplacerait le fork. **À régler avant toute distribution.**

### S5 — Permissions des agents (élevée) [Lu]
- Aucune option de permission n'est transmise au CLI `claude` : le comportement dépend des réglages personnels de l'utilisateur, sans que l'interface l'indique.
- Shell et Git ont tous les droits de l'utilisateur. Aucune approbation automatique avant `push`, suppression ou déploiement.
- Ouvrir un projet cloné et cliquer sur « Run » suffit à exécuter ses commandes ; Ctrl+R saute même la fenêtre de confirmation (U2).

→ « Faites-vous confiance à ce projet ? » à la première ouverture ; politique par projet (autorisé, à confirmer, interdit) ; aperçu des commandes ; isolation par worktree Git, puis bac à sable si utile.

Limite à assumer : une liste de motifs dangereux aide contre les accidents, **pas** contre un attaquant.

### S6 — Chemins non limités (élevée) [Lu]
`read_agent`, `write_agent`, `delete_agent`, `read_pipeline` et `delete_pipeline` acceptent un chemin quelconque. Combiné à S3, cela donne lecture, écriture et suppression.
→ Résoudre le chemin et vérifier qu'il est dans le `.claude/` d'un projet ouvert.

### S8 — Signalement de bogue (moyenne) [Lu]
Le bouton prépare une issue sur `github.com/anthropics/agent-flow` avec jusqu'à 3 000 caractères de journal (`errorReporter.ts:41`). Ce n'est pas le dépôt du projet, et les logs peuvent contenir des chemins ou des données privées. Rien n'est publié tant que l'utilisateur ne valide pas la page.

### S10 — Dépendances [Exécuté]
`npm audit` : 13 alertes (2 critiques, 6 élevées, 3 moyennes, 2 faibles), toutes dans les outils de développement ; **0 en production**. Un correctif existe pour toutes. 

**Mise à jour (sprint 0) :** les alertes npm sont corrigées (0 restante). L'analyse Rust, faite ensuite, a trouvé 16 alertes ; 14 sont corrigées. Les deux autres sont acceptées et justifiées dans `src-tauri/.cargo/audit.toml` : `rsa`, non compilée, et la version de SQLite, qui demande une version majeure de `sqlx` (tâche 6.1.5).

### Autres points
- Les instructions sont passées en argument ; un texte commençant par `-` pourrait être lu comme une option (moyenne) [Hypothèse].
- Le module `shell:default` de Tauri est autorisé sans être utilisé côté interface [Lu] : à retirer.

## Mesures prioritaires
1. S1, S2, S3 avant tout usage réel.
2. S4 et S8 avant de distribuer un binaire.
3. S5 et S6 avec le nouveau moteur.
