"""Écrit la fiche que lit AltStore : l'appli, et sa dernière version. Il la compare à celle de l'iPhone, prévient, et l'installe d'un doigt.
Usage : python3 iphone/altstore.py <Platine.ipa> <nouveautés.md> <projet, « compte/nom »> <fiche à écrire>
Le format : https://faq.altstore.io/developers/make-a-source"""
import datetime
import hashlib
import json
import plistlib
import re
import sys
import zipfile

ipa, notes, project, out = sys.argv[1:5]
data = open(ipa, "rb").read()
with zipfile.ZipFile(ipa) as z:
    info = plistlib.loads(z.read("Payload/Platine.app/Info.plist"))
version = info["CFBundleShortVersionString"]
# Les nouveautés, sans ce qui ne s'écrit que pour une page web.
points = [re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", line[2:]).replace("`", "") for line in open(notes, encoding="utf-8").read().splitlines() if line.startswith("- ")]

card = {
    "name": "Platine",
    "subtitle": "Ta musique, sur ton PC et ton iPhone",
    "website": f"https://github.com/{project}",
    "apps": [
        {
            "name": info["CFBundleDisplayName"],
            "bundleIdentifier": info["CFBundleIdentifier"],
            "developerName": "Platine",
            "subtitle": "La musique de ton PC, partout",
            "localizedDescription": "Platine joue sur ton iPhone la musique rangée sur ton PC : à la maison par le Wi-Fi, ailleurs par ta copie en ligne, ou sans réseau une fois téléchargée.",
            "iconURL": f"https://raw.githubusercontent.com/{project}/main/iphone/Sources/Assets.xcassets/AppIcon.appiconset/icone.png",
            "tintColor": "#FFFFFF",
            "category": "entertainment",
            # AltStore refuse une appli qui demande plus que ce que dit sa fiche.
            "appPermissions": {"entitlements": [], "privacy": {k: v for k, v in info.items() if k.endswith("UsageDescription")}},
            "versions": [
                {
                    "version": version,
                    "buildVersion": info["CFBundleVersion"],
                    "marketingVersion": version,
                    "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "localizedDescription": "\n".join(f"• {p}" for p in points),
                    "downloadURL": f"https://github.com/{project}/releases/download/v{version}/Platine.ipa",
                    "size": len(data),
                    "sha256": hashlib.sha256(data).hexdigest(),
                    "minOSVersion": info["MinimumOSVersion"],
                }
            ],
        }
    ],
    "news": [],
}
with open(out, "w", encoding="utf-8") as f:
    json.dump(card, f, ensure_ascii=False, indent=2)
