# Platine

Ta musique, rangée sur ton PC, dans une appli à toi : albums, artistes, favoris, playlists. Sans compte, sans pub, sans internet.

**[Télécharger Platine pour Windows](https://github.com/hidzaoihgfr/platine/releases/latest/download/Platine-setup.exe)**. Windows prévient que l'appli n'est pas signée : « Informations complémentaires », puis « Exécuter quand même ».

« Platine » est un nom provisoire.

## Ce qu'elle fait

- **Choisis un dossier**, ou dépose-le sur la fenêtre. Les fichiers sont seulement lus, jamais modifiés.
- **Formats :** MP3, AAC (M4A), FLAC, Ogg, Opus et WAV. Les autres (WMA, AIFF, Apple Lossless…) sont comptés dans les réglages.
- **Une nouvelle musique apparaît toute seule** : au lancement, et en revenant dans la fenêtre.
- **Un fichier renommé ou déplacé** garde ses favoris et ses playlists. Un disque débranché aussi.
- **Les chansons d'osu!** : ajoute le dossier `Songs`. Chaque chanson arrive avec son titre et son image, sans les bruitages.
- **Au clavier :** Espace, Ctrl + flèches, Ctrl + F… La liste est dans les réglages. Les touches de musique marchent aussi.

## Comment c'est fait

| Dossier | Rôle |
|---|---|
| `coeur/` | Rust, sans fenêtre : dossiers, étiquettes, pochettes, SQLite, envoi des morceaux. Servira aussi à l'iPhone. |
| `src/` | L'écran : React et TypeScript, dans le verre de Pulse. |
| `src-tauri/` | La fenêtre Windows (Tauri 2) et l'installateur. |
| `essais/` | Les essais qui pilotent l'appli comme quelqu'un devant son PC. |

Tes données sont dans `%APPDATA%\app.musique.bureau` : la bibliothèque, les pochettes réduites, et `erreurs.txt` s'il y a eu un problème. Ce nom ne dépend pas de celui de l'appli : la renommer ne fera rien perdre.

## Essayer et construire

```powershell
npm install
npm run app:dev      # l'appli, qui se met à jour pendant qu'on la modifie
npm run app:build    # l'installateur, dans target\release\bundle\nsis

npm test             # la file, la recherche, le rangement
cargo test -p coeur  # de vrais fichiers, et tout ce qui peut leur arriver
npm run build; cargo build -p coeur --examples; node essais/ecran.mjs   # l'écran entier
```

Sur GitHub, chaque envoi est compilé et essayé sur un vrai Windows, et l'installateur est joint au résultat.
