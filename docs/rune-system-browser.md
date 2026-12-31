# Rune Windows avec navigateur système

Le bridge Rune démarre sans navigateur. Les opérations web utilisent le petit
helper Rust `peaks-webdriver.exe` (0.1.0) avec Edge Stable, puis
Chrome Stable si Edge est absent des emplacements Windows standard. Chaque
ouverture utilise un profil temporaire vide et distinct. Aucun nouvel essai sur
un autre navigateur après le démarrage de la connexion. Sans navigateur pris en
charge, le bridge signale une erreur à la demande. Aucun téléchargement
automatique de navigateur ou de pilote.

La fenêtre interactive conserve les services réseau et les mises à jour de
composants du navigateur. Les options de réduction des services en arrière-plan
sont réservées au test sans fenêtre. La synchronisation et les extensions restent
désactivées dans le profil temporaire. Le lancement désactive
`AutomationControlled` : Chrome l'active quand la session écoute le protocole
DevTools, ce qui expose `navigator.webdriver = true` et déclenche le captcha et
le refus des identifiants côté Riot. Le helper n'automatise aucune saisie de
formulaire ; la connexion reste entièrement effectuée par l'utilisateur. Une
vérification sans saisie peut confirmer la redirection vers le domaine de
connexion Riot, mais seule une connexion effectuée par l'utilisateur permet de
valider le parcours complet.

Pour une nouvelle connexion, `launch` reçoit le paramètre `start_origin`.
Le navigateur ouvre directement la racine HTTPS du compte. Le helper suit les
onglets de ce profil, y compris si l’utilisateur ferme le premier onglet pendant
la récupération du compte. Il ne transmet au bridge ni titre ni URL de
redirection. Il attend le retour sur le site du compte pour consulter les
cookies. Pour restaurer une session MFA existante, la fenêtre démarre sur une
page vide afin de charger la session avant la navigation.

Toute la logique d'authentification Riot reste en Python dans
`src/peaks/adapters/riot/browser_login.py` : liste blanche des cookies SSO,
complétion CSRF (`a12l-csrf-prod`), session compte/MFA, annulation, expiration,
fermeture de fenêtre, interrogation des cookies et erreurs stables sans détail
sensible. Le helper parle un protocole JSON-lines étroit sur stdin/stdout
(`launch`, `navigate`, `cookies`, `add_cookies`, `state`, `wait`, `set_content`,
`title`, `new_page`, `close`), lance le navigateur choisi avec
`--remote-debugging-port=0` et un profil temporaire, puis se connecte au CDP en
boucle locale. Il n'évalue aucun script dans la page.

Le lanceur `Peaks Rune DEV.cmd` utilise le même pilote système que la version
distribuée. Il ne nécessite ni Patchright ni installation de Chromium.

## Construire depuis une copie propre sous Windows x64

```powershell
uv sync --locked --no-default-groups --group rune --no-install-project
cargo build --release --locked --manifest-path native/rune/webdriver/Cargo.toml
.venv\Scripts\python.exe -B -m scripts.build_rune_runtime --smoke-browser
cargo build --release --locked --manifest-path native/rune/Cargo.toml --bin peaks-rune
.venv\Scripts\python.exe -B -m scripts.stage_rune_windows --stage
```

Le crate `native/rune/webdriver` n'utilise que `serde_json` et se compile sans
`unsafe`. Ses tests unitaires se lancent avec
`cargo test --offline --locked --manifest-path native/rune/webdriver/Cargo.toml`
(négociation WebSocket, réponses tardives, redirections, suivi des onglets, découverte
de navigateur sans repli, validation du profil et des cookies, codes d'erreur).
`packaging/PeaksBridge.spec` exige l'exécutable release du helper et l'ajoute à
`_internal/peaks-webdriver.exe` pour la cible Rune.

Le test optionnel `--smoke-browser` ouvre une page en mémoire dans le navigateur
installé en mode sans fenêtre. La vérification de l'état verrouillé en démo est
systématique. Les destinations `build/rune-runtime` et `release/rune-preview`
doivent être libres. Le script de staging utilise la sortie Cargo par défaut
`native/rune/target/release/peaks-rune.exe`. Le chemin avec `--target` diffère.

Un simple `uv sync` sélectionne les groupes `dev` et `rune`. Seule la construction
historique d’Electron demande explicitement le groupe `electron`.
Le point d'entrée `packaging/rune_bridge_entrypoint.py` sélectionne le navigateur
système avant d'initialiser le service. Le runtime Rune ne contient ni Playwright,
ni Node, ni Chrome, ni Edge, ni FFmpeg, ni Patchright. Le manifeste système
contient exactement `browser.mode=system`, `browser.driver=peaks-webdriver` et
`browser.driverVersion=0.1.0`. Le contrôle du paquet Windows vérifie ce manifeste,
la présence du helper, l'absence de fichiers Playwright/Patchright/Node et de
navigateur embarqué, ainsi que l'absence de liens/jonctions.

Le seam QA Playwright `scripts/system_playwright_fixture_candidate.py` reste
disponible séparément pour ses tests avec doubles ; il n'est plus utilisé par le
runtime Rune ni installé par le groupe `rune`.

## Mesure sur Windows

Les deux previews comparés incluent le même exécutable d'interface
`PeaksRunePreview.exe` de 82 739 712 octets et les mêmes ressources de marque.
Seul le backend gelé change : l'ancien preview embarquait Playwright 1.66.0 avec
Node, le nouveau embarque le bridge sans Python navigateur et le helper Rust.

| Contenu décompressé | Octets |
|---|---:|
| Backend Rune avec Playwright (ancien preview) | 160 859 643 |
| Backend Rune avec helper Rust (42 319 696 : bridge 41 948 496 + helper 371 200) | 42 319 696 |
| Économie sur le backend | 118 539 947 |
| Preview Rune avec Playwright (ancien) | 244 164 953 |
| Preview Rune avec helper Rust (nouveau) | 125 625 035 |
| Économie sur le preview | 118 539 918 (113,05 MiB, 48,55 %) |

Le nouveau preview fait **119,81 MiB** (`release/rune-preview`, 262 fichiers ;
`build/rune-runtime` : 259 fichiers et 42 319 898 octets avec son manifeste).
SHA-256 du `PeaksBridge.exe` gelé :
`ffc9286ff14112477948df900821eb216e121ad4ef9518e751e931fa2d30ac05`.
L'inventaire du preview est dans `build/rune-storage.json`. L'ancien dossier
installé d'Electron 0.7.6 fait 1 072 240 222 octets ; l'écart avec le preview
inclut le changement d'interface et les différences de couverture fonctionnelle.
Ces mesures sont des octets logiques décompressés, pas la taille d'un installateur
ni l'usage mémoire.

Le gel `--smoke-browser` du worker a validé le handshake démo puis une page mémoire
sans fenêtre sur Chrome (`System browser OK (chrome)`). Aucun test de connexion
Riot, de gestion de compte ou de MFA réel n'est exécuté par ce smoke. La preview
native reste indépendante du bridge en mode produit. Les tailles ne préjugent ni
du téléchargement de l'installateur ni de l'usage mémoire.
