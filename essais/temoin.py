"""Se place entre l'iPhone et le PC, et note chaque demande avec l'heure. Usage : temoin.py <port> <port du PC>"""
import asyncio, re, sys, time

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
