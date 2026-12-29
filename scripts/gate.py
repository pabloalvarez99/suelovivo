#!/usr/bin/env python3
"""No green without work: each part of ci.sh notes how many checks passed, and `check` compares that
with gate-minimums.json. A part that did not run, has no minimum or ran nothing fails.

This file, test_gate.py and web/scripts/gate.mjs are the same in every repository that uses them: the
original is in pabloalvarez99/abrigo, and the others' `gate` job compares them byte for byte. What
differs between repositories lives in gate-minimums.json, gate-exceptions.json, ci.sh and gate.yml.

  gate.py rust [--only A,B | --except A,B]   cargo test, crate by crate (crates/terreno too, if there)
  gate.py cargo PART -- ARGS                 one `cargo test ARGS`, noted as PART
  gate.py tap PART FILE                      the tests that passed in node --test's TAP output
  gate.py vitest FILE                        the tests that passed in vitest's JSON output, noted as web
  gate.py check                              the notes in $GATE_REPORT against gate-minimums.json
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

ROOT = pathlib.Path(__file__).resolve().parent.parent
MINIMUMS = ROOT / "gate-minimums.json"
EXCEPTIONS = ROOT / "gate-exceptions.json"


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


def passed(output):
    """Tests that passed in the output of cargo test; ignored ones do not count."""
    return sum(int(n) for n in re.findall(r"^test result: \w+\. (\d+) passed", output, re.M))


def rust_skips(part, output, allowed):
    names = re.findall(r"^test (.+?) \.\.\. ignored", output, re.M)
    count = sum(int(n) for n in re.findall(r"^test result: .*?; (\d+) ignored", output, re.M))
    return skip_problems(part, names, count, allowed)


def cargo_test(folder, part, args):
    """(exit code, tests passed)."""
    run = subprocess.run(["cargo", "test", "--locked", *args], cwd=folder, stdout=subprocess.PIPE,
                         text=True, encoding="utf-8")
    print(run.stdout, end="", flush=True)
    if run.returncode:
        return run.returncode, 0
    return fail(rust_skips(part, run.stdout, exceptions(part))), passed(run.stdout)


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
        metadata = subprocess.run(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=folder, check=True, capture_output=True, text=True, encoding="utf-8",
        ).stdout
        for package in json.loads(metadata)["packages"]:
            name = package["name"]
            seen.add(name)
            if how and (name in chosen) != (how == "--only"):
                continue
            code, count = cargo_test(folder, f"rust:{name}", ["-p", name])
            if code:
                return code
            if count == 0 and not has_code(pathlib.Path(package["manifest_path"]).parent):
                print(f"gate: rust:{name} has no code yet, nothing to count", flush=True)
                continue
            note(report, f"rust:{name}", count)
    # A crate that was renamed or removed must not turn a choice into nothing.
    return fail([f"rust: there is no crate called {name}" for name in sorted(chosen - seen)])


def cargo(report, part, dashes, *args):
    if dashes != "--" or not args:
        return fail([f"{part}: nothing to run"])
    code, count = cargo_test(ROOT, part, list(args))
    if not code:
        note(report, part, count)
    return code


def tap_problems(part, output, allowed):
    """(what is wrong, tests passed) in the TAP output of node --test."""
    totals = {k: int(v) for k, v in re.findall(r"^# (pass|fail|cancelled|skipped|todo) (\d+)$", output, re.M)}
    if set(totals) != {"pass", "fail", "cancelled", "skipped", "todo"}:
        return [f"{part}: no summary in the test output"], 0
    wrong = [f"{part}: {totals[k]} {k}" for k in ("fail", "cancelled") if totals[k]]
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
    return 0


def not_green(needs):
    """The jobs that did not succeed; no job at all is not green either."""
    if not needs:
        return ["no job to judge"]
    return [f"job {name}: {job.get('result')}" for name, job in needs.items() if job.get("result") != "success"]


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


def check(report):
    minimums = json.loads(MINIMUMS.read_text(encoding="utf-8"))
    lines = report.read_text(encoding="utf-8").splitlines()
    for line in lines:
        part, count = line.split("\t")
        print(f"gate: {part}: {count} passed, minimum {minimums.get(part, 'none')}")
    wrong = problems(minimums, lines)
    if not wrong:
        print(f"gate: {len(minimums)} parts ran")
    return fail(wrong)


def main(argv):
    if argv == ["jobs"]:
        return jobs()
    commands = {"rust": (rust, lambda n: n in (0, 2)), "cargo": (cargo, lambda n: n >= 3),
                "tap": (tap, lambda n: n == 2), "vitest": (vitest, lambda n: n == 1),
                "check": (check, lambda n: n == 0)}
    command, takes = commands.get(argv[0] if argv else "", (None, None))
    if not command or not takes(len(argv) - 1) or not os.environ.get("GATE_REPORT"):
        sys.exit(__doc__)
    return command(pathlib.Path(os.environ["GATE_REPORT"]), *argv[1:])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
