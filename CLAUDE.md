# Pour Claude

## Réponses
- Le moins de mots possible. Quand « oui » ou « non » et quelques mots suffisent, s'arrêter là.
- N'en dire plus que si c'est demandé, ou s'il y a un choix à faire, un risque ou un problème à signaler.

## Style
- Toujours du verre (« glace »), toujours sombre : noir et blanc, reflets et liserés lumineux, comme Pulse et GlassDesk. La couleur ne vient que des pochettes.
- L'appli tutoie.

## Règles
- Ne jamais modifier, déplacer ni supprimer un fichier de musique.
- Un morceau qui disparaît est caché, jamais effacé : favoris et playlists doivent survivre à un disque débranché.
- L'identifiant `app.musique.bureau` ne change pas, même si l'appli change de nom : c'est lui qui retrouve la bibliothèque.

## Technique
- `coeur/` ne connaît ni la fenêtre ni Windows : l'iPhone s'en servira aussi. Tout ce que l'écran demande passe par `Core::call`.
- Changer ce qui est lu dans les fichiers : augmenter `READER` dans `coeur/src/scan.rs`, pour que tout soit relu.
- Changer la base : ajouter une étape à `STEPS` dans `coeur/src/db.rs`, sans toucher aux précédentes.
- La musique arrive à l'écran par l'adresse `musique:`, par bouts d'un méga-octet (`coeur/src/media.rs`). Dans les essais, le même code répond sous `/musique`.
- Deux lecteurs se relaient dans `src/lib/player.ts` : le suivant se prépare vingt secondes avant la fin.
- `.glass` sans flou pour ce qui ne bouge pas ; le vrai flou est réservé à ce qui passe devant autre chose.
- Publier : un envoi sur `main` dont le message commence par « Publier », avec le numéro changé dans `package.json` et `NOUVEAUTES.md`. Seulement quand on le demande.

## Prochaines étapes
1. L'iPhone : un serveur sur le réseau de la maison, un QR code dans les réglages, des appareils autorisés un par un.
2. L'appli iPhone, en Swift, compilée sur GitHub : il n'y a pas de Mac.
