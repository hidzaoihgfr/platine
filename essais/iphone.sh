#!/bin/bash
# Essaie l'appli dans un iPhone simulé, sur un Mac. Usage : essais/iphone.sh <PlatineTests | PlatineUITests>
# Il faut avant : xcodebuild build-for-testing, cargo build -p coeur --examples, et IPHONE, l'identifiant du simulateur.
set -u
cd "$(dirname "$0")/.."
mkdir -p photos
if [ "$1" = PlatineUITests ]; then
  # Le vrai serveur du PC, avec une petite bibliothèque inventée.
  home=$(mktemp -d)
  target/debug/examples/musique "$home/Musique"
  target/debug/examples/banc 4990 "$home/donnees" dist "$home/Musique" > /dev/null &
  trap 'kill %1 2>/dev/null' EXIT
  sleep 1
  curl -s -d "{\"path\":\"$home/Musique\"}" http://127.0.0.1:4990/commande/add_folder
  echo
  xcrun simctl bootstatus "$IPHONE" -b > /dev/null
  xcrun simctl status_bar "$IPHONE" override --time 9:41 --batteryState charged --batteryLevel 100 --wifiBars 3 2>/dev/null
fi
TEST_RUNNER_BANC=http://127.0.0.1:4990 TEST_RUNNER_PHOTOS="$PWD/photos" \
  xcodebuild test-without-building -project iphone/Platine.xcodeproj -scheme Platine -destination "id=$IPHONE" -derivedDataPath iphone/build -only-testing:"$1" > "essais-$1.txt" 2>&1
code=$?
grep -vE "^ +t = |^ +nn " "essais-$1.txt" | grep -E "MESURE|error:|Test Case.*(failed|passed)|Executed|ÉCRAN|^ .*(label|identifier)" | cut -c1-300 | head -220
[ $code = 0 ] || tail -20 "essais-$1.txt"
if [ "$1" = PlatineUITests ]; then
  echo "--- Ce que le lecteur a vécu"
  xcrun simctl spawn "$IPHONE" log show --style compact --last 20m --predicate 'subsystem == "app.musique.iphone"' 2>/dev/null | sed -E 's/^[0-9-]+ ([0-9:.]+) .*lecteur\] /LECTEUR|\1 /' | grep "^LECTEUR" | cut -c1-260 | tail -400
fi
# Les photos, glissées dans le journal : on les voit sans rien télécharger.
for f in photos/*.png; do
  [ -e "$f" ] || continue
  sips -s format jpeg -s formatOptions 60 --resampleWidth 440 "$f" --out /tmp/p.jpg > /dev/null 2>&1
  base64 -i /tmp/p.jpg | tr -d '\n' | fold -w 8000 | while read -r l || [ -n "$l" ]; do echo "PHOTO|$(basename "$f" .png)|$l"; done
done
exit $code
