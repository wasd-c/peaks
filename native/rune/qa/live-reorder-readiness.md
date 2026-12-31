# Réordre local du Live Valorant — recette synthétique

Périmètre : Aperçu Rune, fixture **Valorant Abyss / Compétition**, deux équipes
non périmées, aucun profil ni client Riot. Aucune persistance. Le glisser-
déposer local utilise les événements et la charge typée **internes à Rune**,
jamais le presse-papiers ni le drag OS. Aucun nouveau contrôle pour LoL,
TFT/duos ou match terminé.

- Les clés de ligne attachées aux joueurs ne changent pas pendant un mouvement.
  Les profils et chevrons restent des actions indépendantes. Les stats et
  badges de la ligne suivent son joueur. Les mouvements se limitent à l’équipe.
- Une poignée à points permet de glisser vers une autre rangée de la même
  équipe. Le trait s’affiche avant la cible et ne possède aucune action
  d’accessibilité. Déplacement uniquement sur relâchement valide : un
  simple survol, Échap, un relâchement hors cible ou dans l’autre équipe ne
  modifient pas l’ordre. Le petit fantôme ne contient aucun identifiant.
- Entrée, Espace ou clic sélectionne. Flèches ou Début/Fin déplacent ; la même
  touche d’activation ou un clic place. Échap restaure l’ordre du début du
  déplacement. Réinitialiser apparaît seulement si l’ordre diffère de la
  suggestion et restaure cette suggestion. Annonces polies de position et
  focus sur la même poignée, ou tableau après Reset.
- Changement de roster/partie, snapshot périmé, verrou, profil de
  confidentialité ou sortie du Live : aucune action ni ordre précédent
  applicable. En streamer seul un alias apparaît dans les libellés, et les
  annonces contiennent les numéros de position, jamais l’identité.

Sur un SHA Windows de test figé et explicitement autorisé :

```powershell
python -B native/rune/qa/capture-live-reorder.py --exe <exe-figé> --sha256 <sha256> --out <dossier-neuf-sous-target>
python -B native/rune/qa/capture-streamer-reference.py <exe-figé> <sha256> --out <autre-dossier-sous-target>
python -B native/rune/qa/verify-live-reference-bounds.py <autre-dossier>/captures --aligned
```

Les preuves doivent distinguer les six tests du modèle Rust et les traces
du vrai moteur headless. Le seuil pixel diagnostique n’est pas une parité
Electron exacte. Aucun écran/clipboard réel ne fait partie de cette recette.


## Preuve Windows synthétique avant l’ajout du drag

SHA-256 `045137dad516935be215106b043f0a47db662be9b60163ed914e0517326f0cd0` :
18 points headless (8 clavier, 6 clic, 4 streamer), 5 contrôles de référence
Live et 224 tests d’aperçu passent. La même identité ouvre le bon profil après
déplacement, puis le retour restaure le focus sur la ligne déplacée.
Les colonnes et rangées #17/#18 gardent les dimensions vérifiées; le nouveau
contrôle ajoute une divergence diagnostique de 0,08 / 0,06 point de plein
cadre. Les annonces et le focus ont été observés dans l’arbre Rune, pas dans
un lecteur d’écran Windows en session réelle.


## Glisser-déposer interne : preuve comparative

- Binaire 4DA85ED3B31F48C6A3F6F56FC8D3A10B2D567D2373FF4D0A045D20F73C38FEE2 : 27 points headless, dont 7 drag normal et 2 drag streamer, plus les 18 précédents. Rust : 6 tests ciblés du réducteur. La même recette échoue à la première cible sur 045137DA, qui ne gérait que le clic et le clavier.
- Attendu : ordre inchangé tant que le bouton reste enfoncé, ligne indiquée à la bonne rangée, mouvement même équipe au relâchement, aucun mouvement inter-équipe ou après Échap, puis réinitialisation. Souris et clavier conservent leurs traitements de focus distincts. Aucune poignée sur une scène non supportée, aucun profil ni identifiant brut en streamer.
- Preuves locales sous `native/rune/target/win-preview-a931/live-drag-final-r0rher65/` : `gesture/verification.json`, `gesture/{drag,private-drag}-hover.png` et `painted-drop-indicators.json`. Les deux images synthétiques montrent une ligne de 380 pixels accent sur un pixel, aucun sur les deux lignes voisines. Le marqueur est absent de l’arbre d’accessibilité.
- Ces tests envoient Down/Move/Up/Escape au runtime Rune hors écran. Ils ne valident pas la capture de souris Win32, un transfert de fichier OS, l’IME ou un lecteur d’écran Windows en session réelle.
- Régression visuelle #17/#18 : 5 cas valides, positions de rangées inchangées (310/367/424/481/538, hauteur 56 px), décalages mesurés des métriques entre −3 et +11 px de la référence. Les écarts diagnostiques de plein cadre restent non nuls : 11,55746 % / 9,28342 % des pixels au seuil >8, contre 11,59286 % / 9,31163 % avant le remplacement des flèches par la poignée. Preuves `visual-exact-row/verification.json` et `geometry.json`.
