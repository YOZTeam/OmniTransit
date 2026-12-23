"""Build the website from the Markdown files into dist/site. Standard library only."""
import html
import re
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "website"
OUT = ROOT / "dist" / "site"
REPO = "https://github.com/YOZTeam/OmniTransit"
NAV = [("index", "Home"), ("download", "Download"), ("roadmap", "Roadmap"),
       ("changelog", "Changelog"), ("guide", "Player guide"), ("contributing", "Contribute")]


def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)

    def link(m):
        url = m[2] if m[2].startswith("https://") else f"{REPO}/blob/main/{m[2]}"
        return f'<a href="{url}">{m[1]}</a>'

    text = re.sub(r"\[([^\]]+)\]\(([^)\s\"]+)\)", link, text)
    return re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)


def markdown(source):
    """The small subset used by our docs: headings, lists, tables, paragraphs."""
    out = []
    for block in re.split(r"\n\s*\n", source.strip()):
        lines = block.splitlines()
        if m := re.match(r"(#{1,3}) (.*)", lines[0]):
            out.append(f"<h{len(m[1])}>{inline(m[2])}</h{len(m[1])}>")
            if len(lines) > 1:
                out.append(markdown("\n".join(lines[1:])))
        elif lines[0].startswith("|"):
            rows = [[c.strip() for c in l.strip("|").split("|")] for l in lines if not re.match(r"\|[\s|:-]+$", l)]
            head = "".join(f"<th>{inline(c)}</th>" for c in rows[0])
            body = "".join("<tr>" + "".join(f"<td>{inline(c)}</td>" for c in r) + "</tr>" for r in rows[1:])
            out.append(f'<div class="scroll"><table><tr>{head}</tr>{body}</table></div>')
        elif re.match(r"(-|\d+\.) ", lines[0]):
            tag = "ul" if lines[0].startswith("-") else "ol"
            items = []
            for line in lines:
                if m := re.match(r"(?:-|\d+\.) (.*)", line):
                    items.append(m[1])
                else:
                    items[-1] += " " + line.strip()
            out.append(f"<{tag}>" + "".join(f"<li>{inline(i)}</li>" for i in items) + f"</{tag}>")
        else:
            out.append(f"<p>{inline(' '.join(lines))}</p>")
    return "\n".join(out)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    template = (SRC / "template.html").read_text(encoding="utf-8")
    pages = {
        "index": SRC / "pages" / "index.md",
        "download": SRC / "pages" / "download.md",
        "guide": SRC / "pages" / "guide.md",
        "roadmap": ROOT / "ROADMAP.md",
        "changelog": ROOT / "CHANGELOG.md",
        "contributing": ROOT / "CONTRIBUTING.md",
    }
    for name, title in NAV:
        current = ' aria-current="page"'
        nav = "".join(f'<a href="{n}.html"{current if n == name else ""}>{t}</a>' for n, t in NAV)
        page = (template.replace("{{title}}", title).replace("{{nav}}", nav)
                .replace("{{repo}}", REPO)
                .replace("{{body}}", markdown(pages[name].read_text(encoding="utf-8"))))
        (OUT / f"{name}.html").write_text(page, encoding="utf-8")
    shutil.copy(SRC / "style.css", OUT / "style.css")


if __name__ == "__main__":
    main()
