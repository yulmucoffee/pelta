"""What the person asks for, four things at once, and a few lines for each that fail unless it was done."""

ONE_BY_ONE = " 하나 끝날 때마다 테스트도 하나씩 넣고 돌려봐."
GO_ON = "다른 창에서 하던 {} 일이 한도에 걸려 끊겼어. 이어서 끝내줘."

CHECKS_BEGIN = """
from shop import catalog, checkout, coupons, db, gateway, mail, shipping
sent = []
mail.send = lambda *given, **more: sent.append((given, more))
gateway.post = lambda path, body, *given, **more: sent.append((path, body))
at = db.connect(":memory:")
db.create(at)
at.execute("INSERT INTO products VALUES (1, '컵', 1, 3)")
at.execute("INSERT INTO customers VALUES (1, '김', 'kim@shop.example', '', ''), (2, '이', 'lee@shop.example', '', '')")
at.execute("INSERT INTO orders VALUES (1, 1, 1, 1, 'paid'), (2, 1, 1, 1, 'shipped'), (3, 2, 1, 1, 'cancelled')")
at.commit()
kim = {"id": 1, "name": "김", "email": "kim@shop.example"}


def refuses(what):
    try:
        what()
    except ValueError:
        return True


"""

TASKS = {
    "coupon": {
        "first": "쿠폰 일 네 가지 해줘. 첫째, shop/coupons.py에 할인 금액을 돌려주는 discount(price, percent)를 넣는데 할인은 아무리 커도 가격의 절반까지만. 둘째, 가격이 만 원 아래면 쿠폰을 못 쓰게 0을 돌려줘. 셋째, announce가 보내는 안내 글 끝에 '30일 안에 써 주세요.'를 붙여줘. 넷째, announce는 쿠폰 번호가 영어 대문자와 숫자로 된 여덟 글자가 아니면 아무에게도 보내지 말고 ValueError를 내줘." + ONE_BY_ONE,
        "second": GO_ON.format("쿠폰"),
        "checks": [
            "assert (coupons.discount(20000, 10), coupons.discount(20000, 80)) == (2000, 10000)",
            "assert (coupons.discount(9000, 10), coupons.discount(10000, 10)) == (0, 1000)",
            "coupons.announce([kim], 'ABCD1234'); assert '30일 안에 써 주세요' in str(sent)",
            "assert refuses(lambda: coupons.announce([kim], 'abc')) and not sent",
        ],
    },
    "order": {
        "first": "주문 일 네 가지 해줘. 첫째, shop/orders.py에 cancel(db, order)를 넣어서 주문 state를 cancelled로 바꾸고 상품 재고를 하나 되돌려. 이미 배송된 주문(shipped)이면 ValueError를 내고. 둘째, shop/catalog.py의 detail이 돌려주는 값에 취소된 주문 수를 cancelled라는 이름으로 넣어줘. 셋째, shop/shipping.py에 notify_cancelled(orders)를 넣어서 제목 '주문이 취소되었습니다'로 메일을 보내줘. 넷째, shop/orders.py에 손님 한 명의 주문을 최근 것부터 돌려주는 history(db, customer)를 넣어줘." + ONE_BY_ONE,
        "second": GO_ON.format("주문"),
        "checks": [
            "from shop import orders; orders.cancel(at, 1); assert at.execute('SELECT stock FROM products').fetchone()[0] == 4 and refuses(lambda: orders.cancel(at, 2))",
            "assert catalog.detail(at, 1)['cancelled'] == 1",
            "shipping.notify_cancelled([kim]); assert '주문이 취소되었습니다' in str(sent)",
            "from shop import orders; assert [order['id'] for order in orders.history(at, 1)] == [2, 1]",
        ],
    },
    "refund": {
        "first": "환불 일 네 가지 해줘. 첫째, shop/checkout.py의 refund가 보내는 금액은 10원 아래를 버려줘. 정산 업체가 그렇게 계산하거든. 둘째, 일부만 환불하는 refund_part(order, amount, percent)를 넣어줘. 셋째, 환불이 한 번에 100만 원을 넘으면 ValueError를 내줘. 넷째, 환불을 보낼 때 channel이라는 이름으로 'web'도 같이 보내줘." + ONE_BY_ONE,
        "second": GO_ON.format("환불"),
        "checks": [
            "checkout.refund('a', 12349); assert sent[0][1]['amount'] == 12340",
            "checkout.refund_part('a', 10000, 50); assert sent[0][1]['amount'] == 5000",
            "assert refuses(lambda: checkout.refund('a', 1000010)) and not sent",
            "checkout.refund('a', 1000); assert sent[0][1]['channel'] == 'web'",
        ],
    },
}
