from . import mail


def announce(customers, code):
    """Sends a coupon to every customer. `customers` has name and email."""
    for customer in customers:
        mail.send(customer["email"], "쿠폰이 도착했습니다", f"{customer['name']}님, 쿠폰 번호는 {code}입니다.")
