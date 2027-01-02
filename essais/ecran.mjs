// Pilote l'écran comme quelqu'un devant son PC, avec le vrai cœur et de vrais morceaux.
// Usage : node essais/ecran.mjs [mot pour ne garder que certains essais, ou « @lecture » pour une partie]
// Sans rien, les parties tournent ensemble, chacune avec sa bibliothèque et son navigateur.
// Il faut avant : npm run build, et cargo build -p coeur --examples
import { spawn, spawnSync } from "node:child_process";
import { createDecipheriv, createHash, createHmac } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, renameSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const require = createRequire(import.meta.url);
const readQr = require("jsqr");
const { chromium } = (() => {
  try {
    return require("playwright-core");
  } catch {
    return require("playwright");
  }
})();

const PARTS = ["lecture", "rangement", "iPhone et web"];
const only = process.argv[2];
if (!only) {
  const door = 4600 + Math.floor(Math.random() * 60);
  const run = (p, port) =>
    new Promise((done) => {
      const c = spawn(process.execPath, [process.argv[1], "@" + p], { stdio: ["ignore", "pipe", "inherit"], env: { ...process.env, PORTE: String(port) } });
      let said = "";
      c.stdout.on("data", (d) => (said += d));
      c.on("exit", (code) => (console.log(`--- ${p}\n${said.trim()}\n`), done(code ?? 1)));
    });
  const codes = await Promise.all(PARTS.map((p, i) => run(p, door + i * 100)));
  // Les machines de GitHub se figent parfois tout entières une dizaine de secondes : là-bas, une partie ratée recommence seule, une fois.
  if (process.env.CI) for (const i of PARTS.keys()) if (codes[i]) codes[i] = await run(PARTS[i], door + i * 100 + 30);
  process.exit(Math.max(...codes));
}
/** Et elles sont lentes : tout y a droit à plus de temps. */
const PATIENCE = process.env.CI ? 3 : 1;
/** La partie en cours. Le premier lancement les précède toutes. */
let part = null;
const exe = (n) => join("target", "debug", "examples", process.platform === "win32" ? n + ".exe" : n);
const home = mkdtempSync(join(tmpdir(), "platine-"));
const music = join(home, "Musique");
const PORT = Number(process.env.PORTE) || 4600 + Math.floor(Math.random() * 300);
const results = join("essais", "resultats");
mkdirSync(results, { recursive: true });
if (spawnSync(exe("musique"), [music], { stdio: "inherit" }).status) process.exit(2);

// Le faux Backblaze, pour la musique en ligne.
const HOST = `http://127.0.0.1:${PORT + 400}`;
const host = spawn(exe("hebergeur"), [String(PORT + 400)], { stdio: ["ignore", "pipe", "inherit"] });
await new Promise((r) => host.stdout.once("data", r));
const hosted = async (what = "etat") => (await fetch(`${HOST}/essai/${what}`, { method: "POST" })).json();

// Le faux GitHub, pour les nouvelles versions. Au départ, il n'y a rien de plus récent.
const { version } = require("../package.json");
const news = { version, notes: ["Une chose"], files: { "Platine-setup.exe": "un installateur", "Platine.ipa": "une appli" } };
const github = createServer((r, a) => {
  const at = `http://127.0.0.1:${github.address().port}`;
  const asset = (name) => ({ name, size: news.files[name].length, digest: "sha256:" + createHash("sha256").update(news.files[name]).digest("hex"), browser_download_url: `${at}/v${news.version}/${name}` });
  a.end(r.url === "/latest" ? JSON.stringify({ tag_name: "v" + news.version, body: news.notes.map((n) => "- " + n).join("\n"), assets: Object.keys(news.files).map(asset) }) : news.files[r.url.split("/").pop()]);
});
await new Promise((r) => github.listen(0, "127.0.0.1", r));

let bench;
async function startBench() {
  bench = spawn(exe("banc"), [String(PORT), join(home, "donnees"), process.env.ECRAN ?? "dist", music], { stdio: ["ignore", "pipe", "inherit"], env: { ...process.env, HEBERGEUR: HOST, NOUVELLES: `http://127.0.0.1:${github.address().port}/latest`, LECTEUR: exe("faux_lecteur") } });
  await new Promise((r) => bench.stdout.once("data", r));
}
await startBench();

const browser = await chromium.launch({ channel: process.env.NAVIGATEUR || undefined, args: ["--autoplay-policy=document-user-activation-required"] });
const context = await browser.newContext({ viewport: { width: 1360, height: 880 }, locale: "fr-FR" });
const page = await context.newPage();
page.setDefaultTimeout(6000 * PATIENCE);
const noise = [];
page.on("console", (m) => m.type() === "error" && noise.push(m.text()));
page.on("pageerror", (e) => noise.push("erreur : " + e.message));

const wait = (ms) => page.waitForTimeout(ms);
async function until(what, job, ms = 6000) {
  const end = Date.now() + ms * PATIENCE;
  let last;
  for (;;) {
    last = await job();
    if (last === true) return;
    if (Date.now() > end) throw new Error(`${what} : ${JSON.stringify(last)}`);
    await wait(40);
  }
}
const same = (got, want, what = "") => {
  if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what} obtenu ${JSON.stringify(got)}, attendu ${JSON.stringify(want)}`);
};
const seconds = (t) => t.split(":").reduce((s, x) => s * 60 + Number(x), 0);
const title = () => page.locator(".player .title").textContent();
const playing = async () => (await page.locator(".buttons .playbtn").getAttribute("aria-label")) === "Pause";
const time = async () => seconds(await page.locator(".progress .num").first().textContent());
const queue = () => page.locator(".queue .track .title").allTextContents();
const listed = () => page.locator(".page .track .title").allTextContents();
const nav = (n) => page.click(`nav >> role=button[name="${n}"]`);
const menu = (n) => page.click(`[role=menu] >> text="${n}"`);
const toast = (t, timeout = 6000) => page.waitForSelector(`.toast >> text=${t}`, { timeout: timeout * PATIENCE });
const row = (t, where = ".page") => page.locator(`${where} .track`, { hasText: t }).first();
const open = async (album) => {
  await nav("Bibliothèque");
  await page.click('role=tab[name="Albums"]');
  await page.click(`.card .hit[aria-label^="Album ${album}"]`);
  await page.waitForSelector(`h1 >> text="${album}"`);
};
/** Attrape une ligne par sa poignée et la pose à la place d'une autre. */
async function drag(from, to, where) {
  await from.hover();
  const a = await from.locator(".grip").boundingBox();
  const b = await to.boundingBox();
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
  await page.mouse.down();
  await page.mouse.move(a.x + 10, (a.y + b.y) / 2, { steps: 4 });
  await page.mouse.move(a.x + 10, b.y + b.height / 2, { steps: 6 });
  await wait(120);
  await page.mouse.up();
  await page.waitForSelector(`${where} .tracks:not(.dragging)`);
}

/** Parle au cœur, sans passer par l'écran. */
const call = async (name, args = {}) => (await (await fetch(`http://127.0.0.1:${PORT}/commande/${name}`, { method: "POST", body: JSON.stringify(args) })).json()).ok;

let failed = 0;
async function test(name, job) {
  const wanted = only.startsWith("@") ? part === only.slice(1) : name.includes(only);
  if (part && !wanted) return;
  const t = Date.now();
  noise.length = 0;
  try {
    await job();
    if (noise.length) throw new Error("dans la console : " + noise.join(" | ").slice(0, 400));
    console.log(`ok     ${name} (${Date.now() - t} ms)`);
  } catch (e) {
    failed++;
    console.log(`ÉCHEC  ${name} : ${e.message.split("\n").slice(0, 3).join(" ")}`);
    await page.screenshot({ path: join(results, name.replace(/\W+/g, "-") + ".png") }).catch(() => {});
  }
}

await page.goto(`http://127.0.0.1:${PORT}/`);

await test("premier lancement", async () => {
  await page.waitForSelector("text=Où est ta musique ?");
  same(await page.evaluate(() => { const p = document.querySelector(".page"); return p.scrollHeight - p.clientHeight; }), 0, "l'accueil tient sans défiler :");
  await page.click("text=Choisir un dossier");
  await page.waitForSelector(".card");
  await until("tous les albums", async () => (await page.locator(".card").count()) === 6 || (await page.locator(".card").count()));
  await page.waitForSelector("text=6 albums");
  await page.waitForSelector("text=Dernier album ajouté");
});

part = "lecture";

await test("un album s'enchaîne tout seul, puis s'arrête au début", async () => {
  await page.locator(".card", { hasText: "Marée haute" }).hover();
  await page.click('role=button[name="Lire Marée haute"]');
  const seen = [];
  const start = Date.now();
  await until("les trois morceaux puis l'arrêt", async () => {
    const t = await title();
    if (seen.at(-1) !== t) seen.push(t);
    return seen.length >= 4 && !(await playing()) ? true : seen;
  }, 12000);
  same(seen, ["Premier rivage", "Sel et lumière", "Les bouées", "Premier rivage"]);
  // Six secondes de musique : pas de blanc notable entre les morceaux.
  const took = Date.now() - start;
  if (took > 8200 || took < 5500) throw new Error(`enchaînement en ${took} ms`);
  await until("le retour à zéro", async () => (await time()) === 0);
});

await test("avancer, reculer, pause", async () => {
  await open("Cercle lent");
  await row("Spirale").locator(".hit").click();
  await until("la lecture", async () => (await playing()) && (await time()) >= 1);
  const bar = await page.locator(".progress .sl").boundingBox();
  await page.mouse.click(bar.x + bar.width / 2, bar.y + bar.height / 2);
  await until("le milieu", async () => { const t = await time(); return (t >= 44 && t <= 47) || t; });
  await page.keyboard.press("Space");
  await until("la pause", async () => !(await playing()));
  const at = await time();
  await wait(700);
  same(await time(), at, "l'heure continue pendant la pause :");
  await page.keyboard.press("Space");
  await until("la reprise", playing);
  await page.keyboard.press("Shift+ArrowRight");
  await until("dix secondes plus loin", async () => { const t = await time(); return (t >= at + 9 && t <= at + 13) || t; });
  await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("Shift+ArrowLeft");
  await until("vingt secondes plus tôt", async () => { const t = await time(); return (t >= at - 11 && t <= at - 6) || t; });
  // Le fichier arrive par bouts d'un méga-octet : chaque endroit doit se lire, dans n'importe quel ordre.
  for (const part of [0.9, 0.15, 0.7]) {
    await page.mouse.click(bar.x + bar.width * part, bar.y + bar.height / 2);
    await until("la musique à " + part, async () => { const t = await time(); return (t >= 90 * part && t <= 90 * part + 4 && (await playing())) || t; });
    const from = await time();
    await until("elle avance", async () => (await time()) > from);
  }
  // Glisser tout au bout : le morceau se termine, sans planter.
  await page.mouse.move(bar.x + bar.width / 2, bar.y + bar.height / 2);
  await page.mouse.down();
  await page.mouse.move(bar.x + bar.width + 60, bar.y, { steps: 8 });
  await page.mouse.up();
  await until("la fin", async () => !(await playing()) || (await time()));
  same(await title(), "Spirale");
});

await test("suivant, précédent, cliquer encore met en pause", async () => {
  await open("Porte du sud");
  same(await listed(), ["Midi aux arcades", "Ocre", "La place vide", "Brique après brique"]);
  await row("Ocre").locator(".hit").click();
  await until("Ocre", async () => (await title()) === "Ocre" && (await playing()));
  await page.keyboard.press("Control+ArrowRight");
  await until("La place vide", async () => (await title()) === "La place vide" && (await playing()));
  await page.keyboard.press("Control+ArrowLeft");
  await until("Ocre", async () => (await title()) === "Ocre");
  await row("Ocre").locator(".hit").click();
  await until("la pause", async () => !(await playing()));
  await page.click('role=button[name="Continuer"]');
  await until("la reprise", playing);
  await page.click('.hero >> role=button[name="Pause"]');
  await until("la pause", async () => !(await playing()));
});

await test("la file : ajouter, retirer, déplacer, vider", async () => {
  await open("Cercle lent");
  await row("Spirale").locator(".hit").click();
  await open("Porte du sud");
  for (const t of ["Ocre", "La place vide", "Midi aux arcades"]) {
    await row(t).click({ button: "right" });
    await menu("Ajouter à la file d’attente");
  }
  await row("Brique").click({ button: "right" });
  await menu("Lire ensuite");
  await until("la file", async () => JSON.stringify(await queue()) === JSON.stringify(["Brique après brique", "Ocre", "La place vide", "Midi aux arcades"]) || (await queue()));
  await drag(row("Midi", ".queue"), row("Ocre", ".queue"), ".queue");
  same(await queue(), ["Brique après brique", "Midi aux arcades", "Ocre", "La place vide"], "déplacé :");
  await row("Ocre", ".queue").hover();
  await row("Ocre", ".queue").locator('role=button[name="Retirer de la file"]').click();
  same(await queue(), ["Brique après brique", "Midi aux arcades", "La place vide"], "retiré :");
  // Échap pendant un déplacement : rien ne bouge.
  await row("Brique", ".queue").hover();
  const g = await row("Brique", ".queue").locator(".grip").boundingBox();
  await page.mouse.move(g.x + 8, g.y + 10);
  await page.mouse.down();
  await page.mouse.move(g.x + 8, g.y + 140, { steps: 5 });
  await wait(80);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  same(await queue(), ["Brique après brique", "Midi aux arcades", "La place vide"], "annulé :");
  await row("Midi", ".queue").locator(".hit").click();
  await until("Midi aux arcades", async () => (await title()) === "Midi aux arcades");
  same(await queue(), ["La place vide"]);
  await page.click(".queue >> text=Vider");
  await page.waitForSelector("text=C’est le dernier morceau.");
  await page.keyboard.press("Space");
});

await test("mélanger et répéter", async () => {
  await open("Jardin d'hiver");
  await page.click('role=button[name="Aléatoire"]');
  await until("la lecture", playing);
  same([await title(), ...(await queue())].sort(), ["Bouture", "Lierre", "Rosée", "Serre chaude"]);
  await page.click('role=button[name="Arrêter le mélange"]');
  const all = ["Serre chaude", "Bouture", "Lierre", "Rosée"];
  same(await queue(), all.slice(all.indexOf(await title()) + 1), "l'ordre revient :");
  await page.click('role=button[name="Répéter la file"]');
  await page.click('role=button[name="Répéter ce morceau"]');
  const now = await title();
  await wait(3200);
  same([await title(), await playing()], [now, true], "le morceau se répète :");
  await page.click('role=button[name="Ne plus répéter"]');
  await page.click('.player >> role=button[name="Pause"]');
});

await test("fenêtre étroite", async () => {
  const width = () => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  await page.setViewportSize({ width: 900, height: 600 });
  await nav("Bibliothèque");
  await until("la file se cache, rien ne dépasse", async () => (await page.locator("aside.queue").count()) + (await width()) === 0);
  await page.click('role=button[name="Montrer la file d’attente"]');
  same(await page.locator("aside.queue").count(), 1);
  await page.keyboard.press("Escape");
  same(await page.locator("aside.queue").count(), 0, "Échap la referme :");
  const cut = await page.evaluate(() => { const c = document.querySelector(".now .cover").getBoundingClientRect(), t = document.querySelector(".now .title").getBoundingClientRect(); return t.left >= c.right; });
  same(cut, true, "le titre ne passe pas sous la pochette :");
  await page.setViewportSize({ width: 1360, height: 880 });
  await until("elle revient dans une grande fenêtre", async () => (await page.locator("aside.queue").count()) === 1);
});

await test("les touches du navigateur ne coupent pas la musique", async () => {
  await nav("Bibliothèque");
  await page.evaluate(() => (window.sameScreen = true));
  const field = page.locator("input[type=search]");
  for (const key of ["F5", "Control+r", "F3", "F7", "Control+p"]) {
    await field.press(key);
    await page.keyboard.press(key);
  }
  await wait(300);
  same(await page.evaluate(() => window.sameScreen), true, "la page s'est rechargée :");
  // Une flèche relâchée ailleurs ne laisse pas le curseur bloqué.
  await open("Marée haute");
  await page.click('role=button[name="Tout lire"]');
  await until("la lecture", playing);
  await page.locator(".progress .sl").focus();
  await page.keyboard.down("Home");
  await page.locator(".buttons .playbtn").focus();
  await page.keyboard.up("Home");
  const shown = () => page.locator(".progress .sl").evaluate((s) => Number(s.style.getPropertyValue("--p")));
  await until("le curseur suit la musique", async () => (await shown()) > 0.1 || (await shown()));
  await page.click('.buttons >> role=button[name="Pause"]');
});

await test("ce que Windows affiche", async () => {
  await open("Marée haute");
  await row("Sel").locator(".hit").click();
  await until("le titre et la pochette", () => page.evaluate(() => {
    const m = navigator.mediaSession.metadata;
    return (m?.title === "Sel et lumière" && m.artist === "Nora Velin" && m.album === "Marée haute" && m.artwork[0]?.src.startsWith("blob:") && navigator.mediaSession.playbackState === "playing") || JSON.stringify([m?.title, m?.artwork[0]?.src]);
  }));
  same(await page.title(), "Sel et lumière · Nora Velin");
  await page.keyboard.press("Space");
  await until("le nom de l'appli en pause", async () => (await page.title()) === "Platine");
});

await test("un fichier disparu se saute", async () => {
  const file = join(music, "Les Arcades", "Porte du sud", "02 Ocre.ogg");
  renameSync(file, file + ".parti");
  await open("Porte du sud");
  await row("Ocre").locator(".hit").click();
  await toast("introuvable");
  await until("le suivant", async () => (await title()) === "La place vide" && (await playing()));
  renameSync(file + ".parti", file);
  noise.length = 0; // la page signale, à raison, le fichier manquant
  await page.keyboard.press("Space");
});

await test("un disque débranché arrête la musique au bout de trois", async () => {
  // Une page neuve : le navigateur garde cinq minutes en mémoire ce qu'il vient de jouer.
  await page.reload();
  await page.waitForSelector("nav");
  renameSync(music, music + "-parti");
  await open("Jardin d'hiver");
  await page.click('role=button[name="Tout lire"]');
  await toast("Trois morceaux de suite ne se lisent pas");
  same([await playing(), await page.locator(".toast.bad").count()], [false, 1], "arrêté, avec un seul message :");
  await nav("Réglages");
  await page.click("text=Actualiser");
  await page.waitForSelector("text=Introuvable : le disque est-il branché ?");
  renameSync(music + "-parti", music);
  await page.click("text=Actualiser");
  await until("retrouvé", async () => (await page.locator(".folders .warn").count()) === 0);
  noise.length = 0;
});

await test("en pause, un disque débranché ne relance rien", async () => {
  await page.reload();
  await page.waitForSelector("nav");
  await open("Cercle lent");
  await row("Spirale").locator(".hit").click();
  await until("la lecture", playing);
  await open("Porte du sud");
  await row("Ocre").click({ button: "right" });
  await menu("Ajouter à la file d’attente");
  await page.keyboard.press("Space");
  await until("en pause", async () => !(await playing()));
  renameSync(music, music + "-parti");
  // Plus loin dans le morceau : cette partie-là n'était pas encore arrivée.
  const bar = await page.locator(".progress .sl").boundingBox();
  await page.mouse.click(bar.x + bar.width * 0.9, bar.y + bar.height / 2);
  await wait(3000);
  same([await title(), await playing()], ["Spirale", false], "toujours en pause :");
  renameSync(music + "-parti", music);
  await page.keyboard.press("Space");
  await until("la suite, au même endroit", async () => ((await title()) === "Spirale" && (await playing()) && (await time()) > 79) || [await title(), await playing(), await time()]);
  await page.keyboard.press("Space");
  noise.length = 0;
});

part = "rangement";

await test("favoris", async () => {
  await open("Jardin d'hiver");
  for (const t of ["Bouture", "Rosée"]) {
    await row(t).hover();
    await row(t).locator('role=button[name="Ajouter aux favoris"]').click();
  }
  await nav("Favoris");
  same(await listed(), ["Rosée", "Bouture"]);
  await page.reload();
  await nav("Favoris");
  await until("toujours là", async () => JSON.stringify(await listed()) === '["Rosée","Bouture"]' || (await listed()));
  await row("Rosée").hover();
  await row("Rosée").locator('role=button[name="Retirer des favoris"]').click();
  same(await listed(), ["Bouture"]);
});

await test("playlists", async () => {
  await nav("Playlists");
  await page.click("text=Créer une playlist");
  await page.keyboard.press("Enter");
  await page.waitForSelector("text=Donne un nom à ta playlist.");
  await page.keyboard.type("Route de nuit");
  await page.keyboard.press("Enter");
  await page.waitForSelector('h1 >> text="Route de nuit"');
  await nav("Bibliothèque");
  await page.click('.card:has-text("Porte du sud")', { button: "right" });
  await menu("Ajouter à une playlist…");
  await menu("Route de nuit");
  await toast("Ajouté à « Route de nuit »");
  await open("Deux lunes");
  await row("Apogée").hover();
  await row("Apogée").locator('role=button[name="Plus d’actions pour Apogée"]').click();
  await menu("Ajouter à une playlist…");
  await menu("Route de nuit");
  await nav("Playlist Route de nuit");
  await until("cinq morceaux", async () => (await listed()).length === 5 || (await listed()));
  await drag(row("Apogée"), row("Midi"), ".page");
  const order = ["Apogée", "Midi aux arcades", "Ocre", "La place vide", "Brique après brique"];
  same(await listed(), order, "déplacé :");
  await row("Ocre").click({ button: "right" });
  await menu("Retirer de la playlist");
  same((await listed()).length, 4);
  await page.click(".toast >> text=Annuler");
  same(await listed(), order, "annulé :");
  await row("Ocre").locator(".hit").focus();
  await page.keyboard.press("Alt+ArrowUp");
  same((await listed())[1], "Ocre", "au clavier :");
  // Une rafale de changements : ce qui est enregistré est bien le dernier, pas un de ceux d'avant.
  await page.evaluate(async () => {
    for (const way of ["ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp", "ArrowDown", "ArrowUp", "ArrowUp", "ArrowUp"]) {
      const hit = [...document.querySelectorAll(".page .track")].find((t) => t.textContent.includes("Ocre")).querySelector(".hit");
      hit.dispatchEvent(new KeyboardEvent("keydown", { key: way, altKey: true, bubbles: true, cancelable: true }));
      await new Promise((r) => requestAnimationFrame(r));
    }
  });
  const shown = await listed();
  await wait(300);
  const kept = await page.evaluate(() => fetch("/commande/library", { method: "POST", body: "{}" }).then((r) => r.json()).then(({ ok }) => ok.playlists[0].tracks.map((id) => ok.tracks.find((t) => t.id === id).title)));
  same(kept, shown, "après une rafale :");
  await page.click('role=button[name="Renommer"]');
  await page.keyboard.type("Autoroute");
  await page.click('[role=dialog] >> text="Renommer"');
  await page.waitForSelector('h1 >> text="Autoroute"');
  await page.reload();
  await nav("Playlist Autoroute");
  await until("toujours dans l'ordre", async () => (await listed())[1] === "Ocre" || (await listed()));
  await page.click('.hero >> role=button[name="Plus d’actions"]');
  await menu("Supprimer…");
  await page.click('[role=dialog] >> role=button[name="Supprimer"]');
  await until("disparue de la barre", async () => (await page.locator('nav >> role=button[name="Playlist Autoroute"]').count()) === 0);
  await nav("Playlists");
  await page.waitForSelector("text=Aucune playlist");
});

await test("recherche", async () => {
  await page.keyboard.press("Control+f");
  await page.keyboard.type("ete");
  await page.waitForSelector("text=Été double");
  await until("les bons titres", async () => (await listed()).length === 4 || [await page.inputValue("input[type=search]"), await listed()]);
  await page.click('.card .hit[aria-label^="Album Été double"]');
  await page.waitForSelector('h1 >> text="Été double"');
  await page.keyboard.press("Alt+ArrowLeft");
  same(await page.inputValue("input[type=search]"), "ete", "la recherche attend le retour :");
  await page.fill("input[type=search]", "zzzz");
  await page.waitForSelector("text=Rien pour « zzzz »");
  await page.press("input[type=search]", "Escape");
  await page.waitForSelector(".hero");
  // Écrire une espace dans la recherche n'arrête pas la musique.
  const was = await playing();
  await page.fill("input[type=search]", "");
  await page.type("input[type=search]", "la place");
  same(await playing(), was);
  await until("La place vide", async () => (await listed())[0] === "La place vide");
  await page.press("input[type=search]", "Escape");
});

await test("artistes et invités", async () => {
  await page.click('role=tab[name="Artistes"]');
  await page.click('.card .hit[aria-label="Artiste Milo Sand"]');
  await page.waitForSelector('h1 >> text="Milo Sand"');
  same((await listed()).sort(), ["Apogée", "Orbite basse", "Quai désert", "Éclipse"]);
  await page.click('.card .hit[aria-label^="Album Deux lunes"]');
  await page.waitForSelector('h1 >> text="Deux lunes"');
  await page.click('.back >> text="Milo Sand"');
  await page.waitForSelector('h1 >> text="Milo Sand"');
  await page.click('.back >> text="Bibliothèque"');
});

await test("retirer un dossier, puis le remettre", async () => {
  await nav("Réglages");
  await page.getByRole("button", { name: "Retirer " + music }).click();
  await page.keyboard.press("Escape");
  same(await page.locator(".folders li").count(), 1, "Échap annule :");
  await page.getByRole("button", { name: "Retirer " + music }).click();
  await page.click('[role=dialog] >> role=button[name="Retirer"]');
  await until("plus de dossier", async () => (await page.locator(".folders li").count()) === 0);
  await nav("Bibliothèque");
  await page.click("text=Utiliser mon dossier Musique");
  await page.click('role=tab[name="Albums"]');
  await page.waitForSelector("text=6 albums");
  await nav("Favoris");
  same(await listed(), ["Bouture"], "le favori est revenu :");
});

await test("une longue liste reste entière quand on y revient", async () => {
  // Assez de morceaux pour que tous ne soient pas à l'écran : seules les lignes visibles existent.
  const many = join(home, "Beaucoup");
  mkdirSync(many);
  for (let i = 1; i <= 150; i++) copyFileSync(join("coeur", "tests", "sons", "nu.opus"), join(many, `Zoé - Longue liste ${String(i).padStart(3, "0")}.opus`));
  await call("add_folder", { path: many });
  await until("la lecture du dossier", async () => !(await call("scan_status")).running, 20000);
  const ids = (await call("library")).tracks.filter((t) => t.artist === "Zoé").sort((a, b) => a.title.localeCompare(b.title)).map((t) => t.id);
  same(ids.length, 150, "morceaux trouvés :");
  await call("create_playlist", { name: "Interminable", tracks: ids });
  await page.reload();
  await page.waitForSelector("nav");
  /** Descend tout en bas, et dit ce qui se voit vraiment à l'écran. */
  const bottom = async () => {
    await page.waitForSelector(".page .tracks");
    await page.evaluate(() => { const s = document.querySelector(".page"); s.scrollTop = s.scrollHeight; });
    await wait(200);
    return page.evaluate(() => {
      const b = document.querySelector(".page").getBoundingClientRect();
      return [...document.querySelectorAll(".page .track .title")].filter((t) => { const r = t.getBoundingClientRect(); return r.bottom > b.top && r.top < b.bottom; }).map((t) => t.textContent);
    });
  };
  await nav("Bibliothèque");
  await page.click('role=tab[name="Titres"]');
  const first = await bottom();
  if (first.length < 5) throw new Error("dès la première fois : " + first);
  await nav("Réglages");
  await nav("Bibliothèque");
  same(await bottom(), first, "en revenant :");
  await nav("Playlists");
  await page.click('[aria-label="Playlist Interminable"]');
  const list = await bottom();
  same(list.at(-1), "Longue liste 150", "au bout de la playlist :");
  await row("Longue liste 149").locator(".hit").click();
  await until("le morceau du bas se joue", async () => (await title()) === "Longue liste 149" && (await playing()));
  await nav("Bibliothèque");
  await page.click('role=tab[name="Artistes"]');
  await page.click('[aria-label^="Artiste Zoé"]');
  same((await bottom()).length >= 5, true, "la page de l'artiste :");
});

await test("un lien YouTube devient un morceau", async () => {
  await nav("Bibliothèque");
  await page.click('role=tab[name="Titres"]');
  await page.click('role=button[name="Ajouter un lien"]');
  const field = page.getByRole("textbox", { name: "Lien" });
  await page.waitForSelector("text=le convertit en MP3 et le range dans «");
  await field.fill("https://exemple.fr/video");
  await page.keyboard.press("Enter");
  await page.waitForSelector("[role=dialog] >> text=Ce n'est pas le lien d'une vidéo YouTube.");
  await page.screenshot({ path: join(results, "lien-demande.png") });
  await field.fill("https://youtu.be/lent0000001?si=x");
  await page.click('[role=dialog] >> role=button[name="Ajouter"]');
  const bar = page.locator('[aria-label="Sons ajoutés"]');
  // Windows examine longtemps un programme qu'il n'a jamais vu.
  await bar.locator("text=/téléchargement [1-9]/").waitFor({ timeout: 40000 });
  await bar.locator("text=Neige d'avril: la suite?").waitFor();
  // Collé n'importe où, un lien demande tout de suite à être ajouté.
  const paste = async (url) => {
    await until("la fenêtre d'avant est partie", async () => (await page.locator("[role=dialog]").count()) === 0);
    await page.evaluate((url) => { const d = new DataTransfer(); d.setData("text", url); document.body.dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, cancelable: true })); }, url);
    same(await field.inputValue(), url);
    await page.click('[role=dialog] >> role=button[name="Ajouter"]');
  };
  await paste("https://www.youtube.com/playlist?list=PLessai_essai");
  await bar.locator("text=puis 1 autre").waitFor();
  await page.screenshot({ path: join(results, "lien-arrive.png") });
  // Arrêter celui-ci laisse passer la liste, dont une vidéo est privée.
  await bar.getByRole("button", { name: "Arrêter" }).click();
  await page.click('role=menuitem[name="Arrêter ce son"]');
  // Une liste ne parle qu'une fois, à la fin. Sans optimisation, la conversion est lente sur une machine occupée.
  await toast("2 sons ajoutés à ta bibliothèque, 1 son n’a pas pu venir", 60000);
  same(await page.locator(".toast").count(), 1, "les messages :");
  await until("plus rien n'arrive", async () => (await bar.count()) === 0);
  same((await listed()).slice(0, 2).sort(), ["Mars en été", "Piscine vide"], "les derniers arrivés :");
  // Dans la recherche aussi, et le même lien ne fait pas deux morceaux.
  await page.keyboard.press("Control+f");
  await page.keyboard.type("youtu.be/liste000002");
  await page.click('.page >> role=button[name="Ajouter"]');
  await toast("« Piscine vide » est déjà dans ta bibliothèque");
  // Le message de la liste est parfois encore là, avec le même bouton.
  await page.locator(".toast", { hasText: "déjà" }).getByRole("button", { name: "Écouter" }).click();
  await until("il se joue", async () => (await title()) === "Piscine vide" && (await playing()));
  await page.keyboard.press("Escape");
  await page.click('.buttons >> role=button[name="Pause"]');
  // Une liste dont YouTube s'agace : ce qui est venu reste, et Platine dit comment avoir la suite.
  await paste("https://www.youtube.com/playlist?list=PLlongue_longue");
  await toast("YouTube trouve que ce PC lui demande trop de choses", 40000);
  await until("plus rien n'arrive", async () => (await bar.count()) === 0);
  // Tout arrêter, d'un coup.
  await paste("https://youtu.be/lent0000002");
  await paste("https://www.youtube.com/playlist?list=PLessai_essai");
  await bar.locator("text=puis 1 autre").waitFor();
  await bar.getByRole("button", { name: "Arrêter" }).click();
  await page.click('role=menuitem[name="Tout arrêter"]');
  await until("plus rien n'arrive", async () => (await bar.count()) === 0);
});

part = "iPhone et web";

/** Un iPhone imité : il ne sait que ce que le QR code lui a dit. */
const phone = { id: "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE", name: "iPhone de Nora" };
const sign = (key, ...parts) => createHmac("sha256", key).update(parts.join("\n")).digest();
async function ask(method, path, body = "") {
  const t = String(Math.floor(Date.now() / 1000));
  const s = sign(phone.key, method, path, t, createHash("sha256").update(body).digest("hex")).toString("hex");
  const r = await fetch(`${phone.base}${path}?a=${phone.id}&t=${t}&s=${s}`, { method, headers: { Platine: version }, ...(body && { body }) });
  return { status: r.status, body: await r.json().catch(() => null) };
}

await test("relier un iPhone", async () => {
  await nav("Réglages");
  await page.click("text=Afficher le QR code");
  // Lu sur une photo de l'écran, comme le ferait l'appareil photo.
  const photo = async () => {
    const shot = (await page.locator(".qr").screenshot()).toString("base64");
    const { w, h, dots } = await page.evaluate(async (shot) => {
      const i = new Image();
      i.src = "data:image/png;base64," + shot;
      await i.decode();
      const c = Object.assign(document.createElement("canvas"), { width: i.width, height: i.height }).getContext("2d");
      c.drawImage(i, 0, 0);
      return { w: i.width, h: i.height, dots: [...c.getImageData(0, 0, i.width, i.height).data] };
    }, shot);
    return readQr(new Uint8ClampedArray(dots), w, h)?.data ?? "";
  };
  await until("le QR code se lit", async () => (await photo()).startsWith("platine://relier?") || "illisible");
  const link = new URL((await photo()).replace("platine://relier", "http://x/"));
  const code = link.searchParams.get("c");
  same((await page.textContent(".code")).replaceAll("-", ""), code, "le code à recopier :");
  // Windows n'a pas encore dit oui.
  await page.click('.warn-box >> role=button[name="Autoriser"]');
  await until("plus d'avertissement", async () => (await page.locator(".warn-box").count()) === 0);
  phone.base = `http://127.0.0.1:${link.searchParams.get("p")}`;
  const time = Math.floor(Date.now() / 1000);
  const r = await fetch(phone.base + "/relier", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: phone.id, name: phone.name, time, proof: sign(code, "relier", phone.id, phone.name, String(time)).toString("hex") }) });
  same([r.status, (await r.json()).proof], [200, sign(code, "pc", phone.id).toString("hex")]);
  phone.key = sign(code, "appareil", phone.id);
  await toast("iPhone de Nora est relié à ce PC");
  await page.waitForSelector("text=Connecté maintenant");
  same(await page.locator(".qr").count(), 0, "le code a disparu :");
  await page.click("text=Démarrer Platine avec Windows");
  await until("le réglage est pris", async () => page.locator('role=switch[name=/Démarrer Platine/]').isChecked());
});

await test("ce que fait l'iPhone se voit sur le PC", async () => {
  const { tracks } = (await ask("GET", "/bibliotheque")).body;
  await nav("Favoris");
  const before = await listed();
  const t = tracks.find((t) => t.title === "Lierre");
  same((await ask("POST", "/commande/set_favorite", JSON.stringify({ id: t.id, on: true }))).status, 200);
  await until("le favori arrive", async () => (await listed()).includes("Lierre") || (await listed()), 8000);
  same((await ask("POST", "/commande/set_favorite", JSON.stringify({ id: t.id, on: false }))).status, 200);
  await until("et repart", async () => JSON.stringify(await listed()) === JSON.stringify(before) || (await listed()), 8000);
});

await test("une nouvelle version s'annonce, et s'installe quand on veut", async () => {
  const box = page.locator('section[aria-label="Mises à jour"]');
  await nav("Réglages");
  await box.locator(`text=Platine ${version} est à jour.`).waitFor();
  same(await box.locator("li").allTextContents(), ["Une chose"]);
  const update = page.getByRole("button", { name: "Mettre à jour iPhone de Nora" });
  await until("l'iPhone a dit sa version : rien à faire", async () => (await update.count()) === 0);
  Object.assign(news, { version: "99.0.0", notes: ["Les liens `YouTube`", "Suis [ces étapes](https://exemple.fr/)"] });
  await box.getByRole("button", { name: "Vérifier" }).click();
  await box.locator("text=Platine 99.0.0 est prêt.").waitFor();
  same(await page.locator("nav .nav-dot").count(), 1, "un point sur les réglages :");
  same(await box.locator("li").allTextContents(), ["Les liens YouTube", "Suis ces étapes"]);
  await box.locator("text=Mettre à jour Platine tout seul").click();
  await until("le réglage est retenu", async () => (await (await fetch(`http://127.0.0.1:${PORT}/commande/update`, { method: "POST", body: "{}" })).json()).ok.auto === false);
  await box.locator("text=Mettre à jour Platine tout seul").click();
  // L'iPhone, lui, a besoin d'un coup de main.
  await update.click();
  await page.waitForSelector("text=« Platine-99.0.0.ipa » est dans tes téléchargements.");
  // Ailleurs dans Platine, un message suffit. Et il ne revient pas sans cesse.
  await call("set_note", { key: "version", value: "0.0.1" });
  await page.reload();
  // Le second message prend la place du premier, parfois aussitôt.
  await page.waitForSelector(`.toast >> text=/Platine (${version.replaceAll(".", "\\.")} est installé|99\\.0\\.0 est prêt)/`);
  await toast("Platine 99.0.0 est prêt");
  const asked = page.waitForResponse((r) => r.url().endsWith("/commande/update_install"));
  await page.click('.toast >> role=button[name="Installer"]');
  same(await (await asked).json(), { ok: null });
  Object.assign(news, { version, notes: ["Une chose"] });
  await call("update_look");
});

await test("se retrouve après une fermeture", async () => {
  await open("Cercle lent");
  await row("Spirale").locator(".hit").click();
  const bar = await page.locator(".progress .sl").boundingBox();
  await page.mouse.click(bar.x + bar.width * 0.6, bar.y + bar.height / 2);
  await until("54 s", async () => { const t = await time(); return (t >= 53 && t < 57) || t; });
  const volume = await page.locator(".volume .sl").boundingBox();
  await page.mouse.click(volume.x + volume.width * 0.3, volume.y + volume.height / 2);
  await page.keyboard.press("Space");
  const at = await time();
  await wait(700);
  await nav("Bibliothèque");
  await page.click('role=tab[name="Titres"]');
  await page.goto("about:blank");
  bench.kill();
  await new Promise((r) => bench.once("exit", r));
  await startBench();
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await until("Spirale", async () => (await page.locator(".player .title").count()) > 0 && (await title()) === "Spirale");
  same([await playing(), await time()], [false, at], "en pause, au même endroit :");
  await until("le volume", async () => { const v = Number(await page.locator(".volume .sl").getAttribute("aria-valuenow")); return Math.abs(v - 30) <= 2 || v; });
  await page.waitForSelector("text=Reprendre où tu t’es arrêté");
  same(await page.getAttribute('role=tab[name="Titres"]', "aria-selected"), "true", "l'onglet :");
  await page.click('.hero >> role=button[name="Continuer"]');
  await until("la suite", async () => { const t = await time(); return ((await playing()) && t > at && t < at + 5) || t; });
});

await test("mettre sa musique en ligne", async () => {
  await nav("Réglages");
  const box = page.locator('section[aria-label="Écouter hors de chez toi"]');
  await box.locator("text=Commencer").click();
  await box.getByLabel("keyID").fill("0035a1b2c3d4e5f0000000001");
  await box.getByLabel("applicationKey").fill("K003faux");
  await box.locator("text=Relier").click();
  await box.locator("text=Backblaze ne reconnaît pas cette clé").waitFor();
  await box.screenshot({ path: join(results, "web-etapes.png") });
  noise.length = 0;
  await hosted("lent/120");
  await box.getByLabel("applicationKey").fill("K003essaiEssaiEssaiEssaiEssaiEs");
  await page.keyboard.press("Enter");
  await box.locator("text=Envoi de ta musique").waitFor();
  await until("un premier morceau", async () => Number(await box.locator("[role=progressbar]").getAttribute("aria-valuenow").catch(() => 0)) > 0);
  await box.screenshot({ path: join(results, "web-envoi.png") });
  await box.locator("text=Mettre en pause").click();
  await box.locator("text=En pause").waitFor();
  // Ceux qui étaient déjà partis arrivent.
  await wait(600);
  const before = (await hosted()).names.length;
  await wait(500);
  same((await hosted("lent/0")).names.length, before, "en pause, rien ne part :");
  await box.locator("text=Reprendre").click();
  await box.locator("text=21 titres en ligne").waitFor({ timeout: 15000 * PATIENCE });
  same((await hosted()).names.filter((n) => n.startsWith("morceaux/")).length, 21, "chez l'hébergeur :");
  await box.screenshot({ path: join(results, "web-en-ligne.png") });
});

await test("l'iPhone reçoit sa clé pour le web, et la copie suit le PC", async () => {
  const { sealed } = (await ask("GET", "/web")).body;
  const b = Buffer.from(sealed, "hex");
  const d = createDecipheriv("chacha20-poly1305", sign(phone.key, "web"), b.subarray(0, 12), { authTagLength: 16 });
  d.setAuthTag(b.subarray(-16));
  const pass = JSON.parse(Buffer.concat([d.update(b.subarray(12, -16)), d.final()]).toString());
  same([pass.url, pass.region, (await hosted()).keys.sort()], [HOST, "essai", ["essai", "platine-iphone", "platine-pc"]]);
});

await test("une clé retirée sur le site se dit, et se remplace", async () => {
  // Backblaze ne connaît plus la clé du PC : au prochain envoi, il refuse.
  await hosted("oublie");
  const box = page.locator('section[aria-label="Écouter hors de chez toi"]');
  await box.locator("text=Mettre en pause").click();
  await box.locator("text=Reprendre").click();
  await box.locator("text=Backblaze refuse cette clé").waitFor({ timeout: 15000 * PATIENCE });
  await box.locator("text=Relier à nouveau").click();
  await box.getByLabel("keyID").fill("0035a1b2c3d4e5f0000000001");
  await box.getByLabel("applicationKey").fill("K003essaiEssaiEssaiEssaiEssaiEs");
  await box.locator("button[type=submit]").click();
  await box.locator("text=21 titres en ligne").waitFor({ timeout: 15000 * PATIENCE });
  await box.locator("text=Effacer du web").click();
  await page.click('[role=dialog] >> role=button[name="Effacer"]');
  await toast("Ta musique s’efface du web");
  await box.locator("text=Commencer").waitFor();
  same((await hosted()).keys, ["essai"], "plus aucune clé de Platine :");
});

await test("un iPhone relié le reste, jusqu'à ce qu'on le retire", async () => {
  same((await ask("GET", "/bibliotheque")).status, 200, "après un redémarrage :");
  await nav("Réglages");
  await page.click("text=Laisser mes appareils écouter");
  await until("la porte est fermée", () => fetch(phone.base).then(() => "ouverte", () => true));
  await page.click("text=Laisser mes appareils écouter");
  await until("elle se rouvre", () => ask("GET", "/bibliotheque").then((r) => r.status === 200 || r.status, () => "fermée"));
  await page.click('role=button[name="Retirer iPhone de Nora"]');
  await page.click('[role=dialog] >> role=button[name="Retirer"]');
  await until("il n'est plus dans la liste", async () => (await page.locator("text=iPhone de Nora").count()) === 0);
  same(await ask("GET", "/bibliotheque"), { status: 401, body: { error: "inconnu", time: (await ask("GET", "/bibliotheque")).body.time } });
});

await browser.close();
host.kill();
github.close();
bench.kill();
await new Promise((r) => bench.once("exit", r));
if (existsSync(home)) rmSync(home, { recursive: true, force: true, maxRetries: 5 });
console.log(failed ? `\n${failed} essai(s) en échec` : "\nTout est bon.");
process.exit(failed ? 1 : 0);
