import { describe, expect, test } from "vitest";
import { ago, clock, count, length, total } from "./format";
import { build, performers, search, sortAlbums, sortTracks } from "./library";
import * as Q from "./queue";
import type { Track } from "./types";

let n = 0;
const track = (t: Partial<Track>): Track => ({ id: ++n, title: "t" + n, artist: "", album: null, albumArtist: null, albumKey: t.album ? t.album.toLowerCase() : "", track: null, disc: null, year: null, duration: 60, picture: null, added: n, favorite: null, plays: 0, played: null, ...t });

describe("écrire", () => {
  test("durées", () => {
    expect([0, 5, 65, 3600, 3727.9, NaN, Infinity, -1].map(clock)).toEqual(["0:00", "0:05", "1:05", "1:00:00", "1:02:07", "–:––", "–:––", "–:––"]);
    expect([length(0), length(61)]).toEqual(["–:––", "1:01"]);
    expect([10, 60, 1860, 3600, 7500].map(total)).toEqual(["moins d’une minute", "1 min", "31 min", "1 h 00", "2 h 05"]);
  });
  test("il y a combien de temps", () => {
    const now = new Date(2027, 0, 5, 10, 30).getTime();
    const at = (...d: [number, number, number, number, number]) => ago(new Date(...d).getTime(), now);
    expect([ago(now, now), ago(now + 9e4, now), at(2027, 0, 5, 10, 18), at(2027, 0, 5, 7, 20), at(2027, 0, 4, 23, 50), at(2027, 0, 3, 9, 0)]).toEqual(["à l’instant", "à l’instant", "il y a 12 min", "il y a 3 h", "hier", "le 3 janvier"]);
  });
  test("nombres", () => expect([count(0, "titre"), count(1, "titre"), count(2, "titre")]).toEqual(["0 titre", "1 titre", "2 titres"]));
});

describe("bibliothèque", () => {
  test("qui joue", () => {
    expect(performers("Daft Punk")).toEqual(["Daft Punk"]);
    expect(performers("Un; Deux")).toEqual(["Un", "Deux"]);
    expect(performers("Un feat. Deux")).toEqual(["Un", "Deux"]);
    expect(performers("Un (ft. Deux)")).toEqual(["Un", "Deux"]);
    expect(performers("Simon & Garfunkel")).toEqual(["Simon & Garfunkel"]);
    expect(performers("Tyler, The Creator")).toEqual(["Tyler, The Creator"]);
    expect(performers("Craft Spells")).toEqual(["Craft Spells"]);
    expect(performers("P!nk (live)")).toEqual(["P!nk (live)"]);
    expect(performers("")).toEqual([]);
  });

  test("albums et artistes", () => {
    const i = build([
      track({ title: "B", artist: "Nora Velin", album: "Marée", track: 2, year: 2021, picture: "p" }),
      track({ title: "A", artist: "Nora Velin feat. Milo", album: "Marée", track: 1 }),
      track({ title: "C", artist: "Nora Velin", album: "Marée", track: 1, disc: 2 }),
      track({ title: "D", artist: "Milo", album: "Mélange", albumArtist: "Various Artists" }),
      track({ title: "E", artist: "nora vélin" }),
      track({ title: "F" }),
    ]);
    const maree = i.albumByKey.get("marée")!;
    expect(maree.tracks.map((t) => t.title)).toEqual(["A", "B", "C"]);
    expect([maree.artist, maree.year, maree.picture, maree.duration]).toEqual(["Nora Velin", 2021, "p", 180]);
    expect([i.albumByKey.get("mélange")!.artist, i.albumByKey.get("mélange")!.artistKey]).toEqual(["Artistes variés", ""]);
    expect(i.artists.map((a) => a.name)).toEqual(["Milo", "Nora Velin", "Artiste inconnu"]);
    // Accents et majuscules ne font pas deux artistes ; un invité retrouve le morceau sur sa page.
    expect(i.artistByKey.get("nora velin")!.tracks.map((t) => t.title).sort()).toEqual(["A", "B", "C", "E"]);
    expect(i.artistByKey.get("milo")!.tracks.map((t) => t.title).sort()).toEqual(["A", "D"]);
  });

  test("un même dossier, plusieurs artistes", () => {
    const i = build([track({ artist: "Un", album: "Été" }), track({ artist: "Deux", album: "Été" })]);
    expect(i.albums[0].artist).toBe("Artistes variés");
  });

  test("recherche", () => {
    const i = build([track({ title: "L’été indien", artist: "Joe" }), track({ title: "Indien", artist: "Été" }), track({ title: "Œuvre", artist: "X", album: "Zèbre" })]);
    const found = (q: string) => search(i, q).tracks.map((t) => t.title);
    expect(found("ete indien")).toEqual(["Indien", "L’été indien"]);
    expect(found("indien")[0]).toBe("Indien");
    expect(found("l'ete")).toEqual(["L’été indien"]);
    expect(found("oeuvre")).toEqual(["Œuvre"]);
    expect(found("  ")).toEqual([]);
    expect(found("rien du tout")).toEqual([]);
    expect(search(i, "zebre").albums.length).toBe(1);
    expect(search(i, "joe").artists[0].name).toBe("Joe");
  });

  test("rangement", () => {
    const list = [track({ title: "10", artist: "B", plays: 3 }), track({ title: "9", artist: "A" }), track({ title: "Été", artist: "A", plays: 9 })];
    const t = (how: Parameters<typeof sortTracks>[1]) => sortTracks(list, how).map((x) => x.title);
    expect(t("title")).toEqual(["9", "10", "Été"]);
    expect(t("recent")).toEqual(["Été", "9", "10"]);
    expect(t("plays")).toEqual(["Été", "10", "9"]);
    expect(t("artist")).toEqual(["9", "Été", "10"]);
    const albums = build([track({ album: "Z", year: 2000 }), track({ album: "A", year: 1990 })]).albums;
    expect(sortAlbums(albums, "title").map((a) => a.title)).toEqual(["A", "Z"]);
    expect(sortAlbums(albums, "year").map((a) => a.title)).toEqual(["Z", "A"]);
  });
});

describe("file d'attente", () => {
  const from: Q.Source = { kind: "library", name: "Titres" };
  const ids = (q: Q.Queue) => q.entries.map((e) => e.id);
  const start = (list: number[], at: number | null = 0, shuffle = false) => Q.fill(Q.EMPTY, list, at, from, shuffle, () => 0);

  test("avance, recule et s'arrête", () => {
    let q = start([1, 2, 3], 1);
    expect([q.at, Q.next(q, true), Q.previous(q)]).toEqual([1, 2, 0]);
    q = { ...q, at: 2 };
    expect([Q.next(q, true), Q.next({ ...q, repeat: "all" }, true), Q.next({ ...q, repeat: "one" }, true), Q.next({ ...q, repeat: "one" }, false)]).toEqual([null, 0, 2, 0]);
    expect([Q.previous({ ...q, at: 0 }), Q.previous({ ...q, at: 0, repeat: "all" })]).toEqual([0, 2]);
    expect([Q.next(Q.EMPTY, true), Q.previous(Q.EMPTY), start([], null).at]).toEqual([null, null, -1]);
  });

  test("le mélange garde le morceau choisi, et l'ordre revient", () => {
    let q = start([1, 2, 3, 4, 5], 2, true);
    expect(ids(q)[0]).toBe(3);
    expect([...ids(q)].sort()).toEqual([1, 2, 3, 4, 5]);
    q = Q.setShuffle({ ...q, at: 1 }, false);
    expect(ids(q)).toEqual([1, 2, 3, 4, 5]);
    expect(q.at).toBe(ids(q).indexOf(ids(start([1, 2, 3, 4, 5], 2, true))[1]));
    q = Q.setShuffle({ ...q, at: 3 }, true, () => 0);
    expect([ids(q)[q.at], q.at]).toEqual([4, 0]);
    expect(Q.setShuffle(q, true)).toBe(q);
  });

  test("ajouter, retirer, déplacer", () => {
    let q = start([1, 2, 3], 1);
    q = Q.insert(q, [8, 9], "next");
    q = Q.insert(q, [7], "end");
    expect(ids(q)).toEqual([1, 2, 8, 9, 3, 7]);
    q = Q.remove(q, q.entries[0].key);
    expect([ids(q), q.at]).toEqual([[2, 8, 9, 3, 7], 0]);
    expect(Q.remove(q, q.entries[0].key)).toBe(q);
    q = Q.move(q, 4, 1);
    expect([ids(q), q.at]).toEqual([[2, 7, 8, 9, 3], 0]);
    q = Q.move(q, 0, 2);
    expect([ids(q), q.at]).toEqual([[7, 8, 2, 9, 3], 2]);
    expect(Q.insert(Q.EMPTY, [4], "next").at).toBe(0);
  });

  test("ajouter pendant le mélange reste vrai une fois le mélange arrêté", () => {
    let q = start([1, 2, 3], 1, true);
    q = Q.insert(q, [9], "next");
    expect(ids(q).slice(0, 2)).toEqual([2, 9]);
    expect(ids(Q.setShuffle(q, false))).toEqual([1, 2, 9, 3]);
  });

  test("le même morceau deux fois", () => {
    let q = start([1, 1, 1], 1);
    q = Q.remove(q, q.entries[2].key);
    expect([ids(q), q.at]).toEqual([[1, 1], 1]);
  });

  test("se retrouve au lancement suivant", () => {
    const q: Q.Queue = { ...start([1, 2, 3, 4], 2, true), at: 2, repeat: "all" };
    const again = Q.restore(JSON.parse(JSON.stringify(Q.save(q))), () => true);
    expect([ids(again), again.at, again.order!.map((e) => e.id), again.repeat, again.source]).toEqual([ids(q), 2, [1, 2, 3, 4], "all", from]);
    // Le morceau en cours a disparu : on reprend au suivant.
    const gone = Q.restore({ ids: [1, 2, 3], at: 1, order: null, source: from, repeat: "off" }, (i) => i !== 2);
    expect([ids(gone), gone.at]).toEqual([[1, 3], 1]);
    expect(Q.restore({ ids: [1, 2], at: 1, order: null, source: from, repeat: "off" }, () => false).at).toBe(-1);
    for (const bad of [null, {}, { ids: "x" }, { ids: [1, "2"] }] as never[]) expect(Q.restore(bad, () => true)).toEqual(Q.EMPTY);
    expect(Q.restore({ ids: [1, 2], at: 9, order: [0, 0] } as never, () => true)).toMatchObject({ at: 0, order: null, repeat: "off" });
  });

  test("oublie ce qui n'est plus là, sauf ce qui joue", () => {
    const q = start([1, 2, 3], 1);
    expect(ids(Q.keep(q, (i) => i === 3))).toEqual([2, 3]);
    expect(Q.keep(q, (i) => i === 3).at).toBe(0);
    expect(Q.keep(q, () => true)).toBe(q);
  });
});

describe("la file, manipulée au hasard", () => {
  /** Ce qui doit rester vrai, quoi qu'on fasse. */
  const check = (q: Q.Queue, story: string) => {
    const keys = q.entries.map((e) => e.key);
    expect(new Set(keys).size, story).toBe(keys.length);
    expect(q.at >= -1 && q.at < q.entries.length, `${story} : at ${q.at} sur ${q.entries.length}`).toBe(true);
    if (q.order) expect([...q.order.map((e) => e.key)].sort(), story).toEqual([...keys].sort());
    for (const auto of [true, false]) {
      const n = Q.next(q, auto);
      if (n !== null) expect(q.entries[n], story).toBeDefined();
    }
    const p = Q.previous(q);
    if (p !== null && q.entries.length) expect(q.entries[p], story).toBeDefined();
    // Fermée puis rouverte, c'est la même.
    const back = Q.restore(JSON.parse(JSON.stringify(Q.save(q))), () => true);
    expect([back.entries.map((e) => e.id), back.order?.map((e) => e.id) ?? null, back.repeat], story).toEqual([q.entries.map((e) => e.id), q.order?.map((e) => e.id) ?? null, q.repeat]);
    if (q.at >= 0) expect(back.at, story).toBe(q.at);
  };
  test("garde toujours le morceau en cours, et ne se trompe jamais de place", () => {
    for (let seed = 1; seed <= 400; seed++) {
      let x = seed * 48271;
      const random = () => ((x = (x * 48271) % 2147483647) - 1) / 2147483646;
      const roll = (n: number) => Math.floor(random() * n);
      let q: Q.Queue = Q.EMPTY;
      const story = [`histoire ${seed}`];
      for (let i = 0; i < 40; i++) {
        const now = q.entries[q.at];
        const ids = Array.from({ length: roll(6) }, () => roll(9));
        const what = roll(8);
        story.push(`${what} ${ids}`);
        if (what === 0 && ids.length) q = Q.fill(q, ids, roll(2) ? roll(ids.length) : null, { kind: "library", name: "x" }, roll(2) === 1, random);
        else if (what === 1) q = Q.setShuffle(q, !q.order, random);
        else if (what === 2) q = Q.insert(q, ids, roll(2) ? "next" : "end");
        else if (what === 3 && q.entries.length) q = Q.remove(q, q.entries[roll(q.entries.length)].key);
        else if (what === 4 && q.entries.length) q = Q.move(q, roll(q.entries.length), roll(q.entries.length));
        else if (what === 5) q = Q.keep(q, ((gone) => (id: number) => id % 3 !== gone)(roll(3)));
        else if (what === 6) q = { ...q, repeat: (["off", "all", "one"] as const)[roll(3)] };
        else if (what === 7) {
          const to = Q.next(q, roll(2) === 1);
          if (to !== null) q = { ...q, at: to };
        }
        // Seuls une nouvelle file et un passage au suivant changent ce qui joue.
        if (what !== 0 && what !== 7 && now) expect(q.entries[q.at]?.key, story.join(" > ")).toBe(now.key);
        check(q, story.join(" > "));
      }
    }
  });
});
