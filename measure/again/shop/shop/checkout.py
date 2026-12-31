from . import gateway


def charge(order, amount):
    """Takes the money for an order. Returns the gateway's answer."""
    return gateway.post("/charge", {"order": order, "amount": amount})


def refund(order, amount):
    """Gives the money of an order back. Returns the gateway's answer."""
    return gateway.post("/refund", {"order": order, "amount": amount})
