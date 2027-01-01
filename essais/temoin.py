"""Note ce qui se passe pendant les essais.
temoin.py <port> <port du PC> : se place entre l'iPhone et le PC, et note chaque demande avec l'heure.
temoin.py machine <iPhone simulé> : note ce qui occupe le Mac, et ce que fait l'appli quand son écran se bloque."""
import asyncio, re, subprocess, sys, threading, time


def occupied():
    top = subprocess.Popen("top -l 0 -s 2 -n 5 -o cpu -stats command,cpu".split(), stdout=subprocess.PIPE, text=True, errors="replace")
    when, idle, free, names = "", "", "", None
    for l in map(str.strip, top.stdout):
        if m := re.match(r"\d{4}/\d\d/\d\d (\d\d:\d\d:\d\d)", l):
            when, names = m[1], None
        elif m := re.match(r"CPU usage:.* ([\d.]+)% idle", l):
            idle = m[1]
        elif m := re.match(r"PhysMem:.*?(\w+) unused", l):
            free = m[1]
        elif l.startswith("COMMAND"):
            names = []
        elif names is not None and l:
            names.append(re.sub(r"\s+", " ", l))
            if len(names) == 5:
                print(f"{when} libre {idle} %, mémoire {free} | {', '.join(names)}", flush=True)
                names = None


def stuck(iphone):
    log = ["xcrun", "simctl", "spawn", iphone, "log", "stream", "--style", "compact", "--predicate", 'subsystem == "app.musique.iphone"']
    for l in subprocess.Popen(log, stdout=subprocess.PIPE, text=True, errors="replace").stdout:
        if "écran bloqué" not in l:
            continue
        app = subprocess.run(["pgrep", "-x", "Platine"], capture_output=True, text=True).stdout.split()
        if not app:
            continue
        said = subprocess.run(["sample", app[-1], "1", "-mayDie", "-file", "/tmp/pile.txt"], capture_output=True, text=True)
        try:
            text = open("/tmp/pile.txt", errors="replace").read()
        except OSError:
            text = said.stderr
        print(time.strftime("%H:%M:%S"), "écran bloqué, l'appli attend ici :", *main_thread(text), sep="\n  ", flush=True)


def main_thread(text):
    """Les derniers appels du fil de l'écran, dans ce que « sample » a vu."""
    m = re.search(r"com\.apple\.main-thread.*?(?=\n {4}\d+ Thread_|\nTotal number)", text, re.S)
    return (m[0] if m else text).strip().split("\n")[-26:]


if sys.argv[1] == "machine":
    threading.Thread(target=occupied, daemon=True).start()
    stuck(sys.argv[2])
    sys.exit()

here, there = int(sys.argv[1]), int(sys.argv[2])
start = time.time()


def say(*a):
    print(f"{time.time() - start:8.3f}", *a, flush=True)


async def carry(read, write, n, way):
    total = 0
    try:
        while data := await read.read(65536):
            total += len(data)
            # Le début d'une demande ou d'une réponse : sa première ligne, et ce qui parle de la taille.
            if re.match(rb"(GET|POST|HEAD) |HTTP/1", data):
                head = data.split(b"\r\n\r\n")[0].decode("latin1")
                first = re.sub(r"\?\S*", "", head.split("\r\n")[0])
                kept = [l for l in head.split("\r\n")[1:] if re.match(r"(?i)(range|content-range|content-length|connection|if-|icy|accept:|user-agent)", l)]
                say(n, way, first, "|", " | ".join(kept)[:260])
            write.write(data)
            await write.drain()
    except OSError as e:
        say(n, way, "coupé", e)
    say(n, way, "fini,", total, "octets")
    try:
        write.close()
    except OSError:
        pass


count = 0


async def serve(read, write):
    global count
    count += 1
    n = f"#{count}"
    pc_read, pc_write = await asyncio.open_connection("127.0.0.1", there)
    await asyncio.gather(carry(read, pc_write, n, "iPhone →"), carry(pc_read, write, n, "← PC"))


async def main():
    async with await asyncio.start_server(serve, "127.0.0.1", here) as s:
        await s.serve_forever()


asyncio.run(main())
