"""Refresh the ?v= numbers in site/index.html after a change to the website's scripts or styles.

Browsers keep files for a while. A new number makes them fetch the changed file.
"""
import hashlib
import pathlib
import re

site = pathlib.Path(__file__).resolve().parent.parent / "site"
page = site / "index.html"


def number(match):
    data = (site / match[1]).read_bytes().replace(b"\r\n", b"\n")
    return f"{match[1]}?v={hashlib.sha256(data).hexdigest()[:8]}"


before = page.read_bytes().decode("utf-8")
after = re.sub(r"((?:css|js)/[\w-]+\.(?:css|js)|roadmap\.js)\?v=\w+", number, before)
page.write_bytes(after.encode("utf-8"))
print("site/index.html", "is up to date" if after == before else "has new version numbers")
