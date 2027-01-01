"""Bundle the same art, simulation and interface as the project site. No live web page is trusted."""
from base64 import b64encode
from hashlib import sha256
from html import escape
import json
from pathlib import Path
import re
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

HERE = Path(__file__).parent
SITE = HERE.parents[1] / "site"
DOCS = HERE.parents[1] / "docs"
PREVIEWS = (
    "patrol-1.4.png", "feeding-1.4.png", "hunt-1.4.png", "halberd-1.4.png",
    "launcher-1.2.png", "menu-vienna-1.2.jpg", "bag-1.2.jpg", "boots-1.2.jpg",
)
WEBVIEW = (
    "https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3537.50/"
    "microsoft.web.webview2.1.0.3537.50.nupkg",
    "5ea526bbd728adda0da4d31219267e96460494a427e4894c4e09d9f320f4b9aa",
)
MANAGED = ["Microsoft.Web.WebView2.Core.dll", "Microsoft.Web.WebView2.WinForms.dll"]
# No saves, downloaded SDK directories, captures from local profiles, etc.
MEDIA = {
    "art": {".webp", ".svg", ".bin", ".json"},
    "scenes": {".webp", ".mp4"},
    "fight": {".mp4", ".json", ".webp"},
    "js": {".js"},
    "css": {".css"},
}
REQUIRED = ["index.html", "roadmap.js", "favicon.svg", "js/app.js", "art/title-stack.webp",
            "art/ankh.bin", "scenes/prague-a.mp4", "js/rules.js", "css/app.css"]


def site_files(site):
    paths = [site / name for name in REQUIRED[:3]]
    paths.extend((site / "media").glob("shot-*.jpg"))
    paths.extend(site / "media" / name for name in PREVIEWS)
    for name, extensions in MEDIA.items():
        paths.extend(p for p in (site / name).rglob("*") if p.is_file() and p.suffix in extensions)
    files = {path.relative_to(site).as_posix(): path for path in paths}
    if not set(REQUIRED) <= files.keys():
        raise ValueError("The launcher's website is incomplete. Use the Redemption Gate site/ tree.")
    for name, path in sorted(files.items()):
        if not path.resolve().is_relative_to(site.resolve()) or any(x.startswith(".") for x in name.split("/")):
            raise ValueError(f"Invalid website asset: {name}")
        yield name, path.read_bytes()


def insert(page, at, fragment):
    if page.count(at) != 1:
        raise ValueError(f"Update the desktop integration point {at!r} in site/index.html")
    return page.replace(at, fragment + "\n" + at)


def controls(guide):
    """Keep the launcher's searchable reference in sync with the public controls tables."""
    rows = []
    section = group = None
    for line in guide.splitlines():
        if line.startswith("## "):
            section = line[3:]
        elif line.startswith("### "):
            group = line[4:]
        elif section in ("Keyboard", "Mouse and context controls") and line.startswith("|"):
            cells = [cell.strip().replace("`", "") for cell in line.strip("|").split("|")]
            if len(cells) != 3:
                raise ValueError(f"Unexpected control row in CONTROLS.md: {line}")
            if cells[0] in ("Where", "Command") or cells[0].startswith("---"):
                continue
            if section == "Keyboard":
                rows.append([group, *cells])
            else:
                rows.append([*cells, None])
    if not any(row[-1] is None for row in rows) or not any(row[-1] for row in rows):
        raise ValueError("Missing keyboard or mouse controls in CONTROLS.md")
    return rows


def changelog(markdown):
    """Render the project's release format. Escape every field, including titles."""
    for section in re.split(r"^## ", markdown, flags=re.M)[1:]:
        header, title, lead, notes = section.strip().split("\n\n", 3)
        version, date = header.split(" · ", 1)
        if not re.fullmatch(r"\d+\.\d+\.\d+", version) or not title.startswith("### "):
            raise ValueError(f"Unexpected CHANGELOG.md heading: {header}")
        items = []
        for line in notes.splitlines():
            match = re.fullmatch(r"- \*\*(.+?)\*\* (.+)", line)
            if not match:
                raise ValueError(f"Unexpected CHANGELOG.md item: {line}")
            label, detail = map(escape, match.groups())
            items.append(f"<div><dt>{label}</dt><dd>{detail}</dd></div>")
        yield (
            f'<article class="issue" data-release-number="{version}">'
            f'<p class="dateline"><i class="gem"></i><span>v{version}</span><span>{escape(date)}</span></p>'
            f'<h3>{escape(title[4:])}</h3><p class="lead">{escape(lead)}</p>'
            f'<dl class="changes">{"".join(items)}</dl></article>'
        )


def front_page(html, version):
    # Keep the interactive website in a single document and leave its public build alone.
    page = html.decode("utf-8").replace("\r\n", "\n").replace(' onerror="plainPage()"', '')
    # Pin the site's startup scripts and import map. Release notes are always plain text.
    hashes = " ".join(
        "'sha256-" + b64encode(sha256(code.encode("utf-8")).digest()).decode("ascii") + "'"
        for code in re.findall(r"<script\b[^>]*>(.*?)</script>", page, re.S) if code
    )
    page = insert(page, '<meta name="viewport"', (
        '<meta http-equiv="Content-Security-Policy" content="default-src \'self\'; '
        f'script-src \'self\' {hashes}; style-src \'self\' \'unsafe-inline\'; '
        'img-src \'self\' data: blob:; media-src \'self\' blob:; connect-src \'self\' '
        'https://api.github.com/repos/SepTheDevy/Redemption-gate/issues; '
        'object-src \'none\'; frame-src \'none\'; base-uri \'none\'; form-action \'none\'">'
    ))
    page = insert(page, '<script type="module" src="js/app.js', (
        f'<meta name="gate-version" content="{version}">\n'
        '<link rel="stylesheet" href="launcher.css">\n'
        '<script type="module" src="launcher.js"></script>'
    ))
    shell = (HERE / "desktop/launcher.html").read_text(encoding="utf-8")
    current, *past = changelog((DOCS.parent / "CHANGELOG.md").read_text(encoding="utf-8"))
    shell = shell.replace("<!-- current -->", current).replace("<!-- previous -->", "\n".join(past))
    page = insert(page, "</body>", shell)
    return page.encode("utf-8")


def bundle(work, version, fetch):
    url, digest = WEBVIEW
    cache = HERE.parents[1] / "target/gate-portable"
    sdk = fetch(cache / url.split("/")[-1], url, digest)
    manifest = []

    with ZipFile(work / "front.zip", "w") as archive:
        def add(name, data):
            entry = ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            archive.writestr(entry, data, compress_type=ZIP_DEFLATED, compresslevel=2)
            manifest.append(sha256(data).hexdigest() + "  " + name)

        with ZipFile(sdk) as package:
            for name in MANAGED:
                data = package.read("lib/net462/" + name)
                (work / name).write_bytes(data)
                add("sdk/" + name, data)
            add("sdk/WebView2Loader.dll", package.read("runtimes/win-x64/native/WebView2Loader.dll"))
            for name in ("NOTICE.txt", "LICENSE.txt"):
                add("sdk/" + name, package.read(name))
        for name, data in site_files(SITE):
            add("site/" + name, front_page(data, version) if name == "index.html" else data)
        rows = controls((DOCS / "CONTROLS.md").read_text(encoding="utf-8"))
        add("site/controls.js", ("export default " + json.dumps(rows) + ";\n").encode("utf-8"))
        for name in ("launcher.css", "launcher.js"):
            add("site/" + name, (HERE / "desktop" / name).read_bytes())
    index = ("\n".join(manifest) + "\n").encode("utf-8")
    (work / "front.txt").write_bytes(index)
    return sha256(index).hexdigest()
