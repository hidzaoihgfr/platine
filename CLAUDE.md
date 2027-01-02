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
- `coeur/` ne connaît ni la fenêtre ni Windows. Tout ce que l'écran demande passe par `Core::call`.
- Changer ce qui est lu dans les fichiers : augmenter `READER` dans `coeur/src/scan.rs`, pour que tout soit relu.
- Changer la base : ajouter une étape à `STEPS` dans `coeur/src/db.rs`, sans toucher aux précédentes.
- La musique arrive à l'écran par l'adresse `musique:`, par bouts d'un méga-octet (`coeur/src/media.rs`). Dans les essais, le même code répond sous `/musique`.
- Dans une longue liste, seules les lignes visibles existent (`TrackList.tsx`). Un essai avec 150 morceaux y veille : vingt ne montrent rien.
- `essais/ecran.mjs` tourne en trois parties, ensemble. Une seule : `node essais/ecran.mjs @lecture`. Un seul essai : un mot de son nom.
- Une copie de la bibliothèque se refait chaque jour (`db::keep_copy`) et prend la place de l'autre si elle est abîmée.
- Deux lecteurs se relaient dans `src/lib/player.ts` : le suivant se prépare vingt secondes avant la fin.
- `.glass` sans flou pour ce qui ne bouge pas ; le vrai flou est réservé à ce qui passe devant autre chose.
- Publier : un envoi sur `main` dont le message commence par « Publier », avec le numéro changé dans `package.json` et `NOUVEAUTES.md`. Seulement quand on le demande.

## L'iPhone
- Le PC : `coeur/src/phone.rs` (inviter, reconnaître, oublier), `server.rs` (la porte, port 4533), `proof.rs` (les signatures). L'appli refait les mêmes calculs dans `iphone/Sources/App/Proof.swift` : des valeurs communes sont vérifiées des deux côtés.
- Un iPhone ne peut demander que ce que liste `ALLOWED` dans `server.rs`. Il ne voit jamais les dossiers du PC.
- `iphone/Sources/Modele/` : la logique, sans écran ni son, vérifiable sous Linux. Les mêmes règles que `src/lib/library.ts` et `queue.ts` : changer l'un, c'est changer l'autre.
- Un morceau arrive du PC en entier, et se joue dès ses premiers octets (`Incoming` et `Loader`) : 0,2 s du doigt au son. Donner l'adresse du PC au lecteur d'Apple pouvait prendre plus d'une seconde en MP3 ; cela ne sert plus que pour les fichiers de plus de 120 Mo.
- L'iPhone ne lit pas l'Ogg Vorbis (mesuré sur iOS 26.5) : `VorbisWave` le lui présente comme un WAV, décodé au vol.
- iOS ouvre parfois l'appli avant le premier déverrouillage qui suit un redémarrage : rien n'est alors lisible. `Everything` ne naît qu'après (`Disk.isClosed`, `Door`), sinon elle se croirait neuve et écraserait tout.
- Ce que l'iPhone a écrit doit rester lisible par la version suivante : un champ nouveau est toujours facultatif (`OldFilesTests`).
- Une panne pendant la pause ne relance jamais la musique, ni sur l'iPhone ni sur le PC.
- Ce que l'on change loin du PC attend dans `changements.json` et se voit déjà. Un morceau téléchargé que le PC ne montre plus reste sur l'iPhone.
- iOS 16 au minimum. Le vrai verre d'Apple sert à partir d'iOS 26, seulement pour ce qui flotte.
- Il n'y a pas de Mac : tout se compile et s'essaie sur GitHub (`.github/workflows/iphone.yml`), avec des photos dans le journal. Un message d'envoi qui contient « [mesure] » ne fait que chronométrer la lecture. Les Mac récents y manquent souvent : les essais passent sur `macos-26-intel`. Ces machines sont débordées : lire les lignes `MACHINE` du journal avant d'accuser l'appli d'être lente.
- Le fichier d'un passage déjà réussi se met en ligne sans rien refaire : `gh workflow run iphone.yml -f passage=<numéro>`. Là aussi, seulement quand on le demande.
- D'où vient un morceau : `Link.source` (le PC s'il est là, sa copie en ligne sinon). Ne jamais faire attendre le PC à quelqu'un qui est loin de chez lui.
- L'appli n'est pas signée : la personne la signe avec son identifiant Apple gratuit, valable sept jours et renouvelé par l'outil du PC. L'identifiant `app.musique.iphone` ne change pas non plus.

## Les nouvelles versions
- `coeur/src/news.rs` lit la dernière version publiée sur GitHub, télécharge l'installateur et vérifie son empreinte. Il désigne le projet par son numéro, pas par son nom : le projet et le compte peuvent changer de nom. `src-tauri/src/update.rs` l'installe : sur demande, fenêtre fermée depuis trois minutes si personne n'écoute, ou en quittant.
- Les Platine déjà installés cherchent `Platine-setup.exe` et `Platine.ipa` sous ces noms, dans la dernière version : ne jamais les renommer. Une version se publie entière, avec les deux, et `altstore.json`.
- Les deux essais ratés d'une même version arrêtent les tentatives (note `update_tried`).
- Le PC se met à jour tout seul, l'iPhone non : le PC doit toujours comprendre les applis iPhone d'avant.
- Apple ne laisse pas une appli signée gratuitement se remplacer : l'iPhone dit sa version (en-tête `Platine`), le PC prépare le fichier pour Sideloadly. L'appli prévient aussi deux jours avant la fin de sa signature (`Signature.swift`).
- AltStore, lui, sait la mettre à jour depuis l'iPhone : il lit `altstore.json`, que `iphone/altstore.py` écrit à chaque publication. Il refuse une appli qui demande plus que ce que dit sa fiche.

## Les liens YouTube
- `coeur/src/link/` : `what.rs` (comprendre le lien et le titre), `tools.rs` (yt-dlp et Deno, pris sur leur page officielle, jamais dans Platine), `sound.rs` (AAC vers MP3), `mod.rs` (le reste).
- Les longues listes respirent entre deux sons (`BREATH`) : YouTube tolère environ 300 vidéos par heure, puis ne donne plus rien. Une panne qui attend aussi les suivants (`Trouble::Halt`) les arrête tous.
- De ce que la personne colle, seul le numéro de la vidéo est gardé. Un fichier déjà là n'est jamais remplacé.
- Les essais ont un faux yt-dlp, `coeur/examples/faux_lecteur.rs`, et le vrai Windows essaie le vrai avec un film libre de droits. Aucune œuvre protégée dans les essais.

## La copie en ligne
- `coeur/src/web/` : `mod.rs` (quoi envoyer, et dans quel ordre), `s3.rs` (ranger, effacer, signer), `b2.rs` (l'espace et les clés chez Backblaze). L'iPhone refait les signatures dans `iphone/Sources/Modele/Signed.swift` : mêmes exemples vérifiés des deux côtés.
- Jamais plus que la place gratuite (`LIMIT`), et jamais toucher à un fichier dont le nom ne commence pas par `OURS`.
- La clé de la personne reste sur son PC, fermée par Windows (`src-tauri/src/vault.rs`). Chaque iPhone a la sienne, qui ne sait que lire ; il la demande sur `/web`, chiffrée pour lui.
- Les essais ont un faux hébergeur, qui refait chaque signature et refuse ce que le vrai refuserait : `coeur/examples/hebergeur.rs`.
- Ce que l'iPhone change loin du PC attend son retour : rien ne s'écrit en ligne depuis l'iPhone.
