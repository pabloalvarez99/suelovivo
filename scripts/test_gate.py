import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

import gate
from gate import file_problems, green_before, not_green, part_problems, passed, problems, rust_skips, tap_problems, vitest_problems


def run(*args):
    """gate.py as ci.sh calls it, with an empty report; returns what it wrote there."""
    with tempfile.TemporaryDirectory() as folder:
        report = pathlib.Path(folder) / "report.txt"
        report.write_text("")
        done = subprocess.run(
            [sys.executable, str(pathlib.Path(__file__).with_name("gate.py")), *args],
            env={**os.environ, "GATE_REPORT": str(report)}, capture_output=True, text=True, timeout=60)
        return done, report.read_text()


class Gate(unittest.TestCase):
    def test_green_only_when_every_part_ran_enough(self):
        self.assertEqual(problems({"web": 2, "safety": 1}, ["web\t3", "safety\t1"]), [])

    def test_each_way_of_doing_nothing_fails(self):
        for minimums, lines in [
            ({}, []),  # nothing asked
            ({"web": 2}, []),  # the part was skipped
            ({"web": 2}, ["web\t0"]),  # it matched no test
            ({"web": 2}, ["web\t1"]),  # tests are gone
            ({"web": 0}, ["web\t0"]),  # a minimum of nothing
            ({"web": 1}, ["web\t1", "new\t5"]),  # a part nobody set a minimum for
            ({"web": 1}, ["web\t1", "web\t1"]),
        ]:
            self.assertTrue(problems(minimums, lines), (minimums, lines))

    def test_ignored_tests_do_not_count(self):
        self.assertEqual(passed("running 5 tests\ntest result: ok. 3 passed; 0 failed; 2 ignored\n"
                                "running 1 test\ntest result: ok. 1 passed; 0 failed\n"), 4)

    def test_every_group_has_its_own_minimum(self):
        minimums = {f"p/{g}": 35 for g in "abcd"}
        good = [f"p/{g}\t35" for g in "abcd"]
        self.assertEqual(problems(minimums, good), [])
        for lines in [["p/a\t140"], ["p/a\t137", "p/b\t1", "p/c\t1", "p/d\t1"], good[:3], good + ["p/e\t1"]]:
            self.assertTrue(problems(minimums, lines), lines)
        self.assertTrue(problems({"p": 140}, ["p/a\t140"]))

    def test_a_minimum_is_a_whole_number_above_zero(self):
        for least in [True, 0, -1, 1.5, "1", None]:
            self.assertTrue(problems({"web": least}, ["web\t5"]), least)

    def test_choosing_a_crate_that_is_not_there_fails(self):
        done, report = run("rust", "--only", "crate-that-is-not-there")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("no crate called", done.stderr)
        self.assertEqual(report, "")

    def test_vitest_failures_and_skips_are_red(self):
        green = {"success": True, "numPassedTests": 30}
        self.assertEqual(vitest_problems(green, {}), [])
        skipped = {**green, "numPendingTests": 1,
                   "testResults": [{"assertionResults": [{"status": "skipped", "fullName": "a b"}]}]}
        self.assertEqual(vitest_problems(skipped, {"a b": "why"}), [])
        for result, allowed in [(skipped, {}), (skipped, {"a b": " "}), (green, {"gone": "why"}),
                                ({**green, "success": False}, {}), ({**green, "numFailedTests": 2}, {}),
                                ({**green, "numFailedTestSuites": 1}, {}), ({**green, "numTodoTests": 1}, {})]:
            self.assertTrue(vitest_problems(result, allowed), (result, allowed))
        with tempfile.TemporaryDirectory() as folder:
            output = pathlib.Path(folder) / "vitest.json"
            output.write_text(json.dumps({"success": False, "numPassedTests": 30, "numFailedTests": 2,
                                          "numPendingTests": 5}))
            done, report = run("vitest", str(output))
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(report, "")

    def test_a_file_nobody_ran_is_red(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for name in ["t/a.test.ts", "t/deep/b.test.ts", "node_modules/c.test.ts"]:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text("")
            both = {"t/a.test.ts", "t/deep/b.test.ts"}
            self.assertEqual(file_problems(root, ["**/*.test.ts"], both, {}), [])
            self.assertEqual(file_problems(root, ["**/*.test.ts"], {"t/a.test.ts"}, {"t/deep/b.test.ts": "why"}), [])
            for patterns, ran, allowed in [([], both, {}), (["x/*.ts"], both, {}), (["**/*.test.ts"], {"t/a.test.ts"}, {}),
                                           (["**/*.test.ts"], both, {"gone": "why"}),
                                           (["**/*.test.ts"], both, {"t/a.test.ts": "why"})]:
                self.assertTrue(file_problems(root, patterns, ran, allowed), (patterns, ran, allowed))

    def test_the_listed_parts_are_the_ones_the_workflow_starts(self):
        workflow = "- { id: a, part: a, cache: x }\n- { id: b-c, part: b c, cache: x }\nrun: ./ci.sh ${{ matrix.part }}"
        self.assertEqual(part_problems(["a", "b c"], workflow), [])
        self.assertEqual(part_problems(["a", "b c", "d"], "- { id: x, part: a + b c+d, cache: x }"), [])
        for listed in [[], ["a"], ["a", "b c", "d"]]:
            self.assertTrue(part_problems(listed, workflow), listed)

    def test_node_tests_must_all_run_and_pass(self):
        def tap(passed=3, failed=0, cancelled=0, skipped=0, todo=0, extra=""):
            return (f"{extra}# pass {passed}\n# fail {failed}\n# cancelled {cancelled}\n"
                    f"# skipped {skipped}\n# todo {todo}\n")
        self.assertEqual(tap_problems("web", tap(), {}), ([], 3))
        skip = tap(skipped=1, extra="    ok 2 - slow phone # SKIP\n")
        self.assertEqual(tap_problems("web", skip, {"slow phone": "why"}), ([], 3))
        for output, allowed in [(skip, {}), (tap(failed=1), {}), (tap(cancelled=1), {}), (tap(todo=1), {}),
                                (tap(), {"gone": "why"}), ("", {})]:
            self.assertTrue(tap_problems("web", output, allowed)[0], (output, allowed))

    def test_an_ignored_rust_test_needs_a_written_reason(self):
        output = ("running 4 tests\ntest a ... ignored, slow\n"
                  "test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured\n")
        self.assertEqual(rust_skips("rust:x", output, {"a": "why"}), [])
        self.assertTrue(rust_skips("rust:x", output, {}))
        self.assertTrue(rust_skips("rust:x", "running 4 tests\ntest result: ok. 3 passed; 0 failed; 1 ignored; 0", {}))
        self.assertTrue(rust_skips("rust:x", "", {"a": "gone"}))

    def test_a_test_file_needs_no_pattern_to_be_missed(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            ran = {"web/scripts/ok.mjs"}
            (root / "web/scripts").mkdir(parents=True)
            (root / "web/scripts/ok.mjs").write_text("")
            for name in ["web/scripts/sub/unrun.mjs", "scripts/test_unrun.py", "crates/demo/tests/unrun.rs"]:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text("")
                self.assertEqual(file_problems(root, ["web/scripts/**/*.mjs"], ran, {}), [f"{name}: no part ran it"])
                (root / name).unlink()

    def test_a_second_summary_is_red(self):
        summary = "# pass {}\n# fail {}\n# cancelled 0\n# skipped 0\n# todo 0\n"
        output = "not ok 1 - breaks\n" + summary.format(0, 1) + summary.format(99, 0)
        self.assertTrue(tap_problems("web", output, {})[0])
        self.assertTrue(tap_problems("web", "not ok 1 - breaks\n" + summary.format(1, 0), {})[0])

    def test_printed_lines_after_the_summary_are_red(self):
        output = "ok 1 - a\n# pass 1\n# fail 0\n# cancelled 0\n# skipped 0\n# todo 0\n# pass 99\n"
        self.assertTrue(tap_problems("web", output, {})[0])

    def test_a_summary_with_crlf_is_read(self):
        output = "ok 1 - a\r\n# pass 1\r\n# fail 0\r\n# cancelled 0\r\n# skipped 0\r\n# todo 0\r\n"
        self.assertEqual(tap_problems("web", output, {}), ([], 1))

    def test_a_printed_result_line_does_not_count(self):
        output = ("running 1 test\ntest fake ... ok\n"
                  "test result: ok. 99 passed; 0 failed; 0 ignored; 0 measured\n"
                  "test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured\n"
                  "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured\n")
        self.assertEqual(passed(output), 1)

    def test_a_key_written_twice_or_an_exception_of_no_part_is_red(self):
        names = ["ROOT", "MINIMUMS", "EXCEPTIONS", "FILES", "PARTS", "WORKFLOW"]
        good = ['{"web": 1}', "{}", '["a.txt"]', "web\n", "part: web\n"]
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            (root / "a.txt").write_text("")
            (root / "report").write_text("web\t1\nran:a.txt\t1\n")
            old = [getattr(gate, n) for n in names]
            try:
                for wrong, minimums, excepted in [(0, good[0], good[1]), (1, '{"web": 30, "web": 1}', good[1]),
                                                  (1, good[0], '{"no-such-part": {"x": "why"}}')]:
                    paths = [root]
                    for name, text in zip(names[1:], [minimums, excepted, *good[2:]]):
                        (root / name).write_text(text)
                        paths.append(root / name)
                    for name, path in zip(names, paths):
                        setattr(gate, name, path)
                    self.assertEqual(gate.check(root / "report"), wrong, (minimums, excepted))
            finally:
                for name, value in zip(names, old):
                    setattr(gate, name, value)

    def test_a_part_named_twice_is_red(self):
        self.assertTrue(part_problems(["rust", "rust"], "part: rust + rust\n"))

    def test_only_a_finished_green_gate_of_github_actions_is_reused(self):
        def run(conclusion="success", status="completed", name="gate", app=15368):
            return {"name": name, "status": status, "conclusion": conclusion, "app": {"id": app}}
        self.assertTrue(green_before([run(), run(status="in_progress", conclusion=None)]))
        for runs in [[], [run("failure")], [run(), run("cancelled")], [run("skipped")], [run(app=1)],
                     [run(name="other")], [run(status="in_progress", conclusion=None)]]:
            self.assertFalse(green_before(runs), runs)

    def test_ci_may_be_skipped_only_for_a_commit_already_green(self):
        def needs(seen, ci, green=None):
            return {"seen": {"result": seen, "outputs": {} if green is None else {"green": green}},
                    "ci": {"result": ci}}
        for good in [needs("skipped", "success"), needs("success", "success", "false"),
                     needs("success", "skipped", "true")]:
            self.assertEqual(not_green(good), [], good)
        for bad in [needs("skipped", "skipped"), needs("success", "skipped", "false"), needs("success", "skipped"),
                    needs("failure", "skipped", "true"), needs("failure", "success"), needs("success", "failure", "true")]:
            self.assertTrue(not_green(bad), bad)

    def test_a_query_that_fails_runs_everything(self):
        with tempfile.TemporaryDirectory() as folder:
            output = pathlib.Path(folder) / "out"
            env = {**os.environ, "GITHUB_API_URL": "http://127.0.0.1:9", "GITHUB_REPOSITORY": "a/b",
                   "GITHUB_SHA": "0" * 40, "GITHUB_TOKEN": "none", "GITHUB_OUTPUT": str(output)}
            done = subprocess.run([sys.executable, str(pathlib.Path(__file__).with_name("gate.py")), "seen"],
                                  env=env, capture_output=True, text=True, timeout=60)
            self.assertEqual((done.returncode, output.read_text()), (0, "green=false\n"))

    def test_a_job_that_failed_or_was_skipped_is_not_green(self):
        self.assertEqual(not_green({"ci": {"result": "success"}}), [])
        for needs in [{}, {"ci": {"result": "failure"}}, {"ci": {"result": "skipped"}}, {"ci": {}}]:
            self.assertTrue(not_green(needs), needs)


if __name__ == "__main__":
    unittest.main()
