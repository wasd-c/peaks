# Ajouter une fonctionnalité à Peaks Rune

Ce guide concerne la worktree de portage, pas le Peaks Electron installé. Le mode normal de l’exécutable de prévisualisation reste synthétique. Un scénario qui passe ici ne démontre ni l’accès au vrai client Riot, ni la migration d’un coffre, ni l’installation d’une mise à jour.

## Où mettre quoi

| Couche | Responsabilité | Exemple |
| --- | --- | --- |
| Vue | Rendu, navigation clavier et états accessibles ; pas d’accès OS ni de décision d’autorité. | account_editor_ui.rs, account_detail_view.rs, preview_release_reference.rs |
| Flux d’écran | Un état de brouillon et des transitions locales ; envoie un ticket, attends l’ACK, ignore les réponses obsolètes. | account_edit_flow.rs |
| Contrat | Données typées, conversion vers une commande existante, validation d’une réponse sans modifier l’affichage. | preview_account_edit.rs |
| Simulation | Jeux de données contrôlés et réponses du faux pair. Un scénario doit rester distinct des dossiers de production. | preview_account_edit_peer.rs, preview_accounts.rs (Population) |
| Ressource | Catalogue d’assets versionnés ; décoder seulement les éléments que l’écran peut montrer. | preview_portrait_catalog.rs et son générateur |
| Démarrage | Parse un scénario isolé, choisit ses fixtures puis instancie le shell. | preview_mode.rs, preview_boot.rs, FixtureBoot dans demo_search.rs |
| Shell | Route, epochs de coffre et commandes ; composition de la fenêtre et ordre des overlays séparés. | main.rs, preview_workspace.rs, windows_shell.rs |
| Validation | Test du contrat puis du flux, puis scénario Windows headless sur SHA figé si nécessaire. | native/rune/qa/ |

## Ajouter un parcours

1. **Lire ce que fait Electron.** Relever la commande exacte, les clés JSON, le contexte d’autorisation, et les transitions qui ont une incidence utilisateur. Lier le code ou le test de référence dans le module. Si le comportement dépend d’un état inconnu, ne pas fabriquer de résultat.
2. **Isoler le contrat.** Préférer un modèle pur et quelques types privés. Ne pas introduire une nouvelle commande uniquement pour la démo si l’existante suffit. La vue ne devient pas l’autorité sur une réponse.
3. **Brancher verticalement.** Vue → flux → ticket → codec/bridge → projection → ACK. Pour un parcours natif, garder un adaptateur séparé du sidecar. Créer le plus petit branchement de route possible ; ne pas ajouter de logique de domaine à main.
4. **Couvrir l’échec avant le succès.** Au minimum : erreur, annulation et ACK retardé, double clic, verrouillage et changement de confidentialité pendant le travail. Valider compte + ticket + epoch, vider brouillon et rendu protégé au verrou et ne jamais conserver une réponse devenue périmée.
5. **Comparer des états identiques.** Déclarer taille, DPI, locale, motion et fixture, puis vérifier l’arbre et les données avant de comparer les pixels. Un écart Δ>8 n’est pas à lui seul un échec produit, et une capture n’est pas un test de comportement. Conserver les différences explicites (presse-papiers, appels système, intégration Riot).
6. **Ne pas introduire de régression de coût.** Décoder les images hors du rendu, borner tailles/page, et ne jamais invalider une frame quand rien n’a changé. Comparer les processus et les réglages réellement identiques ; distinguer la démo du sidecar et de Chromium/Patchright actifs.

Pour les recettes nommées, conserver le SHA-256 du binaire debug figé. Ne jamais supposer que les options headless fonctionnent sur un exécutable release sans la feature d’outillage.

## Frontière entre aperçu, QA et distribution

L'[inventaire natif QA](../native/rune/qa/native-qa-contract.json) référence les options examinées et les exclusions de distribution. Le contrôle `python -B -m unittest discover -s tests -p test_rune_native_qa_contract.py` ne lit que les sources, le manifeste Cargo, l'inventaire et ce guide. Il ne lance aucune recette.

- Les quatre modes isolés de `preview_mode.rs` démarrent un état fictif et quittent le dispatch avant les préférences persistées et le shell Windows standard. Les options de la simulation de mise à jour restent dans la [recette dédiée](rune-headless-smoke.md). Une note de version de référence n'est pas un flux réseau.
- Les préférences persistées et l'export PNG d'affiche n'écrivent que dans leurs répertoires de labo nommés sous `native/rune/target`. L'affiche exige un build QA Windows (debug ou `qa-native`), le runner headless et ses arguments stricts. La sonde de performance active, aussi réservée au QA Windows, peut ouvrir une fenêtre native : ne jamais relancer sa recette sur le bureau du joueur. Malgré son nom, `--peaks-release-tray-gpu` est une option de benchmark du shell, pas le réglage de distribution par défaut.
- `qa-packaged-bridge` autorise le binaire distinct `peaks-rune-packaged-smoke`, destiné au seul sidecar synthétique d'un labo attesté. `qa-product-reader` autorise `peaks-rune-packaged-reader-smoke`, un diagnostic séparé dont le superviseur fournit les tuyaux ; `qa-product-reader-headless` active uniquement ses contrôles de rendu hors écran. Ni ces binaires ni ces features n'appartiennent au paquet produit. `qa-demo-archive-reader`/`peaks-rune-packaged-demo-archive-smoke` est un autre superviseur de tuyaux fictifs sans lanceur et `qa-product-boot-tests` est réservé aux tests d’entrée produit désactivée. Le labo Windows Sandbox B7 et sa configuration sont exclus du paquet ; le contrat et le filtre de staging couvrent explicitement ces noms. Le défaut Cargo est `preview-ui`. La cible distincte `peaks-rune-product` exige `product-entry` et `product-bridge` sans les defaults et refuse encore tout démarrage ; elle ne permet pas à l'aperçu d'utiliser le vrai chemin de connexion.
- Pour la distribution, ne pas reprendre les features d'outillage QA, le binaire de smoke, les arguments et variables de labo ni copier de captures, recettes ou profils jetables. Cette règle d'assemblage est distincte du fait que certaines options du binaire d'aperçu restent parsables en profil release : le contrôle source ne prouve ni leur absence dans un futur binaire, ni l'absence de fichiers QA dans un installeur.

## Les collisions à éviter maintenant

- **main.rs** concentre encore les transitions globales, le coffre et le branchement du faux pair. Déplacer un flux à la fois, sans déplacer simultanément état du coffre, GPU, shell Windows et mise à jour. Le bootstrap et la configuration sont séparés dans preview_boot.rs et preview_mode.rs. La composition et l'ordre des modales sont dans preview_workspace.rs ; les vues Recherche, Live et Réglages sont séparées (preview_search_view.rs, preview_live_surface.rs, preview_settings_view.rs). Les primitives partagées sont dans preview_widgets.rs, et le message d'attente d'un snapshot dans preview_snapshot_status.rs. Déplacer le cycle de vie du faux pair isolément, sans retoucher le rendu.
- **account_view.rs** reste propriétaire des cartes, compte actif et sélection. Garder édition et sélecteur d’icônes hors de ce fichier ; ne pas créer un deuxième catalogue de comptes modifiable. ID stable ≠ index d’affichage, surtout après premier ajout ou suppression.
- **demo_search.rs** transporte plusieurs commandes et le faux pair. Une nouvelle fixture devrait isoler sa logique de mutation et ne jamais remodeler la liste dans une autre réponse d’état. Exemple : les suppressions restent appliquées lors d’un snap et d’un changement de réglage. Avant un futur adaptateur réel, séparer transport/dispatch et routage des fixtures.
- **Historique A et profil agrégé** partagent le même ACK Activity. N’afficher les neuf entrées locales qu’après la projection de la fixture entière et de l’époque courante ; ne pas raccorder un bouton d’ouverture à un détail non porté. Les listes et images décodées n’ont pas à migrer dans main.rs.
- **Édition, ajout, confidentialité et rapport** partagent le même cycle de vie. Utiliser un unique epoch pour refuser réponses et images tardives, sans effacer un brouillon légitime dans une autre route. Ne pas reporter un succès si la demande n’a pas été confirmée.
- **Générateurs de référence.** Les données communes se dérivent du même jeu de données versionné. Ajouter une scène ciblée vaut mieux que modifier un fixture partagé pour imiter un PNG. La génération du catalogue portraits est vérifiée par node native/rune/qa/generate-portrait-catalog.mjs --check.

## Étape suivante après les premiers écrans

Prioriser le parcours complet sur VM Windows jetable : profil synthétique neuf, installer une ancienne Electron de labo, mettre à jour vers un package Rune de labo ayant les mêmes identifiants validés, puis vérifier paramètres, shell, lancement au redémarrage, données conservées et retour arrière. Vérifier l’authenticité et le refus d’un fichier altéré. Ne jamais faire la recette sur l’installation principale ou publier le package de test. L’environnement doit fournir un véritable bac à sable Windows/libre, un installeur de labo et des moyens de signature de test autorisés ; les doubles de l’updater ne les remplacent pas.

Voir aussi : [recette Windows sans fenêtre](rune-headless-smoke.md), [pont de production typé](rune-production-bridge.md) et [conditions de sortie Electron → Rune](rune-release-gates.md).

Pour une image strictement identique utilisée par plusieurs écrans, référencer des octets statiques partagés, sans changer l’échelle de décodage de chaque vue. Lotus/Ascent/Abyss sont maintenant centralisés dans profile_art/valorant_maps.rs : les douze sites référencent trois statics et les SHA des PNG sont inchangés. Le typage de l’application passe avec Rune épinglé, sans recompilation de distribution. Les ~21,31 Mio de répétitions observées pour ces trois PNG dans l’ancien QA sont une borne de comparaison, pas le gain post-link ; mesurer les octets PE et reprendre les vues #01/#09/#11/#19/#20/#21 sur le prochain build autorisé.
