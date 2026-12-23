"""Label an issue and assign a milestone from its form answers."""
import os
import re
import subprocess

AREA_MILESTONE = {
    "renderer": "M1 Renderer",
    "physics": "M2 Driving",
    "bus": "M3 Bus systems",
    "world": "M4 World",
    "editor": "M4 World",
}


def answer(body, heading):
    match = re.search(rf"^### {re.escape(heading)}\s*\n+(.+)$", body, re.MULTILINE)
    return match.group(1).strip().lower() if match else ""


def parse(body):
    """Return (labels, milestone). Only fixed values ever leave this function."""
    labels, milestone = [], None
    area = answer(body, "Area")
    if area in {"core", "renderer", "physics", "bus", "world", "audio", "ui", "editor", "website"}:
        labels.append(f"area:{area}")
        milestone = AREA_MILESTONE.get(area)
    system = answer(body, "Operating system")
    if system in {"windows", "linux", "macos"}:
        labels.append(f"os:{system}")
    return labels, milestone


if __name__ == "__main__":
    labels, milestone = parse(os.environ.get("BODY", "").replace("\r", ""))
    args = []
    if labels:
        args += ["--add-label", ",".join(labels)]
    if milestone:
        args += ["--milestone", milestone]
    if args:
        subprocess.run(
            ["gh", "issue", "edit", os.environ["NUMBER"], "--repo", os.environ["REPO"], *args],
            check=True,
        )
