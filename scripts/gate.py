#!/usr/bin/env python3
"""No green without work: each part of ci.sh notes how many checks passed, and `check` compares that
with gate-minimums.json. A part that did not run, has no minimum or ran nothing fails.

This file, test_gate.py and web/scripts/gate.mjs are the same in every repository that uses them: the
original is in pabloalvarez99/abrigo, and the others' `gate` job compares them byte for byte. What
differs between repositories lives in gate-minimums.json, gate-exceptions.json, gate-files.json,
gate-parts.txt, ci.sh and gate.yml.

Hand-written lists rot, so `check` also holds them against what is there: every file matching a
pattern of gate-files.json was noted as run ("ran:path<TAB>1"), and the parts in gate-parts.txt are
exactly the ones gate.yml starts.

  gate.py rust [--only A,B | --except A,B]   cargo test, crate by crate (crates/terreno too, if there)
  gate.py cargo PART -- ARGS                 one `cargo test ARGS`, noted as PART
  gate.py tap PART FILE                      the tests that passed in node --test's TAP output
  gate.py vitest FILE                        the tests that passed in vitest's JSON output, noted as web
  gate.py unittest                           the Python tests of scripts/, noted as scripts-tests
  gate.py check                              the notes in $GATE_REPORT against gate-minimums.json
  gate.py seen                               asks GitHub whether this commit already has a green gate
  gate.py jobs                               every job in $NEEDS (toJSON(needs)) succeeded

Other scripts append "name<TAB>count" to $GATE_REPORT themselves. A part run in groups notes
"name/group", and every group has a minimum of its own: none can make up for another. A test that is
ignored or skipped is red unless gate-exceptions.json names it and says why. Lowering a minimum or
adding an exception is a one-line change in a file of its own, so it shows in the diff."""
import json
import os
import pathlib
import re
import subprocess
import sys
import unittest
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
MINIMUMS = ROOT / "gate-minimums.json"
EXCEPTIONS = ROOT / "gate-exceptions.json"
FILES = ROOT / "gate-files.json"
PARTS = ROOT / "gate-parts.txt"
WORKFLOW = ROOT / ".github" / "workflows" / "gate.yml"
# The GitHub App behind GitHub Actions: only its check runs count as a gate already passed.
ACTIONS_APP = 15368
# Test files of every repository: they must have run whether or not gate-files.json names them.
ALWAYS = ("scripts/**/test_*.py", "crates/**/tests/**/*.rs")


def fail(wrong):
    for w in wrong:
        print(f"gate: FAIL {w}", file=sys.stderr)
    return 1 if wrong else 0


def exceptions(part):
    return json.loads(EXCEPTIONS.read_text(encoding="utf-8")).get(part, {}) if EXCEPTIONS.is_file() else {}


def note(report, part, count):
    with report.open("a", encoding="utf-8") as out:
        out.write(f"{part}\t{count}\n")


def skip_problems(part, skipped, count, allowed):
    """A skipped test passes only when it is written down with its reason, and the list has no leftovers."""
    wrong = [f"{part}: skipped without a written exception: {name}" for name in skipped
             if not str(allowed.get(name, "")).strip()]
    wrong += [f"{part}: excepted but not skipped: {name}" for name in allowed if name not in skipped]
    if count != len(skipped):
        wrong.append(f"{part}: {count} skipped, {len(skipped)} of them named")
    return wrong


def results(output):
    """(passed, ignored) of each test binary: the last result line under its "running N tests".
    A test can print a line that looks like one, but libtest prints its own after it."""
    blocks = re.split(r"^running \d+ tests?$", output.replace("\r\n", "\n"), flags=re.M)[1:]
    found = [re.findall(r"^test result: \w+\. (\d+) passed; \d+ failed(?:; (\d+) ignored)?", b, re.M)
             for b in blocks]
    return [(int(lines[-1][0]), int(lines[-1][1] or 0)) for lines in found if lines]


def passed(output):
    """Tests that passed in the output of cargo test; ignored ones do not count."""
    return sum(n for n, _ in results(output))


def rust_skips(part, output, allowed):
    names = re.findall(r"^test (.+?) \.\.\. ignored", output, re.M)
    return skip_problems(part, names, sum(n for _, n in results(output)), allowed)


def listed_tests(folder, args, *which):
    """How many tests cargo lists for these arguments. Listing runs none, so none can forge it."""
    harness = [] if "--" in args else ["--"]
    out = subprocess.run(["cargo", "test", "--locked", *args, *harness, *which, "--list"], cwd=folder,
                         check=True, stdout=subprocess.PIPE, text=True, encoding="utf-8").stdout
    return len(re.findall(r"^.+: test$", out, re.M))


def packages(folder):
    out = subprocess.run(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
                         cwd=folder, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return json.loads(out)["packages"]


def cargo_test(folder, part, args, report, package):
    """(exit code, tests passed); the files under tests/ that cargo ran are noted."""
    run = subprocess.run(["cargo", "test", "--locked", *args], cwd=folder, stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE, text=True, encoding="utf-8")
    print(run.stderr, end="", file=sys.stderr, flush=True)
    print(run.stdout, end="", flush=True)
    if run.returncode:
        return run.returncode, 0
    if fail(rust_skips(part, run.stdout, exceptions(part))):
        return 1, 0
    expected = listed_tests(folder, args) - listed_tests(folder, args, "--ignored")
    if passed(run.stdout) != expected:
        return fail([f"{part}: {passed(run.stdout)} passed by the output, {expected} listed to run"]), 0
    home = pathlib.Path(package["manifest_path"]).parent
    for name in re.findall(r"^\s*Running (tests[/\\]\S+\.rs) \(", run.stderr, re.M):
        note(report, f"ran:{(home / name).resolve().relative_to(ROOT).as_posix()}", 1)
    return 0, expected


def has_code(source):
    """Whether any line of these sources is more than a line comment."""
    return any(
        line.strip() and not line.strip().startswith("//")
        for f in source.rglob("*.rs")
        for line in f.read_text(encoding="utf-8").splitlines()
    )


def rust(report, how="", which=""):
    if how not in ("", "--only", "--except"):
        return fail([f"rust: unknown choice of crates: {how}"])
    chosen = set(which.split(",")) if which else set()
    seen = set()
    # crates/terreno is a subtree with its own lock, outside the workspace.
    folders = [ROOT] + [d for d in [ROOT / "crates" / "terreno"] if (d / "Cargo.toml").is_file()]
    for folder in folders:
        for package in packages(folder):
            name = package["name"]
            seen.add(name)
            if how and (name in chosen) != (how == "--only"):
                continue
            code, count = cargo_test(folder, f"rust:{name}", ["-p", name], report, package)
            if code:
                return code
            if count == 0 and not has_code(pathlib.Path(package["manifest_path"]).parent):
                print(f"gate: rust:{name} has no code yet, nothing to count", flush=True)
                continue
            note(report, f"rust:{name}", count)
    # A crate that was renamed or removed must not turn a choice into nothing.
    return fail([f"rust: there is no crate called {name}" for name in sorted(chosen - seen)])


def cargo(report, part, dashes, *args):
    if dashes != "--" or "-p" not in args[:-1]:
        return fail([f"{part}: name one package with -p"])
    name = args[args.index("-p") + 1]
    package = next((p for p in packages(ROOT) if p["name"] == name), None)
    if not package:
        return fail([f"{part}: there is no crate called {name}"])
    code, count = cargo_test(ROOT, part, list(args), report, package)
    if not code:
        note(report, part, count)
    return code


def tap_problems(part, output, allowed):
    """(what is wrong, tests passed) in the TAP output of node --test."""
    output = output.replace("\r\n", "\n")
    keys = ["cancelled", "fail", "pass", "skipped", "todo"]
    found = re.findall(r"^# (pass|fail|cancelled|skipped|todo) (\d+)$", output, re.M)
    # One summary, at the end: a test that prints such lines must not add to it or replace it.
    at_end = re.search(r"^(?:# (?:pass|fail|cancelled|skipped|todo) \d+(?:\n|\Z)){5}(?:# duration_ms [\d.]+)?\s*\Z",
                       output, re.M)
    if sorted(k for k, _ in found) != keys or not at_end:
        return [f"{part}: no single summary at the end of the test output"], 0
    totals = {k: int(v) for k, v in found}
    wrong = [f"{part}: {totals[k]} {k}" for k in ("fail", "cancelled") if totals[k]]
    wrong += [f"{part}: {line}" for line in re.findall(r"^not ok \d+ - .*$", output, re.M)
              if not re.search(r" # (?:SKIP|TODO)", line)]
    names = re.findall(r"^\s*(?:not )?ok \d+ - (.*?) # (?:SKIP|TODO)", output, re.M)
    wrong += skip_problems(part, names, totals["skipped"] + totals["todo"], allowed)
    return wrong, totals["pass"]


def tap(report, part, output):
    wrong, count = tap_problems(part, pathlib.Path(output).read_text(encoding="utf-8"), exceptions(part))
    if fail(wrong):
        return 1
    note(report, part, count)
    return 0


def vitest_problems(result, allowed):
    wrong = []
    if result.get("success") is not True:
        wrong.append("web: vitest did not succeed")
    for field in ("numFailedTests", "numFailedTestSuites"):
        if result.get(field, 0):
            wrong.append(f"web: {field} is {result[field]}")
    names = [a["fullName"] for f in result.get("testResults", []) for a in f.get("assertionResults", [])
             if a.get("status") not in ("passed", "failed")]
    count = result.get("numPendingTests", 0) + result.get("numTodoTests", 0)
    return wrong + skip_problems("web", names, count, allowed)


def vitest(report, output):
    result = json.loads(pathlib.Path(output).read_text(encoding="utf-8"))
    if fail(vitest_problems(result, exceptions("web"))):
        return 1
    note(report, "web", result["numPassedTests"])
    for suite in result.get("testResults", []):
        ran = pathlib.Path(suite["name"]).resolve()
        if ran.is_relative_to(ROOT):
            note(report, f"ran:{ran.relative_to(ROOT).as_posix()}", 1)
    return 0


def test_cases(suite):
    for one in suite:
        yield from test_cases(one) if isinstance(one, unittest.TestSuite) else [one]


def unit_tests(report):
    scripts = ROOT / "scripts"
    sys.dont_write_bytecode = True
    suite = unittest.defaultTestLoader.discover(str(scripts), "test_*.py")
    files = {getattr(sys.modules.get(type(t).__module__), "__file__", None) for t in test_cases(suite)}
    result = unittest.TextTestRunner(stream=sys.stdout).run(suite)
    skipped = [t.id() for t, _ in result.skipped + result.expectedFailures]
    wrong = [] if result.wasSuccessful() else ["scripts-tests: a test failed"]
    wrong += skip_problems("scripts-tests", skipped, len(skipped), exceptions("scripts-tests"))
    if fail(wrong):
        return 1
    note(report, "scripts-tests", result.testsRun - len(skipped))
    for name in sorted(f for f in files if f):
        path = pathlib.Path(name).resolve()
        if path.is_relative_to(scripts):
            note(report, f"ran:{path.relative_to(ROOT).as_posix()}", 1)
    return 0


def green_before(runs):
    """Whether these check runs of one commit show a finished gate of GitHub Actions, all green."""
    done = [r for r in runs if r.get("name") == "gate" and (r.get("app") or {}).get("id") == ACTIONS_APP
            and r.get("status") == "completed"]
    return bool(done) and all(r.get("conclusion") == "success" for r in done)


def seen():
    """Writes green=true to $GITHUB_OUTPUT only on a clear yes; when it cannot know, everything runs."""
    green = False
    try:
        url = (f"{os.environ['GITHUB_API_URL']}/repos/{os.environ['GITHUB_REPOSITORY']}/commits/"
               f"{os.environ['GITHUB_SHA']}/check-runs?check_name=gate&app_id={ACTIONS_APP}&filter=latest&per_page=100")
        ask = urllib.request.Request(url, headers={"Accept": "application/vnd.github+json",
                                                   "Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}"})
        with urllib.request.urlopen(ask, timeout=30) as answer:
            found = json.load(answer)
        green = found["total_count"] == len(found["check_runs"]) and green_before(found["check_runs"])
        print("gate: this commit already has a green gate" if green else "gate: no green gate for this commit yet")
    except Exception as error:  # whatever went wrong, the answer is "run everything"
        print(f"::warning::gate: could not ask GitHub, so everything runs: {error}")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        out.write(f"green={'true' if green else 'false'}\n")
    return 0


def not_green(needs):
    """The jobs that did not succeed; no job at all is not green either. Two may be skipped: "seen",
    which only main runs, and "ci" when "seen" said that this commit was already green."""
    if not needs:
        return ["no job to judge"]
    seen_job = needs.get("seen", {})
    reused = seen_job.get("result") == "success" and seen_job.get("outputs", {}).get("green") == "true"
    skippable = {"seen", "ci"} if reused else {"seen"}
    return [f"job {name}: {job.get('result')}" for name, job in needs.items()
            if job.get("result") != "success" and not (job.get("result") == "skipped" and name in skippable)]


def jobs():
    return fail(not_green(json.loads(os.environ.get("NEEDS") or "{}")))


def problems(minimums, lines):
    """What is wrong with the noted counts; empty when the gate is green."""
    ran, wrong = {}, []
    for line in lines:
        part, count = line.split("\t")
        if part in ran:
            wrong.append(f"{part}: noted twice")
        ran[part] = int(count)
    if not minimums:
        wrong.append("gate-minimums.json asks for nothing")
    for part, least in minimums.items():
        # type(), not isinstance(): true is an int to Python.
        if type(least) is not int or least < 1:
            wrong.append(f"{part}: the minimum must be a whole number above 0, not {least!r}")
        elif part not in ran:
            wrong.append(f"{part}: did not run (at least {least} expected)")
        elif ran[part] < least:
            wrong.append(f"{part}: {ran[part]} passed, at least {least} expected")
    wrong += [f"{p}: ran {n} but has no minimum in gate-minimums.json" for p, n in ran.items() if p not in minimums]
    return wrong


def file_problems(root, patterns, ran, allowed):
    """A test file or check script that no part ran must not pass for green."""
    if not patterns:
        return ["gate-files.json names no files"]
    wrong, found = [], set()
    for pattern in [*patterns, *ALWAYS]:
        matches = {p.relative_to(root).as_posix() for p in root.glob(pattern)
                   if p.is_file() and p.name != "mod.rs"
                   and not {"node_modules", "dist", "target"} & set(p.relative_to(root).parts)}
        if not matches and pattern in patterns:
            wrong.append(f"gate-files.json: nothing matches {pattern}")
        found |= matches
    wrong += [f"{name}: no part ran it" for name in sorted(found - ran)
              if not str(allowed.get(name, "")).strip()]
    wrong += [f"{name}: excepted, but it ran or is not there" for name in sorted(allowed)
              if name not in found or name in ran]
    return wrong


def part_problems(listed, workflow):
    """The parts in gate-parts.txt are the ones the workflow starts, no more and no fewer. A job may
    start several, joined by +."""
    started = [p.strip() for jobs in re.findall(r"\bpart: ([^,}\n]+)", workflow) for p in jobs.split("+")]
    if not listed:
        return ["gate-parts.txt names no part"]
    twice = sorted({p for names in (listed, started) for p in names if names.count(p) > 1})
    return ([f"part '{p}': there twice" for p in twice]
            + [f"part '{p}': in gate-parts.txt, but no job of gate.yml runs it" for p in listed if p not in started]
            + [f"part '{p}': run by gate.yml, but not in gate-parts.txt" for p in started if p not in listed])


def load(path, wrong, empty):
    """A gate file; a key written twice would silently replace the first, so it is wrong."""
    def pairs(items):
        keys = [k for k, _ in items]
        wrong.extend(f"{path.name}: {k!r} is there twice" for k in sorted(set(keys)) if keys.count(k) > 1)
        return dict(items)
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=pairs) if path.is_file() else empty


def check(report):
    wrong = []
    minimums = load(MINIMUMS, wrong, {})
    allowed = load(EXCEPTIONS, wrong, {})
    patterns = load(FILES, wrong, [])
    wrong += [f"gate-exceptions.json: there is no part called {part!r}" for part in allowed
              if part != "files" and part not in minimums]
    noted = report.read_text(encoding="utf-8").splitlines()
    # Two parts may run the same file, so these are a set and have no minimum.
    ran = {line.split("\t")[0][4:] for line in noted if line.startswith("ran:")}
    lines = [line for line in noted if not line.startswith("ran:")]
    for line in lines:
        part, count = line.split("\t")
        print(f"gate: {part}: {count} passed, minimum {minimums.get(part, 'none')}")
    wrong += problems(minimums, lines)
    wrong += file_problems(ROOT, patterns, ran, allowed.get("files", {}))
    listed = PARTS.read_text(encoding="utf-8").split("\n") if PARTS.is_file() else []
    workflow = WORKFLOW.read_text(encoding="utf-8") if WORKFLOW.is_file() else ""
    wrong += part_problems([p.strip() for p in listed if p.strip()], workflow)
    if not wrong:
        print(f"gate: {len(minimums)} parts ran, {len(ran)} listed files among them")
    return fail(wrong)


def main(argv):
    if argv == ["jobs"]:
        return jobs()
    if argv == ["seen"]:
        return seen()
    commands = {"rust": (rust, lambda n: n in (0, 2)), "cargo": (cargo, lambda n: n >= 3),
                "tap": (tap, lambda n: n == 2), "vitest": (vitest, lambda n: n == 1),
                "unittest": (unit_tests, lambda n: n == 0),
                "check": (check, lambda n: n == 0)}
    command, takes = commands.get(argv[0] if argv else "", (None, None))
    if not command or not takes(len(argv) - 1) or not os.environ.get("GATE_REPORT"):
        sys.exit(__doc__)
    return command(pathlib.Path(os.environ["GATE_REPORT"]), *argv[1:])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
