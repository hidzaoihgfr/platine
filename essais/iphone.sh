#!/bin/bash
# Essaie l'appli dans un iPhone simulé, sur un Mac. Usage : essais/iphone.sh <logique | parcours | vitesse>
# Il faut avant : xcodebuild build-for-testing, cargo build -p coeur --examples, et IPHONE, l'identifiant du simulateur.
set -u
cd "$(dirname "$0")/.."
mkdir -p photos
case "$1" in
  logique) only=PlatineTests ;;
  parcours) only=PlatineUITests ;;
  vitesse) only=PlatineTests/VitesseTests ;;
  *) echo "logique, parcours ou vitesse ?"; exit 2 ;;
esac

if [ "$1" != logique ]; then
  # Le vrai serveur du PC, avec une petite bibliothèque inventée.
  home=$(mktemp -d)
  target/debug/examples/musique "$home/Musique"
  # Le faux GitHub, pour les nouvelles versions.
  python3 essais/temoin.py versions 4970 > /dev/null 2>&1 &
  HEBERGEUR=http://127.0.0.1:4950 NOUVELLES=http://127.0.0.1:4970/latest target/debug/examples/banc 4990 "$home/donnees" dist "$home/Musique" > /dev/null &
  # Entre l'iPhone et le PC, quelqu'un qui note ce qui passe.
  python3 essais/temoin.py 4600 4533 > temoin.txt 2>&1 &
  # Et quelqu'un qui note ce qui occupe le Mac.
  python3 essais/temoin.py machine > machine.txt 2>&1 &
  # Le faux Backblaze, pour la musique en ligne.
  target/debug/examples/hebergeur 4950 > /dev/null &
  trap 'kill %1 %2 %3 %4 %5 2>/dev/null' EXIT
  sleep 1
  curl -s -d "{\"path\":\"$home/Musique\"}" http://127.0.0.1:4990/commande/add_folder
  echo
  xcrun simctl bootstatus "$IPHONE" -b > /dev/null
  xcrun simctl status_bar "$IPHONE" override --time 9:41 --batteryState charged --batteryLevel 100 --wifiBars 3 2>/dev/null
  export TEST_RUNNER_BANC=http://127.0.0.1:4990 TEST_RUNNER_PHOTOS="$PWD/photos" TEST_RUNNER_MUSIQUE="$home/Musique"
fi

xcodebuild test-without-building -project iphone/Platine.xcodeproj -scheme Platine -destination "id=$IPHONE" -derivedDataPath iphone/build -only-testing:"$only" > "essais-$1.txt" 2>&1
code=$?
grep -vE "^ +t = |^ +nn " "essais-$1.txt" | grep -E "MESURE|VITESSE|error:|Test Case.*(failed|passed|skipped)|Executed|ÉCRAN|^ .*(label|identifier)" | cut -c1-300 | head -260
[ $code = 0 ] || tail -20 "essais-$1.txt"

[ "$1" = vitesse ] && sed 's/^/TEMOIN|/' temoin.txt | head -200
if [ "$1" = parcours ]; then
  echo "--- Ce que le lecteur a vécu"
  xcrun simctl spawn "$IPHONE" log show --style compact --last 20m --predicate 'subsystem == "app.musique.iphone"' 2>/dev/null | sed -E 's/^[0-9-]+ ([0-9:.]+) .*lecteur\] /LECTEUR|\1 /' | grep "^LECTEUR" | cut -c1-260 | tail -400
  sed 's/^/MACHINE|/' machine.txt | cut -c1-240 | tail -500
  echo "MACHINE|sortie son : $(system_profiler SPAudioDataType | grep -cE 'Output Channels')"
fi
# Les photos, glissées dans le journal : on les voit sans rien télécharger.
for f in photos/*.png; do
  [ -e "$f" ] || continue
  sips -s format jpeg -s formatOptions 60 --resampleWidth 440 "$f" --out /tmp/p.jpg > /dev/null 2>&1
  base64 -i /tmp/p.jpg | tr -d '\n' | fold -w 8000 | while read -r l || [ -n "$l" ]; do echo "PHOTO|$(basename "$f" .png)|$l"; done
done
exit $code
