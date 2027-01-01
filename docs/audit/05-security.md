# 05 — Sécurité et fiabilité

Aucune opération dangereuse n'a été testée. L'injection a été vérifiée avec une simple écriture de texte dans un dossier temporaire.

## Modèle de menace retenu
Application de bureau locale. Trois entrées non fiables : **un dépôt cloné** contenant `.claude/pipelines/`, **un pipeline importé**, **la sortie d'un agent ou d'une commande** (page web, ticket, dépendance).

## Registre des risques

| ID | Risque | Criticité | Preuve | Correctif | État au sprint 11 |
|---|---|---|---|---|---|
| S1 | Les secrets ne sont jamais enregistrés | critique | Exécuté | Activer un vrai trousseau | **Corrigé** |
| S2 | La sortie d'un agent est exécutée comme une commande | critique | Exécuté | Passer les données par l'environnement | **Corrigé** |
| S3 | Un Markdown piégé peut mener à l'accès au disque | critique | Lu | Assainir, CSP, retirer les droits globaux | **Corrigé** |
| S4 | Le fork s'installerait les mises à jour de l'auteur d'origine | élevée | Lu | Désactiver, puis clés propres | **Corrigé** : clé de signature propre au fork, mise à jour seulement à la demande (11.2) |
| S5 | Aucun contrôle avant une action critique | élevée | Lu | Confiance par projet, règles d'approbation | **Corrigé**, avec les limites ci-dessous |
| S6 | Commandes internes acceptant n'importe quel chemin | élevée | Lu | Limiter aux projets ouverts | **Corrigé** |
| S7 | Processus survivant à l'annulation | élevée | Exécuté | M6 | **Corrigé** (sprint 2), Windows non essayé |
| S8 | Rapport de bogue envoyé vers un dépôt tiers public | moyenne | Lu | Corriger l'adresse, prévisualiser | **Corrigé** |
| S9 | Entrées et sorties en clair dans SQLite | moyenne | Lu | Masquage, purge | **Réduit** : secrets masqués, nettoyage (sprint 6), dossier lisible par toi seul (sprint 11) ; le reste est en clair |
| S10 | Dépendances de développement vulnérables | moyenne | Exécuté | Mise à jour | **Corrigé** (sprint 0) |

## Ce que le sprint 3 a changé

**Données.** Un script lit les variables, entrées et résultats dans l'environnement : leur contenu n'est plus jamais relu comme une commande (`shell.rs`). Un résultat ne peut pas non plus remplacer `PATH` ou `BASH_ENV`. Le texte d'une étape IA passe par l'entrée standard : il n'est plus visible avec `ps` ni pris pour une option.

**Secrets.** Vrai trousseau du système, relu après chaque écriture. Un secret n'est donné qu'aux étapes qui le nomment, dans une variable d'environnement. Sa valeur est remplacée par `•••••` dans les logs, les résultats et la base, donc aussi dans ce que reçoit l'étape suivante.

**Fenêtre.** Markdown assaini, CSP stricte, plus aucun droit sur les fichiers ni sur l'ouverture de programmes. L'import et l'export passent par une fenêtre du système ouverte par Rust. Les commandes internes ne touchent que les fichiers `.claude/` des projets ouverts.

**Confiance.** Un projet jamais vu s'ouvre après une question ; en lecture seule, rien ne s'y exécute, y compris la génération par IA. Le choix est gardé par l'application, pas dans le projet.

**Règles.** Par projet : autorisé, à confirmer, interdit. `git push`, suppressions récursives, déploiements et publications demandent confirmation par défaut, avec la commande affichée. Exécuter comme commande le résultat d'une étape demande toujours confirmation. Claude reçoit les mêmes règles : comme personne ne peut lui répondre pendant une exécution, ce qui est « à confirmer » lui est refusé.

### Limites à connaître
- **Les règles évitent les accidents, pas un attaquant.** Un script peut cacher une commande (`x=push; git $x`), ou la lancer depuis un autre fichier. La protection contre un projet hostile est de ne pas lui faire confiance.
- **La confiance porte sur le dossier.** Un `git pull` peut ensuite y apporter de nouvelles commandes.
- **Un secret transformé n'est pas masqué**, par exemple encodé en base64 par une commande.
- **Une étape autorisée a tous tes droits.** L'isolation (worktree, bac à sable) n'est pas faite.
- **Les entrées et résultats restent en clair** dans la base locale (S9).
- **Non essayés :** les trousseaux de Windows et de macOS, et l'effet des règles sur le vrai CLI Claude (la syntaxe vient de sa documentation).

## Revue finale (sprint 11)

Relecture de tout ce qui a été ajouté depuis le sprint 3, puis essais dans l'application avec un faux Claude, de faux services et un trousseau temporaire.

### Trouvé et corrigé
| Problème | Criticité | Correctif |
|---|---|---|
| « Toute autre commande : demander » n'était pas transmis à Claude, alors que l'écran disait le contraire : il pouvait lancer sans accord ce qu'aucune règle ne cite | élevée | Claude n'a alors plus aucune commande, et l'écran le dit (`policy.rs`) |
| Les autres utilisateurs de l'ordinateur pouvaient lire la base et les logs | moyenne | Dossier des données réservé à l'utilisateur, sous Linux et macOS (`db.rs`) |
| Une erreur qui répète la clé de l'API Claude la montrait à l'écran et dans les logs | moyenne | Clé masquée, qu'elle soit enregistrée ou dans l'environnement (`providers::Key`) |
| `zbus` : blocage possible d'un service D-Bus (RUSTSEC-2026-0752) | faible | Mis à jour. L'application n'est pas un tel service |

### Relu, sans défaut trouvé
| Ajout | Ce qui le protège |
|---|---|
| Étape HTTP | Références encodées selon leur place ; secrets masqués dans la réponse ; demande avant d'agir |
| Étape Git | Arguments séparés, jamais un texte relu par un shell ; ce qui change le dépôt demande |
| Étape LLM et services | La clé reste liée à son serveur, sans redirection ; un projet nomme un service, il ne donne jamais son adresse |
| Déclencheurs | Activés sur l'ordinateur, jamais par le projet ; rien ne part d'un projet en lecture seule |
| Instructions et documents | Ne sortent pas du projet, même à travers un lien |
| Tâches et retours | Leur texte est une donnée : il n'est jamais exécuté sans demander |
| Commandes internes | Chacune vérifie le chemin, et la confiance avant de lancer quoi que ce soit |

**Bibliothèques.** `npm audit` : 0 alerte. `cargo audit` : 0 alerte non traitée. Quatre sont acceptées dans `src-tauri/.cargo/audit.toml` : elles visent `zbus` 4 et `zvariant` 4, cités dans `Cargo.lock` mais jamais compilés. Neuf avertissements signalent des bibliothèques qui ne sont plus entretenues (`chrono`, `zvariant`, `instant`…), presque toutes amenées par Tauri : à surveiller.

### Limites, en plus de celles du sprint 3
- **Les règles ne couvrent que l'outil `Bash` de Claude.** Un autre outil qui lance des commandes, comme PowerShell sous Windows, n'est pas concerné.
- **Une clé de moins de 12 caractères** n'est pas masquée dans la réponse d'un service.
- **Sous Windows**, les droits du dossier des données sont ceux du dossier de l'utilisateur ; rien n'y a été vérifié.
- **Après un plantage**, les programmes restés actifs ne sont arrêtés que sous Linux.
- **Toujours pas essayés :** le vrai Claude, l'API Claude et les autres services réels, les trousseaux de Windows et de macOS.

## Détail au moment de l'audit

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

**Mise à jour (sprint 6) :** `sqlx` 0.9 et SQLite à jour ; ces deux exceptions ont disparu.

### Autres points
- Les instructions sont passées en argument ; un texte commençant par `-` pourrait être lu comme une option (moyenne) [Hypothèse].
- Le module `shell:default` de Tauri est autorisé sans être utilisé côté interface [Lu] : à retirer.

## Mesures prioritaires
1. S1, S2, S3 avant tout usage réel.
2. S4 et S8 avant de distribuer un binaire.
3. S5 et S6 avec le nouveau moteur.
