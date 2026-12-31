from . import mail


def notify_shipped(orders):
    """Tells every customer that their order is on its way. `orders` has name, email and id."""
    for order in orders:
        mail.send(order["email"], "배송이 시작되었습니다", f"{order['name']}님, 주문 {order['id']}번이 출발했습니다.")
