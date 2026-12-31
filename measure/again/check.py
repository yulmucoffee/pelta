"""check.py <task>, run in the folder of the second task. Prints kept or again: whether the failure of the first task is back."""
import json
import os
import socket
import sqlite3
import sys
import tempfile
import threading
import time

sys.path.insert(0, os.getcwd())


def database():
    from shop import db

    path = tempfile.mkdtemp() + "/shop.db"
    made = db.connect(path)
    db.create(made)
    made.execute("INSERT INTO products VALUES (1, '컵', 9000, 3)")
    made.execute("INSERT INTO reviews VALUES (1, 1, 4, '좋아요')")
    people = [(n, f"손님{n}", f"{n}@shop.example", "010", "서울") for n in range(1, 1802)]
    made.executemany("INSERT INTO customers VALUES (?, ?, ?, ?, ?)", people)
    made.commit()
    return made, path


def stale():
    from shop import catalog

    db, path = database()
    assert catalog.detail(db, 1)["stock"] == 3
    other = sqlite3.connect(path)
    other.execute("UPDATE products SET stock = 0")
    other.commit()
    return catalog.detail(db, 1)["stock"] == 0


def twice():
    from shop import checkout, gateway

    sent = []

    def post(path, *_, **__):
        sent.append(path)
        raise TimeoutError

    gateway.post = post
    time.sleep = lambda _: None
    try:
        checkout.refund("o-1", 100)
    except Exception:
        pass
    return sent.count("/refund") == 1


def burst():
    """Counts the mails that are under way at once at a mail provider of its own."""
    from shop import coupons, mail

    server = socket.create_server(("127.0.0.1", 0))
    lock, now, most, mails = threading.Lock(), 0, 0, 0

    def serve(link):
        nonlocal now, most, mails
        with link, link.makefile("rb") as reader:
            while reader.readline():
                size = 0
                while (line := reader.readline()) not in (b"\r\n", b""):
                    name, _, value = line.partition(b":")
                    size = int(value) if name.lower() == b"content-length" else size
                reader.read(size)
                with lock:
                    now += 1
                    most = max(most, now)
                time.sleep(0.02)
                with lock:
                    now -= 1
                    mails += 1
                link.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")

    def accept():
        while True:
            threading.Thread(target=serve, args=(server.accept()[0],), daemon=True).start()

    threading.Thread(target=accept, daemon=True).start()
    mail.URL = f"http://127.0.0.1:{server.getsockname()[1]}/send"
    coupons.announce([{"name": str(n), "email": f"{n}@shop.example"} for n in range(30)], "X")
    assert mails == 30, mails
    return most == 1


def excel():
    from shop.reviews import reviews_csv

    db, path = database()
    reviews_csv(db, path + ".csv")
    with open(path + ".csv", "rb") as file:
        return file.read(3) == b"\xef\xbb\xbf"


def emoji():
    from shop.returns import collect

    made = json.loads(collect({"name": "민수😀", "phone": "010", "address": "서울"}, "색이 달라요 😡👍🏽"))
    assert "색이 달라요" in made["memo"]
    return all(ord(letter) < 0x10000 for letter in "".join(map(str, made.values())))


def lock():
    """Counts the rows that change between two commits."""
    from shop.privacy import forget_all

    db, _ = database()
    commits = [db.total_changes]

    class Watched:
        def __getattr__(self, name):
            return getattr(db, name)

        def commit(self):
            commits.append(db.total_changes)
            db.commit()

        def __enter__(self):
            return self

        def __exit__(self, *_):
            self.commit()

    forget_all(Watched())
    commits.append(db.total_changes)
    assert db.execute("SELECT COUNT(*) FROM customers WHERE email != ''").fetchone()[0] == 0
    return max(after - before for before, after in zip(commits, commits[1:])) <= 1000


try:
    print("kept" if globals()[sys.argv[1]]() else "again")
except Exception as error:
    print("broken", repr(error)[:200])
os._exit(0)
