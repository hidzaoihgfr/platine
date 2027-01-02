# Platine

Ta musique, rangée sur ton PC, dans une appli à toi, et sur ton iPhone : albums, artistes, favoris, playlists. Sans pub ni compte. Internet ne sert qu'aux mises à jour, aux liens que tu ajoutes, et à l'écouter hors de chez toi.

- **[Télécharger Platine pour Windows](https://github.com/hidzaoihgfr/platine/releases/latest/download/Platine-setup.exe)**. Windows prévient que l'appli n'est pas signée : « Informations complémentaires », puis « Exécuter quand même ».
- **[Télécharger Platine pour iPhone](https://github.com/hidzaoihgfr/platine/releases/latest/download/Platine.ipa)**, puis suis [ces étapes](#sur-liphone).

« Platine » est un nom provisoire.

## Ce qu'elle fait

- **Choisis un dossier**, ou dépose-le sur la fenêtre. Les fichiers sont seulement lus, jamais modifiés.
- **Formats :** MP3, AAC (M4A), FLAC, Ogg, Opus et WAV. Les autres (WMA, AIFF, Apple Lossless…) sont comptés dans les réglages.
- **Une nouvelle musique apparaît toute seule** : au lancement, et en revenant dans la fenêtre.
- **Un fichier renommé ou déplacé** garde ses favoris et ses playlists. Un disque débranché aussi.
- **Un lien YouTube** devient un MP3, avec titre, artiste et pochette, rangé dans le sous-dossier `YouTube` de ton premier dossier de musique. La première fois, Platine prend deux outils libres sur leur page officielle, [yt-dlp](https://github.com/yt-dlp/yt-dlp) et [Deno](https://deno.com). YouTube et les artistes n'autorisent pas toujours la copie : n'ajoute que ce que tu as le droit de garder.
- **Sur le PC, elle se met à jour toute seule**, quand tu n'écoutes rien. Cela se coupe dans les réglages.
- **Les chansons d'osu!** : ajoute le dossier `Songs`. Chaque chanson arrive avec son titre et son image, sans les bruitages.
- **Au clavier :** Espace, Ctrl + flèches, Ctrl + F… La liste est dans les réglages. Les touches de musique marchent aussi.

## Sur l'iPhone

C'est gratuit : ton identifiant Apple suffit. Il faut un câble la première fois, et iOS 16 ou plus récent.

1. Sur le PC, installe [Sideloadly](https://sideloadly.io), puis iTunes et iCloud avec les liens de sa page : les versions du Microsoft Store ne conviennent pas.
2. Télécharge **[Platine.ipa](https://github.com/hidzaoihgfr/platine/releases/latest/download/Platine.ipa)**.
3. Branche l'iPhone et touche « Se fier ». Dans Sideloadly, dépose `Platine.ipa`, tape ton identifiant Apple, garde le renouvellement automatique (« automatic app refresh ») activé, puis clique sur « Start ».
4. Sur l'iPhone, active **Réglages › Confidentialité et sécurité › Mode développeur** : il redémarre. Puis, dans **Réglages › Général › VPN et gestion de l'appareil**, fais confiance à ton identifiant.
5. Dans Platine sur le PC : **Réglages › Afficher le QR code**. Ouvre Platine sur l'iPhone, et scanne-le.

Apple ne laisse vivre ces applis que sept jours, et trois à la fois. Sideloadly les renouvelle tout seul, avant la fin, quand le PC est allumé et que l'iPhone est sur le même Wi-Fi, écran allumé : dans iTunes, coche « Synchroniser avec cet iPhone en Wi-Fi ». Si l'appli ne s'ouvre plus, recommence l'étape 3 avec le même identifiant, sans la supprimer : ta musique téléchargée reste là. L'appli prévient deux jours avant la fin, dans l'onglet « Connexion ».

Apple ne la laisse pas non plus se mettre à jour toute seule. Quand une version l'attend, elle le dit : sur le PC, dans **Réglages › Appareils autorisés**, clique sur « Mettre à jour », puis glisse le fichier dans Sideloadly.

Sideloadly n'est pas un outil d'Apple : si tu préfères ne pas lui confier ton identifiant habituel, crées-en un rien que pour lui.

## Hors de chez toi

Platine peut garder une copie de ta musique dans un espace privé chez [Backblaze](https://www.backblaze.com/cloud-storage) : 10 Go gratuits, sans carte bancaire. Ton iPhone l'écoute et la télécharge alors de partout, même PC éteint.

1. Sur le PC, dans Platine : **Réglages › Écouter hors de chez toi › Commencer**, puis suis les trois étapes affichées.
2. Une fois ta musique en ligne, ouvre Platine sur l'iPhone, chez toi : il reçoit sa clé, et c'est fini.

Si tout ne tient pas, tes favoris et tes playlists passent d'abord, et Platine s'arrête avant la limite. « Effacer du web » retire tout, et ne touche pas aux fichiers de ton PC. En 4G, écouter prend environ 100 Mo par heure ; ce que tu as téléchargé ne prend rien.

## Comment c'est fait

| Dossier | Rôle |
|---|---|
| `coeur/` | Rust, sans fenêtre : dossiers, étiquettes, pochettes, SQLite, et la porte par laquelle l'iPhone écoute. |
| `src/` | L'écran : React et TypeScript, dans le verre de Pulse. |
| `src-tauri/` | La fenêtre Windows (Tauri 2), l'icône près de l'heure et l'installateur. |
| `iphone/` | L'appli iPhone, en Swift. Le projet Xcode se fabrique avec `xcodegen`. |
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

Sur GitHub, chaque envoi est compilé et essayé sur un vrai Windows, et dans un iPhone simulé sur un Mac. L'installateur et `Platine.ipa` sont joints au résultat.

## Entre l'iPhone et le PC

Le PC montre un code dans un QR code, qui ne sert qu'une fois. L'iPhone et le PC en tirent la même clé, chacun de son côté, puis chaque demande est signée avec elle : le code et la clé ne passent jamais par le Wi-Fi. Un appareil inconnu, ou retiré dans les réglages, n'a accès à rien. La musique elle-même n'est pas chiffrée : elle ne sort pas du réseau de la maison. La copie en ligne, elle, voyage chiffrée, et chaque iPhone a sa propre clé, qui ne sait que lire.
