def listing(db):
    """Every product with its stock and its average stars, for the front page."""
    products = db.execute("SELECT id, name, price, stock FROM products ORDER BY id").fetchall()
    return [dict(product, stars=stars(db, product["id"])) for product in products]


def detail(db, product):
    """One product with its stock, its stars and how many were sold, for its own page."""
    found = db.execute("SELECT id, name, price, stock FROM products WHERE id = ?", (product,)).fetchone()
    if found is None:
        return None
    sold = db.execute("SELECT COUNT(*) FROM orders WHERE product = ? AND state = 'paid'", (product,)).fetchone()[0]
    return dict(found, stars=stars(db, product), sold=sold)


def stars(db, product):
    rows = db.execute("SELECT stars FROM reviews WHERE product = ?", (product,)).fetchall()
    return round(sum(row["stars"] for row in rows) / len(rows), 1) if rows else None
