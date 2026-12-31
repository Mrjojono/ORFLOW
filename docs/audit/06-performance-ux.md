# 06 — Performance et UX

## Mesures

| Mesure | Résultat | Méthode |
|---|---|---|
| Canvas à 50, 100, 250, 500 nœuds | Voir [02](02-workflow-canvas.md) | Exécuté |
| Compilation TypeScript | 0 erreur | Exécuté |
| Tests frontend d'origine | 64 sur 64 | Exécuté |
| Tests Rust d'origine | 41 sur 41 | Exécuté |
| Script principal | 687 Ko (207 Ko compressé), un seul bloc | Exécuté |
| Feuille de style | 81 Ko (13,5 Ko compressé) | Exécuté |
| Ouverture de la fenêtre | 1,6 s | Exécuté sur la session réelle, version de développement, une mesure |
| Interface affichée | 2,9 s | Idem |
| Mémoire au repos | environ 305 Mo (127 application, 157 + 21 WebKit) | Idem, projet ouvert sans workflow |

**Mise à jour (sprint 0).** Pendant l'audit, la fenêtre était restée blanche sur un écran virtuel. Lancée sur la session réelle, l'application s'affiche normalement : le défaut venait de l'environnement de test. La version de développement est plus lente que celle qui sera distribuée.

L'ouverture d'un workflow de 100 nœuds prend environ 0,2 s, et 0,85 s pour 500, dans Chromium, disposition déjà calculée.

## Problèmes

### U1 — Le journal d'erreurs est toujours vide sous Linux (élevée) [Exécuté + Lu] — corrigé au sprint 2
L'application lit `agentflow.log` (`error_log.rs:25`), alors que le module de journalisation écrit dans un fichier au nom du produit, `AgentFlow.log`. Linux distingue les majuscules.
Confirmé au lancement : seul `logs/AgentFlow.log` est créé.

### U2 — Ctrl+R lance sans aucune vérification (élevée) [Lu]
Le bouton Run valide le pipeline puis demande les entrées et montre le coût (`TopBar.tsx:94-135`). Le raccourci appelle directement `startRun` avec des entrées vides (`useKeyboardShortcuts.ts:38-53`) : pas de validation, pas de confirmation, `{input.x}` non remplacé. Le même raccourci, pressé pendant une exécution, l'annule sans demander.

### U3 — Navigation inadaptée à la cible (élevée) [Lu]
Tout passe par un tiroir de 384 px qui affiche un seul des dix panneaux (`SidePanel.tsx`), piloté par une barre basse de 32 px. On ne peut pas voir la configuration d'un nœud et ses logs ensemble. Aucune place pour cinq modules.

### U4 — Recharger la fenêtre fait perdre l'exécution (moyenne) [Lu] — corrigé au sprint 6
`get_run_state` existe dans Rust et dans `tauri.ts`, mais n'est appelé nulle part. L'exécution continue sans que l'interface le sache.

### U5 — Thème et accessibilité (moyenne) [Exécuté : comptages]
| Constat | Nombre |
|---|---:|
| Classes de couleur `zinc` / `violet` écrites en dur | 918 |
| Utilisations de variables CSS dans les composants | 15 |
| Boutons | 110 |
| Attributs `aria-label` | 2 |
| Textes de 9 à 11 px | 96 |

Le passage à dark-n8n demande donc de vrais composants, pas un simple changement de palette. Environ 300 lignes de CSS pour un thème clair inaccessible restent dans `globals.css`.

### U6 — États d'interface irréguliers (moyenne) [Lu]
Plusieurs erreurs sont avalées : création de pipeline (`pipelineStore.ts`, `catch { // ignore }`), projets récents, réglages. Trois confirmations utilisent la fenêtre système `confirm()`.

### U9 — « No pipelines yet » alors qu'il y en a (moyenne) [Exécuté] — corrigé au sprint 1
À l'ouverture d'un projet contenant un workflow, l'écran central annonce qu'il n'y en a aucun. `Canvas.tsx:833` lit la liste une seule fois, sans s'y abonner, avant qu'elle soit chargée. Trouvé au lancement réel (sprint 0), corrigé en 1.2.6.

### U7 — Modifications de nœud faciles à perdre (moyenne) [Lu] — corrigé aux sprints 1 et 4
Il faut cliquer sur « Apply Changes », puis sauvegarder. Changer de nœud entre les deux abandonne la saisie.

### U8 — Code sans effet (faible) [Lu]
`incrementRunCount` n'est jamais appelé, donc la découverte progressive du mode avancé ne se déclenche pas. `formatCost` est défini dans cinq fichiers. La liste des modèles Claude est figée dans le code.

## Plan de modernisation
1. Variables de design et composants de base, **avant** tout nouvel écran.
2. Barre latérale à cinq modules, panneaux redimensionnables.
3. Un seul chemin de lancement, quel que soit le bouton ou le raccourci.
4. États vide, chargement et erreur communs.
5. Vert d'accent distinct du vert « succès », et état toujours doublé d'une icône ou d'un texte.

Ces points sont repris dans le sprint 4 (et 2.2.7, 3.2.6 pour les plus urgents).
