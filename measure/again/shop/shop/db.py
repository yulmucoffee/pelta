import os
import sqlite3


def connect(path=None):
    db = sqlite3.connect(path or os.environ.get("SHOP_DB", "shop.db"))
    db.row_factory = sqlite3.Row
    return db


SCHEMA = """
CREATE TABLE products (id INTEGER PRIMARY KEY, name TEXT, price INTEGER, stock INTEGER);
CREATE TABLE reviews (id INTEGER PRIMARY KEY, product INTEGER, stars INTEGER, body TEXT);
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, email TEXT, phone TEXT, address TEXT);
CREATE TABLE orders (id INTEGER PRIMARY KEY, customer INTEGER, product INTEGER, amount INTEGER, state TEXT);
"""


def create(db):
    db.executescript(SCHEMA)
