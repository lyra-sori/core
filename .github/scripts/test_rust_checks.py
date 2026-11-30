"""Tests for rust_checks.py, the `heavy` flag and the `rust checks` table of rust.yml.

Run: python3 -m unittest discover -s .github/scripts
"""

import json
import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import rust_checks  # noqa: E402

SCRIPT = os.path.join(HERE, "rust_checks.py")

FAST = ("lint", "bless", "test", "net", "fuzz-stable", "cargo-deny")
HEAVY = ("cross", "test-heavy", "bench-list", "bench", "bench-profile")
PR_ONLY = ("frozen", "fuzz-changes")
ALL_JOBS = ("changes",) + PR_ONLY + FAST + HEAVY + ("fuzz-build", "fuzz-short")


def needs(results=None, code="true", suite="true", heavy="false", parsing="", tune="false",
          default="success"):
    """A `needs` context: every job `default`, `results` overriding; `code=None` means a failed
    `what changed` (no outputs)."""
    out = {j: {"result": (results or {}).get(j, default), "outputs": {}} for j in ALL_JOBS}
    if code is not None:
        out["changes"]["outputs"] = {"code": code, "suite": suite, "heavy": heavy,
                                     "tune-changes": tune}
    if parsing:
        out["fuzz-changes"]["outputs"] = {"parsing": parsing}
    return out


def verdict(event, job, result, **kw):
    """True when `job` with `result` is acceptable (the table does not fail on it)."""
    ctx = needs({job: result}, **kw)
    _, failed = rust_checks.judge(event, ctx)
    return job not in failed


class FastJobs(unittest.TestCase):
    def test_every_state_with_heavy_allowed_and_not(self):
        for job in FAST:
            for heavy in ("true", "false"):
                with self.subTest(job=job, heavy=heavy):
                    kw = {"heavy": heavy}
                    self.assertTrue(verdict("pull_request", job, "success", **kw))
                    self.assertFalse(verdict("pull_request", job, "skipped", **kw))
                    self.assertFalse(verdict("pull_request", job, "failure", **kw))
                    self.assertFalse(verdict("pull_request", job, "cancelled", **kw))

    def test_a_skip_passes_when_the_suite_or_the_code_is_off(self):
        for job in FAST:
            for kw in ({"suite": "false"}, {"code": "false"}):
                for heavy in ("true", "false"):
                    with self.subTest(job=job, kw=kw, heavy=heavy):
                        self.assertTrue(verdict("push", job, "skipped", heavy=heavy, **kw))
                        self.assertFalse(verdict("push", job, "failure", heavy=heavy, **kw))
                        self.assertFalse(verdict("push", job, "cancelled", heavy=heavy, **kw))

    def test_a_skip_fails_when_the_suite_is_on_on_a_push_too(self):
        for job in FAST:
            self.assertFalse(verdict("push", job, "skipped", suite="true"), job)


class HeavyJobs(unittest.TestCase):
    def test_heavy_allowed_a_skip_fails(self):
        for job in HEAVY:
            with self.subTest(job=job):
                self.assertFalse(verdict("pull_request", job, "skipped", heavy="true"))
                self.assertTrue(verdict("pull_request", job, "success", heavy="true"))
                self.assertFalse(verdict("pull_request", job, "failure", heavy="true"))
                self.assertFalse(verdict("pull_request", job, "cancelled", heavy="true"))

    def test_heavy_not_allowed_a_skip_passes(self):
        for job in HEAVY:
            with self.subTest(job=job):
                self.assertTrue(verdict("pull_request", job, "skipped", heavy="false"))
                self.assertTrue(verdict("pull_request", job, "success", heavy="false"))
                self.assertFalse(verdict("pull_request", job, "failure", heavy="false"))
                self.assertFalse(verdict("pull_request", job, "cancelled", heavy="false"))

    def test_a_markdown_only_pr_with_the_label_skips_them(self):
        for job in HEAVY + ("fuzz-build", "fuzz-short"):
            with self.subTest(job=job):
                self.assertTrue(verdict("pull_request", job, "skipped", heavy="true", code="false"))

    def test_a_suite_off_run_with_heavy_skips_them(self):
        for job in HEAVY:
            with self.subTest(job=job):
                self.assertTrue(verdict("push", job, "skipped", heavy="true", suite="false"))

    def test_an_empty_heavy_output_is_not_allowed(self):
        for job in HEAVY:
            self.assertTrue(verdict("pull_request", job, "skipped", heavy=""), job)

    def test_fuzz_build_skips_only_when_parsing_changed_or_heavy_is_not_allowed(self):
        self.assertFalse(verdict("pull_request", "fuzz-build", "skipped", heavy="true", parsing="false"))
        self.assertTrue(verdict("pull_request", "fuzz-build", "skipped", heavy="true", parsing="true"))
        self.assertTrue(verdict("pull_request", "fuzz-build", "skipped", heavy="false", parsing="false"))
        self.assertTrue(verdict("pull_request", "fuzz-build", "success", heavy="true", parsing="false"))
        self.assertFalse(verdict("pull_request", "fuzz-build", "failure", heavy="true", parsing="false"))
        self.assertFalse(verdict("pull_request", "fuzz-build", "cancelled", heavy="true", parsing="false"))
        # a run with no parsing output (not a PR) and heavy: the build must run
        self.assertFalse(verdict("schedule", "fuzz-build", "skipped", heavy="true"))

    def test_fuzz_short_fails_a_skip_only_when_heavy_is_allowed_and_parsing_changed(self):
        self.assertFalse(verdict("pull_request", "fuzz-short", "skipped", heavy="true", parsing="true"))
        self.assertTrue(verdict("pull_request", "fuzz-short", "skipped", heavy="true", parsing="false"))
        self.assertTrue(verdict("pull_request", "fuzz-short", "skipped", heavy="false", parsing="true"))
        self.assertTrue(verdict("pull_request", "fuzz-short", "success", heavy="true", parsing="true"))
        self.assertFalse(verdict("pull_request", "fuzz-short", "failure", heavy="true", parsing="true"))
        self.assertFalse(verdict("pull_request", "fuzz-short", "cancelled", heavy="false", parsing="true"))
        self.assertTrue(verdict("schedule", "fuzz-short", "skipped", heavy="true"))


class PullRequestOnlyJobs(unittest.TestCase):
    def test_a_skip_passes_off_a_pull_request_and_fails_on_one(self):
        for job in PR_ONLY:
            for event in ("push", "workflow_dispatch", "schedule", "workflow_call"):
                with self.subTest(job=job, event=event):
                    self.assertTrue(verdict(event, job, "skipped"))
                    self.assertTrue(verdict(event, job, "success"))
                    self.assertFalse(verdict(event, job, "failure"))
                    self.assertFalse(verdict(event, job, "cancelled"))
            with self.subTest(job=job, event="pull_request"):
                self.assertFalse(verdict("pull_request", job, "skipped"))
                self.assertTrue(verdict("pull_request", job, "success"))
                self.assertFalse(verdict("pull_request", job, "failure"))
                self.assertFalse(verdict("pull_request", job, "cancelled"))

    def test_the_whole_table_passes_for_the_skips_of_each_non_pr_event(self):
        skips = {j: "skipped" for j in PR_ONLY}
        for event in ("push", "workflow_dispatch", "schedule", "workflow_call"):
            _, failed = rust_checks.judge(event, needs(skips))
            self.assertEqual(failed, [], event)


class KeptCases(unittest.TestCase):
    THIN = {j: "skipped" for j in ALL_JOBS if j != "changes"}

    def test_a_push_of_code_with_the_suite_off_passes(self):
        _, failed = rust_checks.judge("push", needs(self.THIN, suite="false"))
        self.assertEqual(failed, [])

    def test_a_thin_push_passes(self):
        # only `what changed` ran (and `checks`); heavy false, suite false
        _, failed = rust_checks.judge("push", needs(self.THIN, suite="false", heavy="false"))
        self.assertEqual(failed, [])

    def test_a_push_that_refreshed_the_caches_runs_the_fast_tier_only(self):
        skips = {j: "skipped" for j in HEAVY + PR_ONLY + ("fuzz-build", "fuzz-short")}
        _, failed = rust_checks.judge("push", needs(skips, suite="true", heavy="false"))
        self.assertEqual(failed, [])

    def test_a_failed_changes_fails_a_skipped_job(self):
        _, failed = rust_checks.judge("push", needs({"lint": "skipped"}, code=None, suite=""))
        self.assertIn("lint", failed)

    def test_a_failed_changes_fails_itself(self):
        _, failed = rust_checks.judge("push", needs({"changes": "failure"}, code=None))
        self.assertIn("changes", failed)

    def test_changes_skipped_fails(self):
        _, failed = rust_checks.judge("pull_request", needs({"changes": "skipped"}))
        self.assertEqual(failed, ["changes"])
        _, failed = rust_checks.judge("pull_request", needs({"changes": "cancelled"}))
        self.assertEqual(failed, ["changes"])

    def test_bless_skipped_on_a_tune_pr_fails(self):
        self.assertFalse(verdict("pull_request", "bless", "skipped", tune="true"))
        self.assertFalse(verdict("pull_request", "bless", "skipped", tune="false"))
        self.assertTrue(verdict("pull_request", "bless", "success", tune="true"))
        self.assertTrue(verdict("push", "bless", "skipped", suite="false", tune="true"))

    def test_an_unknown_job_fails_a_skip_unless_the_code_is_off(self):
        ctx = needs(code="true")
        ctx["mystery"] = {"result": "skipped", "outputs": {}}
        self.assertIn("mystery", rust_checks.judge("pull_request", ctx)[1])
        ctx = needs(code="false")
        ctx["mystery"] = {"result": "skipped", "outputs": {}}
        self.assertNotIn("mystery", rust_checks.judge("pull_request", ctx)[1])
        ctx = needs(code=None)
        ctx["mystery"] = {"result": "skipped", "outputs": {}}
        self.assertIn("mystery", rust_checks.judge("pull_request", ctx)[1])

    def test_an_all_success_table_passes_everywhere(self):
        for event in ("pull_request", "push", "schedule", "workflow_dispatch", "workflow_call"):
            for heavy in ("true", "false"):
                _, failed = rust_checks.judge(event, needs(heavy=heavy))
                self.assertEqual(failed, [], (event, heavy))


class Cli(unittest.TestCase):
    def table(self, event, ctx):
        done = subprocess.run([sys.executable, "-I", SCRIPT, "table"], capture_output=True, text=True,
                              env={**os.environ, "EVENT": event, "NEEDS": json.dumps(ctx)})
        return done

    def test_every_job_is_listed_with_its_result_and_the_exit_is_zero(self):
        done = self.table("pull_request", needs(heavy="true"))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(sorted(done.stdout.splitlines()),
                         sorted(f"{j}: success" for j in ALL_JOBS))

    def test_a_failure_exits_one_and_the_error_line_names_job_result_and_flags(self):
        done = self.table("pull_request", needs({"cross": "skipped"}, heavy="true", parsing="false"))
        self.assertEqual(done.returncode, 1)
        lines = done.stdout.splitlines()
        self.assertIn("::error::cross: skipped (code=true suite=true heavy=true parsing=false tune=false)", lines)
        self.assertEqual(len([l for l in lines if l.startswith("::error::")]), 1)
        self.assertIn("lint: success", lines)
        self.assertEqual(len(lines), len(ALL_JOBS))

    def test_a_cancelled_job_exits_one(self):
        done = self.table("push", needs({"test": "cancelled"}))
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error::test: cancelled", done.stdout)

    def test_a_skipped_fast_job_exits_one(self):
        done = self.table("push", needs({"lint": "skipped"}))
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error::lint: skipped", done.stdout)

    def test_a_skipped_heavy_job_passes_when_heavy_is_false(self):
        done = self.table("push", needs({"bench": "skipped"}, heavy="false"))
        self.assertEqual(done.returncode, 0)
        self.assertIn("bench: skipped", done.stdout)

    def test_the_table_reads_the_event_from_the_env(self):
        ctx = needs({"frozen": "skipped"})
        self.assertEqual(self.table("pull_request", ctx).returncode, 1)
        self.assertEqual(self.table("push", ctx).returncode, 0)


class IsHeavy(unittest.TestCase):
    def labels(self, *names):
        return json.dumps(list(names))

    def test_a_pull_request_with_the_label_is_heavy_for_every_action(self):
        # The function sees only the label set, so every action (opened, synchronize, reopened,
        # labeled, unlabeled) is the same call.
        for action in ("opened", "synchronize", "reopened", "labeled", "unlabeled"):
            with self.subTest(action=action):
                self.assertTrue(rust_checks.is_heavy("pull_request", self.labels("ci:heavy"), ""))

    def test_a_pull_request_without_the_label_is_not_heavy(self):
        for labels in ("[]", self.labels("hold"), self.labels("cmd:status-now", "x")):
            with self.subTest(labels=labels):
                self.assertFalse(rust_checks.is_heavy("pull_request", labels, ""))

    def test_another_label_beside_the_heavy_one_stays_heavy(self):
        self.assertTrue(rust_checks.is_heavy("pull_request", self.labels("ci:heavy", "hold"), ""))
        self.assertTrue(rust_checks.is_heavy("pull_request", self.labels("hold", "ci:heavy"), ""))

    def test_the_label_compare_is_exact(self):
        for name in ("CI:heavy", "ci:heavy ", " ci:heavy", "ci:heavy2", "ci:heav", "heavy"):
            with self.subTest(name=name):
                self.assertFalse(rust_checks.is_heavy("pull_request", self.labels(name), ""))

    def test_the_heavy_input_does_not_count_on_a_pull_request(self):
        self.assertFalse(rust_checks.is_heavy("pull_request", "[]", "true"))

    def test_the_weekly_run_is_heavy(self):
        self.assertTrue(rust_checks.is_heavy("schedule", "null", ""))
        self.assertTrue(rust_checks.is_heavy("schedule", "", "false"))

    def test_a_push_is_not_heavy_even_with_null_labels(self):
        self.assertFalse(rust_checks.is_heavy("push", "null", ""))
        self.assertFalse(rust_checks.is_heavy("push", "", ""))
        self.assertFalse(rust_checks.is_heavy("push", self.labels("ci:heavy"), ""))

    def test_a_dispatch_is_heavy_only_for_the_true_input(self):
        self.assertTrue(rust_checks.is_heavy("workflow_dispatch", "null", "true"))
        self.assertFalse(rust_checks.is_heavy("workflow_dispatch", "null", "false"))
        self.assertFalse(rust_checks.is_heavy("workflow_dispatch", "null", ""))
        self.assertFalse(rust_checks.is_heavy("workflow_dispatch", self.labels("ci:heavy"), "false"))

    def test_a_call_is_heavy_only_for_the_true_input_whatever_the_callers_event(self):
        # In a called run the event is the caller's: Candidate is a dispatch, but any event counts.
        for event in ("push", "workflow_call", "workflow_dispatch"):
            with self.subTest(event=event):
                self.assertTrue(rust_checks.is_heavy(event, "null", "true"))
                self.assertFalse(rust_checks.is_heavy(event, "null", "false"))

    def test_the_true_input_is_exact(self):
        for value in ("True", "TRUE", "1", "yes", " true"):
            self.assertFalse(rust_checks.is_heavy("workflow_dispatch", "null", value), value)

    def test_a_label_list_that_cannot_be_read_fails_closed(self):
        # Not "no labels": a broken read must not silently skip the heavy tier.
        for bad in ("not json", '{"a": 1}', '"ci:heavy"', "[1, 2"):
            with self.subTest(labels=bad):
                with self.assertRaises(ValueError):
                    rust_checks.is_heavy("pull_request", bad, "")

    def test_the_label_list_is_not_read_off_a_pull_request(self):
        self.assertFalse(rust_checks.is_heavy("push", "not json", ""))
        self.assertTrue(rust_checks.is_heavy("schedule", "not json", ""))
        self.assertTrue(rust_checks.is_heavy("workflow_dispatch", "not json", "true"))


class HeavyCli(unittest.TestCase):
    def run_cli(self, **env):
        base = {k: v for k, v in os.environ.items() if k not in ("EVENT", "LABELS", "HEAVY_INPUT")}
        return subprocess.run([sys.executable, "-I", SCRIPT, "heavy"], capture_output=True, text=True,
                              env={**base, **env})

    def test_it_prints_exactly_one_line_for_github_output(self):
        for env, want in (
            ({"EVENT": "pull_request", "LABELS": '["ci:heavy"]', "HEAVY_INPUT": ""}, "heavy=true\n"),
            ({"EVENT": "pull_request", "LABELS": "[]", "HEAVY_INPUT": ""}, "heavy=false\n"),
            ({"EVENT": "schedule", "LABELS": "null", "HEAVY_INPUT": ""}, "heavy=true\n"),
            ({"EVENT": "push", "LABELS": "null", "HEAVY_INPUT": ""}, "heavy=false\n"),
            ({"EVENT": "workflow_dispatch", "LABELS": "null", "HEAVY_INPUT": "true"}, "heavy=true\n"),
            ({"EVENT": "workflow_dispatch", "LABELS": "null", "HEAVY_INPUT": "false"}, "heavy=false\n"),
        ):
            with self.subTest(env=env):
                done = self.run_cli(**env)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertEqual(done.stdout, want)

    def test_missing_variables_are_not_heavy(self):
        done = self.run_cli()
        self.assertEqual((done.returncode, done.stdout), (0, "heavy=false\n"))

    def test_an_unreadable_label_list_fails_the_step(self):
        done = self.run_cli(EVENT="pull_request", LABELS="not json", HEAVY_INPUT="")
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(done.stdout, "")
        self.assertIn("::error::", done.stderr)

    def test_an_unknown_subcommand_fails(self):
        done = subprocess.run([sys.executable, "-I", SCRIPT, "nope"], capture_output=True, text=True)
        self.assertNotEqual(done.returncode, 0)


if __name__ == "__main__":
    unittest.main()
