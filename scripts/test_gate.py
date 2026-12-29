import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

from gate import file_problems, not_green, part_problems, passed, problems, rust_skips, tap_problems, vitest_problems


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
        self.assertEqual(passed("test result: ok. 3 passed; 0 failed; 2 ignored\ntest result: ok. 1 passed; 0 failed\n"), 4)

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
        output = "test a ... ignored, slow\ntest result: ok. 3 passed; 0 failed; 1 ignored; 0 measured\n"
        self.assertEqual(rust_skips("rust:x", output, {"a": "why"}), [])
        self.assertTrue(rust_skips("rust:x", output, {}))
        self.assertTrue(rust_skips("rust:x", "test result: ok. 3 passed; 0 failed; 1 ignored; 0", {}))
        self.assertTrue(rust_skips("rust:x", "", {"a": "gone"}))

    def test_a_job_that_failed_or_was_skipped_is_not_green(self):
        self.assertEqual(not_green({"ci": {"result": "success"}}), [])
        for needs in [{}, {"ci": {"result": "failure"}}, {"ci": {"result": "skipped"}}, {"ci": {}}]:
            self.assertTrue(not_green(needs), needs)


if __name__ == "__main__":
    unittest.main()
