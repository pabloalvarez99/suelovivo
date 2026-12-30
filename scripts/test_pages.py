"""What pages.yml may publish, and with which permissions."""
import pathlib
import re
import unittest

import publishable

SHA = "a" * 40
WORKFLOWS = pathlib.Path(__file__).resolve().parent.parent / ".github" / "workflows"


def run(conclusion="success", status="completed", app="github-actions", sha=SHA):
    return {"name": "gate", "app": {"slug": app}, "head_sha": sha, "status": status, "conclusion": conclusion}


def api(runs, tip=SHA, pages={"build_type": "workflow"}, total=None):
    def ask(path):
        if path == "git/ref/heads/main":
            return {"object": {"sha": tip}}
        if path == "pages":
            return pages
        return {"total_count": len(runs) if total is None else total, "check_runs": runs}

    return ask


class Publishable(unittest.TestCase):
    def test_green_tip_of_main_is_published(self):
        self.assertEqual(publishable.decide(SHA, api([run()]))[0], SHA)
        self.assertEqual(publishable.decide("", api([run(), run()]))[0], SHA)

    def test_anything_short_of_green_is_not(self):
        for runs in ([], [run("failure")], [run("skipped")], [run("cancelled")], [run(None, "in_progress")],
                     [run(), run("failure")], [run(app="someone-else")], [run(sha="b" * 40)]):
            with self.subTest(runs=runs):
                self.assertIsNone(publishable.decide(SHA, api(runs))[0])

    def test_an_older_commit_is_not(self):
        self.assertIsNone(publishable.decide(SHA, api([run()], tip="b" * 40))[0])

    def test_nothing_while_pages_is_off(self):
        self.assertIsNone(publishable.decide(SHA, api([run()], pages=None))[0])

    def test_an_answer_it_cannot_read_is_a_failure(self):
        for ask in (lambda path: None, api([run()], total=2)):
            with self.assertRaises(RuntimeError):
                publishable.decide(SHA, ask)


class Workflow(unittest.TestCase):
    def test_every_action_is_pinned_to_a_commit(self):
        for path in WORKFLOWS.glob("*.yml"):
            for used in re.findall(r"\buses:\s*(\S+)", path.read_text(encoding="utf-8")):
                self.assertRegex(used, r"@[0-9a-f]{40}$", path.name)

    def test_only_the_deploy_job_may_write(self):
        text = (WORKFLOWS / "pages.yml").read_text(encoding="utf-8")
        before, deploy = text.split("\n  deploy:\n")
        self.assertNotIn(": write", before)
        self.assertEqual(sorted(re.findall(r"([\w-]+): write", deploy)), ["id-token", "pages"])


if __name__ == "__main__":
    unittest.main()
