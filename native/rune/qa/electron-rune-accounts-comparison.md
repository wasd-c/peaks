# Comparaison Windows : Comptes Electron et Rune

Mesure diagnostique le 17 décembre 2026, exécutée hors du bureau interactif. Trois lancements alternés par variante et cinq relevés chacun entre 4,4 et 5,8 s après lancement. Même sonde Windows de **tout le Job Object** (processus racine et descendants), même boîte de contenu 1080 x 680, trois comptes fictifs, le premier actif, écran Comptes en français. Aucune hypothèse de GPU ou de latence écran ; le rendu des deux moteurs reste différent. Les trois runs Electron ont vérifié l’état de la grille, l’art chargé et le profil Chromium hors connexion, sans action native ni tentative de requête externe signalée. La fenêtre est rendue sur un bureau jetable que Windows ne bascule jamais vers l’utilisateur.

| Variante | Commit privé médian | Étendue des médianes par run | Working set total médian | Processus vus |
| --- | ---: | ---: | ---: | ---: |
| Chromium / Electron 43.7.2, renderer actif de Peaks + preload | 439,3 Mio | 433,3–440,1 Mio | 513,7 Mio | 4 |
| Rune release, moteur par défaut | 186,5 Mio | 186,1–186,5 Mio | 156,7 Mio | 2 |
| Même Rune release, mode CPU optionnel | 20,8 Mio | 20,5–20,9 Mio | 56,9 Mio | 2 |

Dans ce cas, le commit privé est **57,6 % inférieur** avec Rune par défaut et **95,3 % inférieur** avec l’option CPU. Le working set total peut compter des pages partagées dans plusieurs processus. Ces colonnes ne sont ni additives entre elles, ni la RAM privée résidente habituellement vue dans le Gestionnaire des tâches, ni un verdict sur la consommation avec PeaksBridge, Riot, Discord, Patchright, tray ou installation. Le petit intervalle stable (0 à une unité de comptage CPU entre les points) ne permet pas de classer l’usage CPU en activité. Aucun test de FPS en jeu, de latence écran ou de coût du presse-papiers dans ces données.

Electron en mode laboratoire utilise le vrai preload compilé et le vrai renderer, mais un main isolé et un répondeur synthétique, sans updater, processus Python ni vrai compte. La grille stable arrive 1 612–1 934 ms après l’entrée dans le main Electron, avec une navigation DOM synthétique hors bureau actif depuis le profil ouvert par défaut. Ne pas comparer ce marqueur aux soumissions de frame Rune. Le binaire Rune release mesuré est la copie `8D5F029E...`, avant les derniers ajouts aux écrans ; la compilation debug d’intégration est distincte. Le mode CPU n’est pas devenu le défaut.

Données et lanceur reproductible dans le répertoire de travail ignoré `native/rune/target/win-preview-a931/electron-active-lab` : `observe-comparable-private.ps1`, `run-*/observed-common.json`, `comparison-summary.json`. Le runtime Electron provient de l’archive versionnée déjà en cache, dont SHA-256 concorde avec le manifeste du package ; le renderer et le preload partent du checkout actif attesté. À la fin des tests aucune instance de mesure ne restait. L’aperçu visible et l’Electron installé sont restés distincts et intacts.
