"""Create or update the labels and milestones listed in .github/."""
import json
import os
import subprocess

REPO = os.environ["REPO"]


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


for label in json.load(open(".github/labels.json")):
    gh("label", "create", label["name"], "--color", label["color"], "--force", "--repo", REPO)

existing = gh("api", "--paginate", f"repos/{REPO}/milestones?state=all", "--jq", ".[].title").splitlines()
for milestone in json.load(open(".github/milestones.json")):
    if milestone["title"] not in existing:
        gh("api", f"repos/{REPO}/milestones",
           "-f", f"title={milestone['title']}", "-f", f"description={milestone['description']}")
