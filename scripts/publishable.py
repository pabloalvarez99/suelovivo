#!/usr/bin/env python3
"""Says whether pages.yml may publish: only the commit at the tip of main, only when every `gate`
check GitHub Actions ran on it succeeded, and only while GitHub Pages is switched on. Writes
`publish` and `sha` to GITHUB_OUTPUT. An answer it cannot read is a failure, never a yes."""
import json
import os
import re
import sys
import urllib.error
import urllib.request


def get(path):
    """The decoded answer, or None for 404."""
    request = urllib.request.Request(
        f"{os.environ.get('GITHUB_API_URL', 'https://api.github.com')}/repos/{os.environ['GITHUB_REPOSITORY']}/{path}",
        headers={"accept": "application/vnd.github+json", "authorization": f"Bearer {os.environ['GH_TOKEN']}"},
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as answer:
            return json.load(answer)
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def decide(candidate, ask=get):
    """(sha to publish or None, why)."""
    ref = ask("git/ref/heads/main")
    tip = (ref or {}).get("object", {}).get("sha", "")
    if not re.fullmatch(r"[0-9a-f]{40}", tip):
        raise RuntimeError("cannot read the tip of main")
    sha = candidate or tip
    if sha != tip:
        return None, f"main has moved on from {sha}; its own gate decides"
    answer = ask(f"commits/{sha}/check-runs?check_name=gate&filter=latest&per_page=100")
    if answer is None or answer.get("total_count", 0) > len(answer.get("check_runs", [])):
        raise RuntimeError("cannot read every check of the commit")
    runs = [r for r in answer["check_runs"] if r["name"] == "gate" and r["app"]["slug"] == "github-actions" and r["head_sha"] == sha]
    if not runs or any(r["status"] != "completed" or r["conclusion"] != "success" for r in runs):
        return None, f"the gate check of {sha} is not green"
    if ask("pages") is None:
        return None, "GitHub Pages is switched off"
    return sha, f"{sha} is the tip of main and its gate is green"


def main():
    sha, why = decide(os.environ.get("CANDIDATE", ""))
    print(f"::notice::{'publishing' if sha else 'not publishing'}: {why}")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        output.write(f"publish={'true' if sha else 'false'}\nsha={sha or ''}\n")


if __name__ == "__main__":
    sys.exit(main())
