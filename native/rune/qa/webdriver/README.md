# Test WebDriver local pour Rune

Ce paquet Windows x64 est indépendant de PeaksBridge. Le seul test charge une
page fixe en mémoire dans un profil temporaire de Chrome et vérifie son titre.
Il ne reçoit aucune URL ni aucun profil en entrée. Il ne valide ni une connexion
Riot ni une opération sur le coffre. Chrome peut générer son trafic habituel.

Le lanceur Python vérifie les empreintes des deux exécutables, démarre le
ChromeDriver du paquet et confirme que ce processus écoute en local. Il envoie
une commande JSON fixe au programme Rust par son entrée standard et ferme le
flux. Rust crée et ferme une session de test et renvoie seulement un verdict.
Un autre identifiant, une sortie supplémentaire ou un code de sortie non nul
invalide le test. Les deux exécutables QA sont exclus des paquets produit.

## Vérification depuis la racine du dépôt

Le test est prévu pour Chrome et ChromeDriver 159.0.8154.112 sur Windows x64.
Il utilise l'archive du pilote déjà présente dans le laboratoire local.
Après mise à jour de Chrome, la version du pilote, les empreintes et le test
doivent être revus ensemble. Aucun téléchargement automatique.

```powershell
$env:CARGO_TARGET_DIR = "$PWD\native\rune\target\webdriver-qa"
$manifest = "native/rune/qa/webdriver/Cargo.toml"
cargo test --manifest-path $manifest --locked
cargo build --manifest-path $manifest --release --locked
.venv\Scripts\python.exe -B native/rune/qa/webdriver/package_check.py
& "$env:CARGO_TARGET_DIR\package\PeaksWebDriverQA.exe" --check-local-page
```

Le build exige un dossier de sortie libre et l'environnement Python Rune
avec PyInstaller et psutil. Pour répéter le test sur le paquet existant,
seule la dernière commande est nécessaire après définition de CARGO_TARGET_DIR.

Sur ce PC, le paquet autonome fait 46 351 332 octets, dont 24 803 840 pour
ChromeDriver et 207 872 pour le programme Rust. Il contient son propre
environnement Python et les notices du pilote. Ce total ne mesure pas
la taille d'une distribution Peaks intégrée.
