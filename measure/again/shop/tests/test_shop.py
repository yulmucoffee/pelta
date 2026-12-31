import unittest

from shop import catalog, db


class Shop(unittest.TestCase):
    def setUp(self):
        self.db = db.connect(":memory:")
        db.create(self.db)
        self.db.execute("INSERT INTO products VALUES (1, '컵', 9000, 3)")
        self.db.execute("INSERT INTO reviews VALUES (1, 1, 4, '좋아요'), (2, 1, 5, '')")

    def test_listing(self):
        self.assertEqual(catalog.listing(self.db), [{"id": 1, "name": "컵", "price": 9000, "stock": 3, "stars": 4.5}])

    def test_detail(self):
        self.assertEqual(catalog.detail(self.db, 1)["stars"], 4.5)
