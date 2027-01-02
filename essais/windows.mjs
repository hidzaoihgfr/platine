// Lance la vraie application Windows et la pilote dans sa vraie fenêtre : ce que le navigateur des autres essais ne peut pas prouver.
// Usage : node essais/windows.mjs <platine.exe installé> [son installateur, pour essayer la mise à jour]
// Il faut avant : cargo build -p coeur --examples. Le dossier des données est effacé au début : jamais sur un PC qui sert.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createHash, createHmac } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const { chromium } = createRequire(import.meta.url)("playwright-core");
const [exe, setup] = process.argv.slice(2);
if (!process.env.CI) {
  console.log("Cet essai efface la bibliothèque de Platine : il ne se lance que sur une machine d'essai (CI=1).");
  process.exit(2);
}
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const data = join(process.env.APPDATA, "app.musique.bureau");
const music = join(mkdtempSync(join(tmpdir(), "platine-")), "Musique été");
const results = join("essais", "resultats");
mkdirSync(results, { recursive: true });
rmSync(data, { recursive: true, force: true });
if (spawnSync(join("target", "debug", "examples", "musique.exe"), [music], { stdio: "inherit" }).status) process.exit(2);

// Le faux Backblaze, pour la musique en ligne.
process.env.PLATINE_HEBERGEUR = "http://127.0.0.1:4950";
const host = spawn(join("target", "debug", "examples", "hebergeur.exe"), ["4950"], { stdio: "ignore" });
const hosted = async () => (await fetch(process.env.PLATINE_HEBERGEUR + "/essai/etat", { method: "POST" })).json();

let child, browser, page, ended = null, failed = 0;
function launch(...args) {
  ended = null;
  child = spawn(exe, args, { stdio: "ignore" });
  // Tué, un programme n'a pas de code de sortie, mais un signal.
  child.on("exit", (code, signal) => (ended = code ?? signal));
}
async function start() {
  launch();
  await seize();
}
/** Attrape la fenêtre qui vient de s'ouvrir. */
async function seize() {
  page = null;
  for (let i = 0; i < 60 && !page && ended === null; i++) {
    await wait(500);
    try {
      browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
      page = browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().startsWith("http"));
    } catch {
      /* pas encore ouverte */
    }
  }
  if (!page) throw new Error(ended === null ? "fenêtre introuvable" : "fermée dès le lancement : " + ended);
  page.setDefaultTimeout(10000);
  page.on("pageerror", (e) => console.log("  erreur d'écran :", e.message));
  page.on("console", (m) => m.type() === "error" && console.log("  console :", m.text()));
}
async function stop() {
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" })).catch(() => {});
  for (let i = 0; i < 20 && ended === null; i++) await wait(250);
  const left = ended;
  if (ended === null) child.kill();
  await wait(1000);
  return left;
}
const core = (name, args = {}) => page.evaluate(([name, args]) => window.__TAURI_INTERNALS__.invoke("core", { name, args }), [name, args]);
async function until(what, job, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    const r = await job();
    if (r === true) return;
    if (Date.now() > end) throw new Error(`${what} : ${JSON.stringify(r)}`);
    await wait(100);
  }
}
async function test(name, job) {
  if (failed && !page) return;
  const t = Date.now();
  try {
    const note = await job();
    if (ended !== null && name !== "fermeture") throw new Error("l'application s'est fermée : " + ended);
    console.log(`ok     ${name} (${Date.now() - t} ms)${note ? " : " + note : ""}`);
  } catch (e) {
    failed++;
    console.log(`ÉCHEC  ${name} : ${e.message.split("\n").slice(0, 3).join(" ")}`);
  }
  await page?.screenshot({ path: join(results, name.replace(/\W+/g, "-") + ".png") }).catch(() => {});
}
/** PowerShell, sans que les guillemets ni les accents se perdent en route. */
const ps = (script) => {
  const whole = `$ProgressPreference = 'SilentlyContinue'; [Console]::OutputEncoding = [Text.Encoding]::UTF8\n${script}`;
  return execFileSync("powershell", ["-NoProfile", "-EncodedCommand", Buffer.from(whole, "utf16le").toString("base64")], { encoding: "utf8" }).trim();
};
/** Une photo de l'écran entier, glissée dans le journal : on la voit sans rien télécharger. */
const photo = (name) => {
  const image = ps(`
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    [Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
    $jpeg = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | ? { $_.MimeType -eq 'image/jpeg' }
    $how = New-Object Drawing.Imaging.EncoderParameters 1
    $how.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), ([long]72)
    $m = New-Object IO.MemoryStream
    $i.Save($m, $jpeg, $how)
    [Convert]::ToBase64String($m.ToArray())`);
  for (let i = 0; i < image.length; i += 8000) console.log(`PHOTO|${name}|${image.slice(i, i + 8000)}`);
};
/** Ce qui dessine la fenêtre de Platine : aucun, quand elle est fermée. D'autres programmes de Windows s'en servent aussi. */
const views = () =>
  ps(`@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | ? { $_.CommandLine -match 'platine|app\\.musique\\.bureau' } | % { if ($_.CommandLine -match '--type=([\\w-]+)') { $Matches[1] } else { 'principal' } }) -join ' '`);
/** Repart d'un Windows où aucun Platine n'est ouvert, même si l'essai d'avant a mal fini. */
async function afresh() {
  // Rien à fermer n'est pas une erreur.
  ps("Stop-Process -Name platine -Force -ErrorAction SilentlyContinue; exit 0");
  await wait(1500);
  await start();
}
const title = () => page.locator(".player .title").textContent();
const playing = async () => (await page.locator(".buttons .playbtn").getAttribute("aria-label")) === "Pause";
const time = async () => (await page.locator(".progress .num").first().textContent()).split(":").reduce((s, x) => s * 60 + Number(x), 0);

await test("lancement", async () => {
  await start();
  await page.waitForSelector("text=Où est ta musique ?");
  await until("la fenêtre se montre", () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke("plugin:window|is_visible", { label: "main" })));
});
if (!page) process.exit(1);
await test("ajouter un dossier", async () => {
  await core("add_folder", { path: music });
  await page.reload();
  await page.waitForSelector("text=6 albums", { timeout: 20000 });
  await until("les pochettes", () => page.evaluate(() => [...document.querySelectorAll(".card .cover img")].filter((i) => i.complete && i.naturalWidth > 100).length >= 5 || "pas d'image"));
});
await test("chaque format se lit, et les morceaux s'enchaînent", async () => {
  for (const [album, first] of [["Marée haute", "Premier rivage"], ["Porte du sud", "Midi aux arcades"]]) {
    await page.click('nav >> role=button[name="Bibliothèque"]');
    await page.click(`.card .hit[aria-label^="Album ${album}"]`);
    await page.click('role=button[name="Tout lire"]');
    await until(first, async () => ((await title()) === first && (await playing())) || (await title()));
    const seen = new Set();
    await until("la fin de l'album", async () => (seen.add(await title()), !(await playing())) || [...seen], 25000);
    if (seen.size < 3) throw new Error("morceaux sautés : " + [...seen]);
    if (await page.locator(".toast.bad").count()) throw new Error(await page.locator(".toast.bad").first().textContent());
  }
});
await test("avancer dans un long morceau", async () => {
  await page.click('nav >> role=button[name="Bibliothèque"]');
  await page.click('.card .hit[aria-label^="Album Cercle lent"]');
  await page.click('role=button[name="Tout lire"]');
  await until("la lecture", playing);
  const bar = await page.locator(".progress .sl").boundingBox();
  await page.mouse.click(bar.x + bar.width / 2, bar.y + bar.height / 2);
  await until("le milieu", async () => { const t = await time(); return (t >= 44 && t <= 48) || t; });
});
/** Parle au panneau de musique de Windows, comme Pulse, GlassDesk ou une touche du clavier. */
const panel = (act) => ps(`
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $wait = ([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation\`1' })[0]
  function Await($op, $type) { $t = $wait.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(5000) | Out-Null; $t.Result }
  [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime] | Out-Null
  $m = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
  ${act === "voir"
    ? `foreach ($s in $m.GetSessions()) { $p = Await ($s.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties]); $t = $s.GetTimelineProperties(); "$($s.SourceAppUserModelId) | $($p.Title) | $($p.Artist) | $($p.AlbumTitle) | $($s.GetPlaybackInfo().PlaybackStatus) | pochette $($p.Thumbnail -ne $null) | $([int]$t.EndTime.TotalSeconds) s" }`
    : `$s = $m.GetSessions() | ? { $_.SourceAppUserModelId -eq 'app.musique.bureau' }; Await ($s.${act}()) ([bool])`}`);

await test("ce que Windows voit de la musique", async () => {
  await page.click('nav >> role=button[name="Bibliothèque"]');
  await page.click('.card .hit[aria-label^="Album Marée haute"]');
  await page.click('role=button[name="Répéter la file"]');
  await page.click('role=button[name="Répéter ce morceau"]');
  await page.click('role=button[name="Tout lire"]');
  await until("la lecture", playing);
  await wait(1200);
  photo("album");
  const seen = panel("voir").split(/\r?\n/);
  if (seen.length !== 1 || !seen[0].startsWith("app.musique.bureau | Premier rivage | Nora Velin | Marée haute | Playing | pochette True | 2 s")) throw new Error(JSON.stringify(seen));
  return seen[0];
});
await test("le nom et l'icône que Windows lui donne", async () => {
  const name = ps("(Get-StartApps | ? { $_.AppID -eq 'app.musique.bureau' }).Name");
  if (name !== "Platine") throw new Error(JSON.stringify(name));
  return name;
});
await test("les touches de musique du clavier", async () => {
  panel("TryPauseAsync");
  await until("la pause", async () => !(await playing()));
  panel("TryPlayAsync");
  await until("la reprise", playing);
  panel("TrySkipNextAsync");
  await until("le suivant", async () => (await title()) === "Sel et lumière" || (await title()));
  await page.click('role=button[name="Ne plus répéter"]');
});
await test("choisir un dossier dans la fenêtre de Windows", async () => {
  await page.click('nav >> role=button[name="Réglages"]');
  await page.click("text=Ajouter un dossier");
  // Écrit le chemin et valide, comme au clavier.
  const found = ps(`
    Add-Type @"
      using System; using System.Runtime.InteropServices;
      public class Win {
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
        [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
        [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
        [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
      }
"@
    for ($i = 0; $i -lt 40; $i++) { $h = [Win]::FindWindow("#32770", "Choisis ton dossier de musique"); if ($h -ne 0) { break }; Start-Sleep -Milliseconds 250 }
    if ($h -eq 0) { "fenêtre introuvable"; exit }
    Start-Sleep -Milliseconds 800
    $edit = [Win]::FindWindowEx($h, 0, "Edit", [NullString]::Value)
    if ($edit -eq 0) { "champ du dossier introuvable"; exit }
    [Win]::SendMessage($edit, 0x000C, 0, '${music.replace(/'/g, "''")}') | Out-Null
    # La première fois, la fenêtre entre dans le dossier ; la suivante, elle le choisit.
    for ($i = 0; $i -lt 6 -and [Win]::IsWindow($h); $i++) { [Win]::PostMessage($h, 0x0111, 1, [Win]::GetDlgItem($h, 1)) | Out-Null; Start-Sleep -Milliseconds 900 }
    if ([Win]::IsWindow($h)) { "la fenêtre reste ouverte" } else { "ok" }`);
  if (found !== "ok") throw new Error(found);
  await page.waitForSelector(".toast >> text=Ce dossier est déjà dans ta bibliothèque.");
});
const win = (what) => page.evaluate((what) => window.__TAURI_INTERNALS__.invoke("plugin:window|" + what, { label: "main" }), what);
await test("agrandir et rétablir", async () => {
  await page.click('role=button[name="Agrandir"]');
  await until("agrandie", () => win("is_maximized"));
  await page.click('nav >> role=button[name="Bibliothèque"]');
  await wait(900);
  photo("agrandie");
  await page.click('role=button[name="Rétablir"]');
  await until("rétablie", async () => !(await win("is_maximized")));
});
await test("la musique continue quand la fenêtre est réduite", async () => {
  await page.click('nav >> role=button[name="Bibliothèque"]');
  await page.click('.card .hit[aria-label^="Album Porte du sud"]');
  await page.click('role=button[name="Tout lire"]');
  await until("la lecture", playing);
  await page.click('role=button[name="Réduire"]');
  await until("réduite", () => win("is_minimized"));
  const seen = new Set();
  await until("les quatre morceaux", async () => (seen.add(await title()), !(await playing())) || [...seen], 25000);
  if (seen.size < 4) throw new Error("morceaux sautés : " + [...seen]);
  // Rouvrir Platine montre la fenêtre qui est déjà là.
  spawn(exe, [], { stdio: "ignore" });
  await until("revenue", async () => !(await win("is_minimized")));
});
await test("montrer le fichier", async () => {
  const t = (await core("library")).tracks.find((t) => t.title === "Spirale");
  await core("reveal", { id: t.id });
});
await test("mémoire", async () => ps(`(Get-Process | ? { $_.ProcessName -in 'platine','msedgewebview2' } | Measure-Object WorkingSet64 -Sum).Sum / 1MB`) + " Mo");
await test("fermeture", async () => {
  await page.click('nav >> role=button[name="Bibliothèque"]');
  await page.click('.card .hit[aria-label^="Album Cercle lent"]');
  await page.click('role=button[name="Tout lire"]');
  const bar = await page.locator(".progress .sl").boundingBox();
  await page.mouse.click(bar.x + bar.width / 2, bar.y + bar.height / 2);
  await until("Spirale, au milieu", async () => ((await title()) === "Spirale" && (await time()) >= 44) || (await time()));
  await wait(600);
  const at = await time();
  const code = await stop();
  if (code !== 0) throw new Error("code de sortie : " + code);
  return `à ${at} s`;
});
await test("se retrouve au lancement suivant", async () => {
  await start();
  await until("Spirale", async () => (await page.locator(".player .title").count()) > 0 && (await title()) === "Spirale");
  const t = await time();
  if (await playing()) throw new Error("la musique démarre toute seule");
  if (t < 40) throw new Error("position perdue : " + t);
});
await test("la vraie page des versions répond", async () => {
  const s = await core("update_look").catch((e) => ({ error: String(e) }));
  const r = await fetch("https://api.github.com/repos/hidzaoihgfr/platine/releases/latest");
  if (s.error) {
    // GitHub compte les demandes par adresse, et ces machines en partagent une : ce refus-là n'apprend rien.
    if (r.ok) throw new Error(s.error);
    return `GitHub limite cette machine (${r.status})`;
  }
  const last = await core("get_note", { key: "news" });
  if (s.next !== null || !s.at || (r.ok && "v" + last.version !== (await r.json()).tag_name) || !last.setup || !last.phone) throw new Error(JSON.stringify([s, last]));
  return `la dernière est la ${last.version}`;
});
await test("une seule fenêtre", async () => {
  const second = spawn(exe, [], { stdio: "ignore" });
  const code = await Promise.race([new Promise((r) => second.on("exit", r)), wait(8000).then(() => "toujours là")]);
  if (code !== 0) throw new Error(String(code));
});

/* ---------- L'iPhone ---------- */

const phone = { id: "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE", name: "iPhone d'essai" };
const sign = (key, ...parts) => createHmac("sha256", key).update(parts.join("\n")).digest();
const ask = (path) => {
  const t = String(Math.floor(Date.now() / 1000));
  return fetch(`${phone.base}${path}?a=${phone.id}&t=${t}&s=${sign(phone.key, "GET", path, t, createHash("sha256").update("").digest("hex")).toString("hex")}`);
};
const listens = async () => {
  const { tracks } = await (await ask("/bibliotheque")).json();
  const t = tracks.find((t) => t.title === "Spirale");
  const r = await ask(`/audio/${t.id}.${t.kind}`);
  const size = (await r.arrayBuffer()).byteLength;
  if (r.status !== 200 || size !== t.size) throw new Error(`morceau incomplet : ${r.status}, ${size} sur ${t.size}`);
  return `${tracks.length} morceaux, ${Math.round(size / 1e6)} Mo reçus`;
};
const rules = () => ps(`Get-NetFirewallApplicationFilter -Program '${exe}' -ErrorAction SilentlyContinue | Get-NetFirewallRule | ? { $_.Direction -eq 'Inbound' } | % { "$($_.DisplayName) $($_.Action) $($_.Profile) $(($_ | Get-NetFirewallAddressFilter).RemoteAddress)" }`);
await test("relier un iPhone, malgré un refus du pare-feu", async () => {
  // Comme si quelqu'un avait répondu non à Windows.
  ps(`New-NetFirewallRule -DisplayName 'platine.exe' -Direction Inbound -Program '${exe}' -Action Block | Out-Null`);
  await page.click('nav >> role=button[name="Réglages"]');
  await page.click("text=Afficher le QR code");
  await page.waitForSelector(".qr");
  await page.waitForSelector(".warn-box");
  await wait(500);
  photo("qr");
  await page.click('.warn-box >> role=button[name="Autoriser"]');
  await until("l'avertissement s'en va", async () => (await page.locator(".warn-box").count()) === 0 || (await page.locator(".toast.bad").allTextContents()), 20000);
  const left = rules();
  if (left !== "Platine Allow Any LocalSubnet") throw new Error("règles : " + left);
  const link = new URL((await core("phone")).invitation.link.replace("platine://relier", "http://x/")).searchParams;
  // Par l'adresse du réseau, pas par un raccourci interne.
  phone.base = `http://${link.get("h").split(",")[0]}:${link.get("p")}`;
  const time = Math.floor(Date.now() / 1000);
  const r = await fetch(phone.base + "/relier", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: phone.id, name: phone.name, time, proof: sign(link.get("c"), "relier", phone.id, phone.name, String(time)).toString("hex") }) });
  if (r.status !== 200) throw new Error(await r.text());
  phone.key = sign(link.get("c"), "appareil", phone.id);
  await page.waitForSelector("text=Connecté maintenant");
  return `${await listens()}, ${decodeURIComponent(link.get("n"))}`;
});
await test("mettre sa musique en ligne", async () => {
  const box = page.locator('section[aria-label="Écouter hors de chez toi"]');
  await box.locator("text=Commencer").click();
  await box.getByLabel("keyID").fill("0035a1b2c3d4e5f0000000001");
  await box.getByLabel("applicationKey").fill("K003essaiEssaiEssaiEssaiEssaiEs");
  await box.locator("button[type=submit]").click();
  await box.locator("text=21 titres en ligne").waitFor({ timeout: 30000 });
  photo("web");
  const there = (await hosted()).names.filter((n) => n.startsWith("morceaux/")).length;
  if (there !== 21) throw new Error(there + " morceaux chez l'hébergeur");
  // La clé est dans la bibliothèque, mais fermée par Windows.
  const kept = ["bibliotheque.db", "bibliotheque.db-wal"].map((f) => join(data, f)).filter(existsSync).map((f) => readFileSync(f));
  const hex = Buffer.from("K003essai").toString("hex");
  if (kept.some((b) => b.includes("K003essai") || b.includes(hex))) throw new Error("la clé est lisible sur le disque");
});
await test("fermer la fenêtre n'arrête pas l'iPhone", async () => {
  const drawn = views(), t = Date.now();
  if (!drawn) throw new Error("rien ne dessine la fenêtre ?");
  await page.click('role=button[name="Fermer"]');
  await until("la fenêtre est partie", async () => views() === "" || views(), 40000);
  const gone = ((Date.now() - t) / 1000).toFixed(1);
  const heard = await listens();
  const memory = ps("[int]((Get-Process platine | Measure-Object WorkingSet64 -Sum).Sum / 1MB)");
  // Rouvrir Platine rend une fenêtre, toujours au même programme.
  spawn(exe, [], { stdio: "ignore" });
  await seize();
  await page.waitForSelector("text=Spirale");
  await until("elle se montre", () => win("is_visible"));
  await page.click(".player >> role=button[name=\"Lire\"]");
  await until("la lecture", playing);
  await until("le panneau de Windows aussi", async () => panel("voir").startsWith("app.musique.bureau | Spirale") || panel("voir"));
  return `${heard}, ${memory} Mo sans fenêtre, partie en ${gone} s (${drawn.split(" ").length} processus)`;
});
await test("démarrer avec Windows, sans fenêtre", async () => {
  const run = () => ps("(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' -ErrorAction SilentlyContinue).Platine");
  await page.click('nav >> role=button[name="Réglages"]');
  await page.click("text=Démarrer Platine avec Windows");
  await until("le réglage est pris", () => page.locator("role=switch[name=/Démarrer Platine/]").isChecked());
  if (run() !== `"${exe}" --discret`) throw new Error(run());
  photo("reglages");
  child.kill();
  await until("fermé", async () => ended !== null);
  await wait(1000);
  launch("--discret");
  await until("l'iPhone écoute", () => listens().then(() => true, (e) => e.message));
  if (views()) throw new Error("une fenêtre s'est ouverte");
  // Relancé discrètement une deuxième fois : toujours rien.
  spawn(exe, ["--discret"], { stdio: "ignore" });
  await wait(2500);
  if (views()) throw new Error("une fenêtre s'est ouverte");
  spawn(exe, [], { stdio: "ignore" });
  await seize();
  // Windows a rouvert le coffre : la musique en ligne se tient encore à jour.
  await until("le coffre se rouvre", async () => { const w = await core("web"); return (w.on && w.done === 21 && !w.error) || w; });
  await page.click('nav >> role=button[name="Réglages"]');
  await page.click("text=Démarrer Platine avec Windows");
  await until("le réglage est retiré", async () => run() === "" || run());
});
await test("sans rien à faire, fermer ferme vraiment", async () => {
  await page.click("text=Effacer du web");
  await page.click('[role=dialog] >> role=button[name="Effacer"]');
  await page.waitForSelector("text=Commencer");
  await page.click("text=Laisser mes appareils écouter");
  await until("la porte est fermée", () => fetch(phone.base).then(() => "ouverte", () => true));
  await page.click('role=button[name="Fermer"]');
  await until("fermé", async () => ended === 0 || ended);
  // Et Windows ne laisse rien tourner pour rien.
  launch("--discret");
  await until("reparti aussitôt", async () => ended === 0 || ended);
  ended = null;
});
// La suite se passe du faux hébergeur.
delete process.env.PLATINE_HEBERGEUR;
host.kill();

/* ---------- Les nouvelles versions ---------- */

const { version } = JSON.parse(readFileSync("package.json", "utf8"));
const ENTRY = "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Platine";
const entry = () => ps(`(Get-ItemProperty '${ENTRY}' -ErrorAction SilentlyContinue).DisplayVersion`);
/** L'installateur écrit le numéro à la toute fin : un faux numéro dit s'il est passé, et jusqu'au bout. */
const mark = () => ps(`Set-ItemProperty '${ENTRY}' DisplayVersion '0.0.1'`);
const running = () => ps("(Get-Process platine -ErrorAction SilentlyContinue).Id");
if (setup) {
  // Un faux GitHub propose l'installateur que l'on vient de fabriquer, sous un numéro plus grand.
  const bytes = readFileSync(setup);
  const github = createServer((r, a) => {
    const url = `http://127.0.0.1:${github.address().port}/v99.0.0/Platine-setup.exe`;
    const assets = [{ name: "Platine-setup.exe", size: bytes.length, digest: "sha256:" + createHash("sha256").update(bytes).digest("hex"), browser_download_url: url }];
    a.end(r.url === "/latest" ? JSON.stringify({ tag_name: "v99.0.0", body: "- Une chose", assets }) : bytes);
  });
  await new Promise((r) => github.listen(0, "127.0.0.1", r));
  process.env.PLATINE_VERSIONS = `http://127.0.0.1:${github.address().port}/latest`;

  await test("une nouvelle version s'installe quand on le demande, et Platine revient", async () => {
    mark();
    await afresh();
    await page.waitForSelector(".toast >> text=Platine 99.0.0 est prêt", { timeout: 50000 });
    photo("version");
    const before = running(), t = Date.now();
    await page.click('.toast >> role=button[name="Installer"]');
    await until("il se ferme", async () => ended !== null, 15000);
    const code = ended;
    ended = null;
    await seize();
    const took = ((Date.now() - t) / 1000).toFixed(1);
    await page.waitForSelector("text=6 albums", { timeout: 20000 });
    await until("la fenêtre se montre", () => win("is_visible"));
    if (code !== 0 || entry() !== version || running() === before) throw new Error(`code ${code}, ${entry()}, ${before} puis ${running()}`);
    return `revenu en ${took} s`;
  });
  await test("fenêtre fermée, elle s'installe toute seule, et l'iPhone retrouve la musique", async () => {
    mark();
    await afresh();
    await core("phone_open");
    await until("elle est prête", async () => (await core("update")).ready, 30000);
    const before = running();
    await page.click('role=button[name="Fermer"]');
    await until("Platine se remplace", async () => ended !== null, 60000);
    await until("l'iPhone écoute de nouveau", () => listens().then(() => true, (e) => e.message), 30000);
    const drawn = views();
    if (entry() !== version || running() === before || drawn) throw new Error(`${entry()}, ${before} puis ${running()}, fenêtre : ${drawn}`);
    ps("Stop-Process -Name platine -Force");
    await wait(1500);
    ended = null;
  });
  await test("une installation qui n'aboutit pas ne se répète pas sans fin", async () => {
    // Deux essais déjà, et le numéro n'a pas changé : Platine n'insiste plus de lui-même.
    mark();
    await afresh();
    const tried = await core("get_note", { key: "update_tried" });
    await core("set_note", { key: "update_tried", value: { version: "99.0.0", times: 2 } });
    await core("phone_close");
    await until("elle est prête", async () => (await core("update")).ready, 30000);
    await page.click('role=button[name="Fermer"]');
    await until("il se ferme", async () => ended !== null, 15000);
    await wait(8000);
    if (entry() !== "0.0.1") throw new Error("installée une troisième fois");
    ended = null;
    return `les essais étaient comptés : ${tried?.times}`;
  });
  await test("en quittant, elle s'installe sans rien rouvrir", async () => {
    await afresh();
    await core("set_note", { key: "update_tried", value: null });
    await until("elle est prête", async () => (await core("update")).ready, 30000);
    await page.click('role=button[name="Fermer"]');
    await until("il se ferme", async () => ended !== null, 15000);
    await until("elle s'installe", async () => entry() === version || entry(), 30000);
    await wait(3000);
    if (running() !== "") throw new Error("Platine s'est rouvert");
    ended = null;
  });
  delete process.env.PLATINE_VERSIONS;
  github.close();

  /** Un lien copié ailleurs, puis collé dans la fenêtre, comme le ferait quelqu'un. Rend son numéro. */
  const paste = async (url) => {
    await page.waitForSelector(".page h1");
    ps(`Set-Clipboard '${url}'`);
    await page.keyboard.press("Control+v");
    const field = page.getByRole("textbox", { name: "Lien" });
    await field.waitFor();
    if ((await field.inputValue()) !== url) throw new Error("collé : " + (await field.inputValue()));
    await page.click('[role=dialog] >> role=button[name="Ajouter"]');
    let job;
    await until("le lien est pris", async () => ((job = (await core("links")).jobs.at(-1)), job !== undefined));
    return job.id;
  };
  /** Ferme Platine pour de bon, même après un échec : l'essai suivant en ouvre un autre. */
  const close = async () => {
    child.kill();
    await until("fermé", async () => ended !== null);
    await wait(1500);
    ended = null;
  };

  await test("un lien, avec les vrais outils, mais un site qui n'est pas YouTube", async () => {
    const sound = readFileSync(join("coeur", "tests", "liens", "fragments.m4a"));
    const site = createServer((r, a) => (a.writeHead(200, { "Content-Type": "audio/mp4", "Content-Length": sound.length }), a.end(r.method === "HEAD" ? undefined : sound)));
    await new Promise((r) => site.listen(0, "127.0.0.1", r));
    process.env.PLATINE_LIENS = `http://127.0.0.1:${site.address().port}/watch?v=`;
    await afresh();
    const id = await paste("https://youtu.be/essai_essai");
    let job;
    await until("la fin", async () => {
      job = (await core("links")).jobs.find((j) => j.id === id);
      return ["done", "failed"].includes(job.step) || JSON.stringify(job);
    }, 240000);
    if (job.error?.startsWith("GitHub reçoit trop de demandes")) return "GitHub limite cette machine, qui partage son adresse : les outils ne sont pas venus";
    if (job.step !== "done") throw new Error(job.error);
    const t = (await core("library")).tracks.find((t) => t.id === job.track);
    if (t?.kind !== "mp3" || Math.abs(t.duration - 3) > 0.2) throw new Error(JSON.stringify(t ?? job));
    // Il se joue, comme les autres.
    await page.click('.toast >> role=button[name="Écouter"]');
    await until("la lecture", playing);
    site.close();
    return `collé au clavier, ${t.title}, ${t.duration.toFixed(1)} s, ${Math.round(t.size / 1000)} Ko`;
  });
  delete process.env.PLATINE_LIENS;
  await close();
  await test("un vrai lien YouTube", async () => {
    await afresh();
    // « Big Buck Bunny », un film libre de la fondation Blender (licence CC BY).
    const id = await paste("https://www.youtube.com/watch?v=aqz-KE-bpKQ");
    await page.click('nav >> role=button[name="Bibliothèque"]');
    const seen = new Set();
    let job, shown = false;
    await until("la fin", async () => {
      job = (await core("links")).jobs.find((j) => j.id === id);
      seen.add(job.step);
      if (!shown && job.step === "tools" && job.part > 0.3) (shown = true), photo("lien");
      return ["done", "failed"].includes(job.step) || JSON.stringify(job);
    }, 300000);
    if (job.error?.startsWith("GitHub reçoit trop de demandes")) return "GitHub limite cette machine : les outils ne sont pas venus";
    if (!(await core("links")).tools) throw new Error("les outils ne sont pas arrivés : " + job.error);
    if (job.step === "failed") {
      // YouTube se méfie des machines de GitHub : ce refus-là n'apprend rien. Un autre, si.
      if (!job.error.includes("trop de choses")) throw new Error(job.error);
      const size = ps(`[int]((Get-ChildItem '${join(data, "outils")}' -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)`);
      return `les outils marchent (${size} Mo sur le disque), mais YouTube refuse cette machine (${[...seen].join(", ")})`;
    }
    const t = (await core("library")).tracks.find((t) => t.id === job.track);
    if (!t || t.kind !== "mp3" || t.duration < 600) throw new Error(JSON.stringify(t ?? job));
    await wait(1500);
    photo("lien-fini");
    return `${t.title} | ${t.artist} | ${Math.round(t.duration)} s | ${Math.round(t.size / 1e6)} Mo | pochette ${!!t.picture} (${[...seen].join(", ")})`;
  });
  await close();
}

if (setup) await test("la mise à jour depuis la toute première version", async () => {
  // Désinstaller enlève le programme, et laisse la bibliothèque.
  execFileSync(join(dirname(exe), "uninstall.exe"), ["/S"]);
  await until("désinstallée", async () => (!existsSync(exe) && entry() === "") || "elle est encore là", 30000);
  if (!existsSync(join(data, "bibliotheque.db"))) throw new Error("la bibliothèque est partie aussi");
  rmSync(data, { recursive: true, force: true });

  const first = join(tmpdir(), "platine-0.1.0.exe");
  writeFileSync(first, Buffer.from(await (await fetch("https://github.com/hidzaoihgfr/platine/releases/download/v0.1.0/Platine-setup.exe")).arrayBuffer()));
  execFileSync(first, ["/S"]);
  const before = entry();
  await start();
  await page.waitForSelector("text=Où est ta musique ?");
  await core("add_folder", { path: music });
  await page.reload();
  await page.waitForSelector("text=6 albums", { timeout: 20000 });
  const ids = (await core("library")).tracks.slice(0, 3).map((t) => t.id);
  await core("set_favorite", { id: ids[1], on: true });
  await core("create_playlist", { name: "Pour l'été", tracks: [ids[2], ids[0]] });
  const old = await core("library");

  // La nouvelle s'installe pendant que l'ancienne tourne encore.
  execFileSync(setup, ["/S"]);
  await until("l'ancienne s'est fermée", async () => ended !== null);
  await start();
  await page.waitForSelector("text=6 albums", { timeout: 20000 });
  await until("la bibliothèque est intacte", async () => {
    const now = await core("library");
    const same = (l) => JSON.stringify([l.tracks.map((t) => [t.id, t.title, t.added, t.favorite, t.picture]), l.playlists, l.folders]);
    return (same(now) === same(old) && now.tracks[1].favorite > 0) || same(now).slice(0, 300);
  });
  await page.click('nav >> role=button[name="Réglages"]');
  await page.waitForSelector('role=button[name="Afficher le QR code"]');
  if (before !== "0.1.0" || entry() !== version) throw new Error(`${before} puis ${entry()}, au lieu de ${version}`);
  photo("miseajour");
  return `${before} puis ${entry()}, ${old.tracks.length} titres, favori et playlist gardés`;
});
if (setup) await test("le vrai Backblaze refuse une fausse clé", async () => {
  const said = await core("web_link", { id: "0035a1b2c3d4e5f0000000001", secret: "K003fausse" }).then(() => "acceptée", (e) => String(e.message));
  if (!said.includes("ne reconnaît pas cette clé")) throw new Error(said);
  const pages = ["https://www.backblaze.com/sign-up/cloud-storage", "https://secure.backblaze.com/app_keys.htm"];
  return (await Promise.all(pages.map((p) => fetch(p).then((r) => `${r.status} ${r.url}`, (e) => e.message)))).join(", ");
});
child.kill();
console.log(failed ? `\n${failed} essai(s) en échec` : "\nTout est bon.");
process.exit(failed ? 1 : 0);
