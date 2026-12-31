# Reader produit : contrôle statique des arbres Rune headless

Le test Rust (`product_bridge_tests.rs`) possède l’interface et le pair NDJSON
**synthétique**. Son stdout UTF-8 contient des lignes `PEAKS_READER_A11Y` et
le verdict du test. Le vérificateur indépendant lit ces résultats sans lancer
Rune ni regarder de captures. Il ne consulte ni profil réel, ni Riot, ni
presse-papiers, ni réseau.

```powershell
python -B native/rune/qa/verify-product-reader-tree.py native/rune/target/win-preview-a931/report-mixed-parity-66b0bc8e0e684cb68e4dff372845a181/product-reader.log
```

Cette preuve locale correspond au lot Windows de 156 tests Rust verts
(18 décembre 2026), avec `PEAKS_TEST_DUMP_READ_TREES=1`, les features
`qa-product-reader-headless,qa-product-boot-tests` et `--test-threads=1
--nocapture`. Le vérificateur vérifie les scènes d'historique et de rapport,
sans compter les autres arbres du lot. En CI, utiliser le stdout UTF-8 d'un
nouveau lot synthétique. Aucun build ou exécutable additionnel requis.

## Ce que les 21 points vérifient

- Libellés et rôles EN/FR/KO, statut « live-polite », vrais boutons nommés,
  focus d’accessibilité unique sur la bonne cible et retrait de l’ancienne
  route. Le compte A du NDJSON est actif et anonyme (« Compte 1 • actif »).
- Coffre KO et confidentialité après ACK tardif : aucune ancienne action
  exposée ; erreur de service récupérable avec focus sur le titre stable.
- Historique initial, pile de retour, pagination **8+1** et réouverture de la
  première page : ordre exact et report de focus sur la ligne d’origine.
  La ligne Ascent omet la durée absente, contrairement au vrai zéro d’Abyss.
- Rapport chargé, indisponible, en attente et retours sans résidu. Le rapport
  Split affiche « Équipe 2 • 0 » pour la liste explicitement vide, mais aucun
  « 0 » pour les équipes 3 et 4 où les joueurs sont absents ou nuls.
- Même libellé typé sur la liste et dans les rapports VALORANT, LoL et TFT :
  le zéro explicite demeure, la durée absente est omise, le format inconnu
  n'invente ni carte ni résultat. La chronologie du rapport VAL s'ouvre et
  se ferme sur l'état courant. Sur les 14 cadres du scoreboard VAL, la
  géométrie relative face à l'aperçu de référence conservé reste à 0 pt
  d'écart (`geometry.json` dans le même dossier de preuve).

Ces preuves portent sur **l’arbre logique d’accessibilité** ; elles ne
contiennent pas `focusVisible` et ne prouvent pas le contraste du contour en
pixels ni le comportement Win32/IME. Le gate clavier/pointeur complet de
l’indicateur de focus, la lecture longue des notes de version et la recette
en VM signée sont séparés. Les tests Reader ne rendent pas le produit normal
démarrable.
