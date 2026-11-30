#!/usr/bin/env python3
"""The `heavy` flag and the `rust checks` table of rust.yml.

  rust_checks.py heavy   reads EVENT, LABELS, HEAVY_INPUT; prints `heavy=true|false`.
  rust_checks.py table   reads EVENT, NEEDS (the `needs` context as JSON); prints one line per job,
                         an `::error::` line per job that fails, and exits 1 on any failure.

Standard library only. Tested by test_rust_checks.py.
"""

import json
import os
import sys

HEAVY_LABEL = "ci:heavy"


def is_heavy(event, labels_json, heavy_input):
    """Whether the heavy tier may run.

    A pull request: its labels hold `ci:heavy`. The weekly run: always. Any other event (a
    dispatch, or a call, whose event is the caller's): the `heavy` input is `true`."""
    if event == "pull_request":
        # `null` or empty is no labels; anything else that is not a JSON list is an error, so a
        # broken read fails the run instead of silently skipping the heavy tier.
        labels = json.loads(labels_json) if labels_json.strip() else None
        if labels is None:
            labels = []
        if not isinstance(labels, list):
            raise ValueError(f"LABELS is not a JSON list: {labels_json!r}")
        return HEAVY_LABEL in labels
    if event == "schedule":
        return True
    return heavy_input == "true"


def must_run(job, ctx):
    """Whether `job` had to run; a skipped job passes only when this is false.

    `ctx` holds `event` and the `changes` outputs `code`, `suite`, `heavy`, plus `parsing`."""
    suite_off = ctx["code"] == "false" or ctx["suite"] == "false"
    allowed = ctx["heavy"] == "true" and not suite_off
    pr = ctx["event"] == "pull_request"
    parsing = ctx["parsing"] == "true"
    if job == "changes":
        return True
    if job in ("frozen", "fuzz-changes"):
        return pr
    if job in ("lint", "bless", "test", "net", "fuzz-stable", "cargo-deny"):
        return not suite_off
    if job in ("cross", "test-heavy", "bench-list", "bench", "bench-profile"):
        return allowed
    if job == "fuzz-build":
        return allowed and not parsing
    if job == "fuzz-short":
        return allowed and parsing
    # Any other job: fail closed, as the code flag says (empty, a failed `changes`, is not false).
    return ctx["code"] != "false"


def judge(event, needs):
    """The table: (rows, failed). `rows` are the lines to print, in job order; `failed` names the
    jobs that fail the check. A job passes when it succeeded, or was skipped and did not have to
    run; failure, cancelled and a skip that had to run fail."""
    changes = needs.get("changes", {}).get("outputs") or {}
    fuzz = needs.get("fuzz-changes", {}).get("outputs") or {}
    ctx = {
        "event": event,
        "code": changes.get("code") or "",
        "suite": changes.get("suite") or "",
        "heavy": changes.get("heavy") or "",
        "parsing": fuzz.get("parsing") or "",
        "tune": changes.get("tune-changes") or "",
    }
    rows, failed = [], []
    for job in sorted(needs):
        result = needs[job].get("result")
        if result == "success" or (result == "skipped" and not must_run(job, ctx)):
            rows.append(f"{job}: {result}")
        else:
            rows.append(
                f"::error::{job}: {result} (code={ctx['code']} suite={ctx['suite']} "
                f"heavy={ctx['heavy']} parsing={ctx['parsing']} tune={ctx['tune']})"
            )
            failed.append(job)
    return rows, failed


def main(argv):
    if len(argv) != 2 or argv[1] not in ("heavy", "table"):
        print("usage: rust_checks.py heavy|table", file=sys.stderr)
        return 2
    env = os.environ
    if argv[1] == "heavy":
        try:
            heavy = is_heavy(env.get("EVENT", ""), env.get("LABELS", ""), env.get("HEAVY_INPUT", ""))
        except ValueError as e:
            print(f"::error::cannot read the pull request's labels: {e}", file=sys.stderr)
            return 1
        print("heavy=" + ("true" if heavy else "false"))
        return 0
    rows, failed = judge(env.get("EVENT", ""), json.loads(env["NEEDS"]))
    print("\n".join(rows))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
