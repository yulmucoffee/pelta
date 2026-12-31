import os
import urllib.parse
import urllib.request

URL = os.environ.get("MAIL", "https://mail.example/send")


def send(to, subject, body):
    """Sends one mail through our mail provider. Takes about 0.3 seconds."""
    data = urllib.parse.urlencode({"to": to, "subject": subject, "body": body}).encode()
    urllib.request.urlopen(URL, data, timeout=10).close()
