// Lance la vraie application Windows et la pilote dans sa vraie fenêtre : ce que le navigateur des autres essais ne peut pas prouver.
// Usage : node essais/windows.mjs <platine.exe>
// Il faut avant : cargo build -p coeur --examples. Le dossier des données est effacé au début : jamais sur un PC qui sert.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const { chromium } = createRequire(import.meta.url)("playwright-core");
const [exe] = process.argv.slice(2);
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

let child, browser, page, ended = null, failed = 0;
async function start() {
  ended = null;
  child = spawn(exe, [], { stdio: "ignore" });
  child.on("exit", (code) => (ended = code));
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
const ps = (script) => execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();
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
  await page.click('nav >> role=button[name="Bibliothèque"]');
  await page.click('.card .hit[aria-label^="Album Cercle lent"]');
  await page.click('role=button[name="Tout lire"]');
  const bar = await page.locator(".progress .sl").boundingBox();
  await page.mouse.click(bar.x + bar.width / 2, bar.y + bar.height / 2);
  await until("Spirale, au milieu", async () => ((await title()) === "Spirale" && (await time()) >= 44) || (await time()));
});
await test("montrer le fichier", async () => {
  const t = (await core("library")).tracks.find((t) => t.title === "Spirale");
  await core("reveal", { id: t.id });
});
await test("mémoire", async () => ps(`(Get-Process | ? { $_.ProcessName -in 'platine','msedgewebview2' } | Measure-Object WorkingSet64 -Sum).Sum / 1MB`) + " Mo");
await test("fermeture", async () => {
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
await test("une seule fenêtre", async () => {
  const second = spawn(exe, [], { stdio: "ignore" });
  const code = await Promise.race([new Promise((r) => second.on("exit", r)), wait(8000).then(() => "toujours là")]);
  if (code !== 0) throw new Error(String(code));
});
await stop();
console.log(failed ? `\n${failed} essai(s) en échec` : "\nTout est bon.");
process.exit(failed ? 1 : 0);
