"""Tests for rust.yml: the test jobs, the two tiers and the push gating. Run: python3 -m unittest discover -s .github/scripts

Text checks, no YAML library: the workflow is read as lines. The x86_64 test job also runs the
ignored command-cap measurement (in `test-heavy`), so a rise of the longest bot run fails in the
PR that causes it.
"""

import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")
WORKFLOWS = os.path.join(ROOT, ".github", "workflows")
STEP_NAME = "Command cap measurement (longest bot run)"
RELEASE_RUN = "cargo nextest run --locked --release --profile ci"
CAP_RUN = RELEASE_RUN + " --run-ignored only -E 'test(=command_cap::measure_the_longest_run)'"
FILTERSET = "test(/^corpus::/) | test(=engine::the_golden_hash_is_the_same_on_every_platform)"
FILTERED_RUN = RELEASE_RUN + " -E '" + FILTERSET + "'"
# The heavy tier's gate, copied into the `if:` of every heavy job (with the extras named below).
HEAVY_GATE = (
    "!cancelled() && needs.changes.outputs.code == 'true' && needs.changes.outputs.heavy == 'true'"
    " && needs.lint.result == 'success' && needs.bless.result == 'success'"
    " && contains(fromJSON('[\"success\",\"skipped\"]'), needs.frozen.result)"
)
HEAVY_IFS = {
    "cross": HEAVY_GATE,
    "test-heavy": HEAVY_GATE,
    "bench-list": HEAVY_GATE,
    "bench": HEAVY_GATE + " && needs.bench-list.result == 'success'",
    "fuzz-build": HEAVY_GATE + " && needs.fuzz-changes.outputs.parsing != 'true'",
    "fuzz-short": HEAVY_GATE + " && needs.fuzz-changes.outputs.parsing == 'true'",
}
HEAVY_NEEDS = {
    "cross": ["changes", "lint", "bless", "frozen"],
    "test-heavy": ["changes", "lint", "bless", "frozen"],
    "bench-list": ["changes", "lint", "bless", "frozen"],
    "bench": ["changes", "lint", "bless", "frozen", "bench-list"],
    "fuzz-build": ["changes", "lint", "bless", "frozen", "fuzz-changes"],
    "fuzz-short": ["changes", "lint", "bless", "frozen", "fuzz-changes"],
}
BENCH_PROFILE_IF = (
    "${{ !cancelled() && needs.changes.outputs.code == 'true' && needs.changes.outputs.heavy == 'true'"
    " && needs.bench.result != 'skipped' }}"
)
FAST_JOBS = ("lint", "bless", "test", "net", "fuzz-stable", "cargo-deny")
SUITE_JOBS = FAST_JOBS
HEAVY_JOBS = ("cross", "test-heavy", "fuzz-build", "fuzz-short", "bench-list", "bench", "bench-profile")
PR_JOBS = ("frozen", "fuzz-changes")


def read(name):
    with open(os.path.join(WORKFLOWS, name), encoding="utf-8") as f:
        return f.read()


def read_root(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


def job_block(text, job_id):
    m = re.search(rf"^  {re.escape(job_id)}:\n((?:(?:   .*)?\n)*)", text, re.M)
    assert m, f"no job {job_id}"
    return m.group(1)


def job_ids(text):
    return re.findall(r"^  ([A-Za-z0-9_-]+):\n", text.split("\njobs:\n", 1)[1], re.M)


def header(block):
    return block.split("    steps:")[0]


def needs_of(block):
    """The ids of the `needs:` line of a job (a bare id or a flow list)."""
    m = re.search(r"^    needs: \[?([^\]\n]*)\]?$", header(block), re.M)
    assert m, "no needs"
    return [n.strip() for n in m.group(1).split(",")]


def trigger(text, name):
    m = re.search(rf"^  {name}:\n((?:    .*\n|\n)*)", text.split("\npermissions:", 1)[0], re.M)
    assert m, f"no trigger {name}"
    return m.group(1)


def step_block(block, step_id):
    """The step with `- id: <step_id>`, to the next step."""
    m = re.search(rf"^      - id: {re.escape(step_id)}\n((?:(?!      - ).*\n)*)", block, re.M)
    assert m, f"no step id {step_id}"
    return m.group(0)


def step(block, name):
    """The step named `name`, from its `- name:` line to the next step."""
    m = re.search(
        rf"^      - name: {re.escape(name)}\n((?:(?!      - ).*\n)*)", block, re.M
    )
    assert m, f"no step '{name}'"
    # Comments above the next step sit before its `- ` line: not part of this one.
    return re.sub(r"(?:^ *#.*\n)+\Z", "", m.group(0), flags=re.M)


def script_after(block, anchor):
    """The `run: |` script of the step that starts at the line `anchor`, dedented."""
    lines = block.splitlines()
    i = lines.index(anchor)
    j = next(n for n in range(i, len(lines)) if lines[n].strip() == "run: |")
    indent = len(lines[j]) - len(lines[j].lstrip()) + 2
    body = []
    for l in lines[j + 1:]:
        if l.strip() and len(l) - len(l.lstrip()) < indent:
            break
        body.append(l[indent:])
    return "\n".join(body) + "\n"


class CommandCapStep(unittest.TestCase):
    def setUp(self):
        self.text = read("rust.yml")
        self.test = job_block(self.text, "test-heavy")

    def test_the_test_job_runs_the_command_cap_measurement(self):
        s = step(self.test, STEP_NAME)
        self.assertEqual(re.findall(r"^\s+(?:- )?if:.*$", s, re.M), ["        if: matrix.arch == 'x86_64' && matrix.profile == 'release'"])
        self.assertIn(CAP_RUN, s)
        for banned in ("--all-features", "--run-ignored all", "continue-on-error"):
            self.assertNotIn(banned, s)

    def test_it_reuses_the_release_build(self):
        lines = self.test.splitlines()
        plain = lines.index("        run: " + RELEASE_RUN)
        self.assertEqual(lines[plain - 1], "      - if: matrix.profile == 'release'")
        cap = next(i for i, l in enumerate(lines) if l == f"      - name: {STEP_NAME}")
        self.assertLess(plain, cap)

    def test_it_is_gated_like_the_other_test_steps(self):
        self.assertEqual(needs_of(self.test), HEAVY_NEEDS["test-heavy"])
        self.assertIn("    if: ${{ " + HEAVY_IFS["test-heavy"] + " }}\n", header(self.test))
        self.assertRegex(job_block(self.text, "checks"), r"needs:.*\btest-heavy\b")
        self.assertIn(r"grep -qv '\.md$'", job_block(self.text, "changes"))

    def test_the_failure_tells_the_author_to_re_pin_in_the_pr(self):
        s = step(self.test, STEP_NAME)
        self.assertRegex(s, r"::error[^\n]*MEASURED_MOST")
        self.assertIn("in this PR", s)
        self.assertIn("tests/command_cap.rs", s)
        self.assertTrue(s.rstrip().endswith('exit "$status"'))

    def test_the_junit_files_stay_apart(self):
        s = step(self.test, STEP_NAME)
        first = s.index("mv target/nextest/ci/junit.xml target/nextest/ci/junit-release.xml")
        run = s.index(CAP_RUN)
        last = s.index("mv target/nextest/ci/junit.xml target/nextest/ci/junit-command-cap.xml")
        self.assertLess(first, run)
        self.assertLess(run, last)
        self.assertIn("path: target/nextest/ci/junit*.xml", self.test)

    def test_the_test_it_names_exists_and_says_re_pin(self):
        src = read_root("tests/command_cap.rs")
        self.assertRegex(src, r"#\[ignore[^\n]*\]\nfn measure_the_longest_run")
        self.assertIn("re-pin MEASURED_MOST", src)
        self.assertIn("--run-ignored all", read("deep.yml"))

    def test_the_pin_is_exact_so_a_fall_re_pins_too(self):
        src = read_root("tests/command_cap.rs")
        self.assertIn("most == MEASURED_MOST,", src)
        self.assertNotIn("most <= MEASURED_MOST", src)

    def test_workflow_rules_hold(self):
        lines = self.text.splitlines()
        self.assertLess(lines.index("permissions: {}"), lines.index("jobs:"))
        self.assertIn("contents: read", self.test)
        for i, l in enumerate(lines):
            if "uses: actions/checkout@" in l:
                self.assertIn("persist-credentials: false", "\n".join(lines[i : i + 6]))
        for job in job_ids(self.text):
            self.assertIn("    permissions:", header(job_block(self.text, job)), job)
        self.assertNotIn("pull_request_target", self.text)


class CiSpeed(unittest.TestCase):
    """The CI cost rules of rust.yml: one toolchain install, no duplicate builds, pushes to main."""

    def setUp(self):
        self.text = read("rust.yml")

    def test_one_toolchain_install_that_reads_rust_toolchain_toml(self):
        self.assertNotIn("toolchain install stable", self.text)
        self.assertNotIn("default stable", self.text)
        for job in ("lint", "bless", "test", "test-heavy", "cross", "net", "fuzz-stable", "bench",
                    "fuzz-build", "fuzz-short"):
            block = job_block(self.text, job)
            lines = block.split("    steps:\n", 1)[1].splitlines()
            self.assertIn("      - run: rustup toolchain install", lines, job)
            install = lines.index("      - run: rustup toolchain install")
            later = [i for i, l in enumerate(lines)
                     if "Swatinem/rust-cache" in l or re.search(r"\bcargo\b", l)]
            self.assertTrue(later and install < min(later), job)
        for job in ("fuzz-build", "fuzz-short"):
            self.assertIn('rustup toolchain install "$FUZZ_NIGHTLY" --profile minimal',
                          job_block(self.text, job))
        for job in ("cross", "net"):
            self.assertNotIn("--target", "\n".join(
                l for l in job_block(self.text, job).splitlines() if "rustup" in l), job)

    def test_cargo_deny_is_one_job_on_the_pinned_binary(self):
        block = job_block(self.text, "cargo-deny")
        self.assertNotIn("strategy", block)
        self.assertNotIn("cargo-deny-action", block)
        self.assertIn('CARGO_DENY_VERSION: "0.20.2"', block)
        self.assertRegex(block, r'CARGO_DENY_SHA256: "?[0-9a-f]{64}"?\n')
        self.assertLess(block.index("sha256sum -c"), block.index("tar -xzf"))
        self.assertIn("      - run: rustup toolchain install\n", block)
        for manifest in ("Cargo.toml", "fuzz/Cargo.toml"):
            self.assertIn(f"cargo deny --manifest-path {manifest} check", block)
        self.assertRegex(job_block(self.text, "checks"), r"needs:.*\bcargo-deny\b")

    def test_fuzz_build_is_skipped_when_the_short_run_builds_the_same_targets(self):
        head = header(job_block(self.text, "fuzz-build"))
        self.assertIn("needs: [changes, lint, bless, frozen, fuzz-changes]", head)
        self.assertIn("!cancelled()", head)
        self.assertIn("needs.changes.outputs.code == 'true'", head)
        self.assertIn("needs.changes.outputs.heavy == 'true'", head)
        self.assertIn("needs.fuzz-changes.outputs.parsing != 'true'", head)
        # It still saves the nightly cache on main, which the short run only reads.
        self.assertIn("save-if: ${{ github.ref == 'refs/heads/main' }}", job_block(self.text, "fuzz-build"))

    def test_the_frozen_manifest_test_runs_in_every_tests_leg(self):
        frozen = job_block(self.text, "frozen")
        self.assertIn("fetch-depth: 0", frozen)
        self.assertIn("Nothing in a frozen corpus folder changed", frozen)
        self.assertIn("github.event_name == 'pull_request'", frozen)
        # The unfiltered runs cover it, `test`'s x86_64 debug run (every PR) and `test-heavy`'s
        # release run (no filter, no skip); the filtered Windows and macOS step selects it too.
        lines = job_block(self.text, "test-heavy").splitlines()
        i = lines.index("        run: " + RELEASE_RUN)
        self.assertEqual(lines[i - 1], "      - if: matrix.profile == 'release'")
        fast = job_block(self.text, "test")
        self.assertIn("      - if: matrix.profile == 'debug'\n        run: cargo nextest run --locked --all-features --profile ci\n", fast)
        self.assertIn("test(/^corpus::/)", fast)
        self.assertEqual(fast.count("corpus::"), 1)
        src = read_root("tests/corpus.rs")
        self.assertRegex(src, r"#\[test\]\nfn the_frozen_corpus_is_unchanged")
        self.assertNotRegex(src, r"#\[ignore[^\n]*\]\nfn the_frozen_corpus_is_unchanged")

    def test_the_bench_head_builds_where_rust_cache_keeps_the_target(self):
        block = job_block(self.text, "bench")
        self.assertNotIn("echo \"CARGO_TARGET_DIR=", block)
        self.assertIn('CARGO_TARGET_DIR="$RUNNER_TEMP/target-base" cargo bench', block)
        cache = block[block.index("uses: Swatinem/rust-cache@v2"):]
        cache = cache.split("      - name:")[0]
        self.assertIn("key: bench\n", cache)
        self.assertIn("save-if: ${{ github.ref == 'refs/heads/main' }}", cache)

    def test_debug_and_release_tests_are_parallel_legs(self):
        want = {
            "test": [
                ("x86_64", "ubuntu-latest", "debug"),
                ("windows-x86_64", "windows-latest", "release"),
                ("macos-arm64", "macos-latest", "release"),
            ],
            "test-heavy": [
                ("x86_64", "ubuntu-latest", "release"),
                ("arm64", "ubuntu-24.04-arm", "debug"),
                ("arm64", "ubuntu-24.04-arm", "release"),
            ],
        }
        for job, legs in want.items():
            block = job_block(self.text, job)
            self.assertEqual(re.findall(
                r"- arch: (\S+)\n\s+runner: (\S+)\n\s+profile: (\S+)\n", block), legs, job)
            self.assertNotIn("matrix.debug", block)
            self.assertIn("name: tests on ${{ matrix.arch }} (${{ matrix.profile }})", block)
            cache = block[block.index("uses: Swatinem/rust-cache@v2"):].split("      - ")[0]
            self.assertIn("key: ${{ matrix.profile }}", cache)
            self.assertIn("name: junit-${{ matrix.arch }}-${{ matrix.profile }}", block)
            self.assertIn("name: corpus-diff-${{ matrix.arch }}-${{ matrix.profile }}", block)
        debug_run = "cargo nextest run --locked --all-features --profile ci"
        for job in want:
            block = job_block(self.text, job)
            i = block.index(debug_run)
            self.assertIn("if: matrix.profile == 'debug'", block[:i].split("      - ")[-1], job)
            self.assertNotIn("mv target/nextest", block[i:].split("      - ")[0], job)
        # The doctest runs once, in the fast tier's x86_64 debug leg.
        block = job_block(self.text, "test")
        doc = block.index("cargo test --doc --locked --all-features")
        self.assertIn("matrix.arch == 'x86_64' && matrix.profile == 'debug'",
                      block[:doc].split("      - ")[-1])
        self.assertNotIn("cargo test --doc", job_block(self.text, "test-heavy"))

    def test_windows_and_macos_run_the_corpus_and_the_golden_hash_only(self):
        block = job_block(self.text, "test")
        lines = block.splitlines()
        i = lines.index("        run: " + FILTERED_RUN)
        self.assertEqual(lines[i - 1], "      - if: matrix.profile == 'release'")
        self.assertNotIn("github.event_name", "\n".join(lines[i - 1 : i + 1]))
        # The full release suite is test-heavy's x86_64 leg only.
        self.assertNotIn("        run: " + RELEASE_RUN, lines)
        self.assertEqual(block.count("--release"), 1)
        self.assertNotIn("command_cap", block)
        self.assertIn("fn the_golden_hash_is_the_same_on_every_platform", read_root("tests/engine.rs"))
        integration = read_root("tests/integration.rs")
        self.assertRegex(integration, r"(?m)^mod engine;")
        self.assertRegex(integration, r"(?m)^mod corpus;")
        self.assertIn("fn the_frozen_corpus_is_unchanged", read_root("tests/corpus.rs"))


ZEROS = "0" * 40


class PushGating(unittest.TestCase):
    """A push to main runs the fast suite only when a cache-refreshing file changed."""

    def setUp(self):
        if not all(shutil.which(t) for t in ("bash", "git", "jq")):
            self.skipTest("bash, git or jq is missing")
        self.text = read("rust.yml")

    def git(self, tmp, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *args], cwd=tmp,
                              check=True, capture_output=True, text=True).stdout.strip()

    def changes(self, event, files=(), before="parent", base_ref="main", head_ref="feature"):
        """Run the `what changed` script after a commit that writes `files`; returns its outputs."""
        script = script_after(job_block(self.text, "changes"), "      - id: diff")
        with tempfile.TemporaryDirectory() as tmp:
            self.git(tmp, "init", "-q")
            for name in ("README.md", "src/lib.rs"):
                os.makedirs(os.path.dirname(os.path.join(tmp, name)), exist_ok=True)
                with open(os.path.join(tmp, name), "w") as f:
                    f.write("base")
            self.git(tmp, "add", "-A")
            self.git(tmp, "commit", "-q", "-m", "base")
            parent = self.git(tmp, "rev-parse", "HEAD")
            for name in files:
                os.makedirs(os.path.dirname(os.path.join(tmp, name)) or tmp, exist_ok=True)
                with open(os.path.join(tmp, name), "w") as f:
                    f.write("changed")
            self.git(tmp, "add", "-A")
            self.git(tmp, "commit", "-q", "-m", "change", "--allow-empty")
            sha = self.git(tmp, "rev-parse", "HEAD")
            out = os.path.join(tmp, "out")
            env = {**os.environ, "EVENT": event, "BASE_REF": base_ref, "HEAD_REF": head_ref,
                   "BASE": parent, "BEFORE": parent if before == "parent" else before, "SHA": sha,
                   "GITHUB_OUTPUT": out, "RUNNER_TEMP": tmp}
            subprocess.run(["bash", "-c", script], cwd=tmp, env=env, check=True, capture_output=True)
            with open(out) as f:
                return dict(l.strip().split("=", 1) for l in f if "=" in l)

    def test_a_push_of_only_code_skips_the_suite(self):
        got = self.changes("push", ["src/x.rs"])
        self.assertEqual((got["code"], got["suite"]), ("true", "false"))

    def test_a_push_of_a_cache_refreshing_file_runs_the_suite(self):
        for f in ("Cargo.lock", "fuzz/Cargo.lock", "rust-toolchain.toml", ".github/workflows/rust.yml"):
            self.assertEqual(self.changes("push", [f])["suite"], "true", f)

    def test_a_push_the_step_cannot_judge_runs_the_suite(self):
        for before in (ZEROS, "1" * 40):
            self.assertEqual(self.changes("push", ["src/x.rs"], before=before)["suite"], "true", before)

    def test_the_weekly_run_runs_the_suite(self):
        got = self.changes("schedule", base_ref="")
        self.assertEqual((got["code"], got["suite"]), ("true", "true"))

    def test_a_dispatch_and_a_call_run_the_whole_suite(self):
        for event in ("workflow_dispatch", "workflow_call"):
            got = self.changes(event, base_ref="")
            self.assertEqual((got["code"], got["suite"]), ("true", "true"), event)

    def test_a_docs_only_pull_request_has_no_code_and_the_suite_flag_true(self):
        got = self.changes("pull_request", ["README.md"])
        self.assertEqual((got["code"], got["suite"]), ("false", "true"))
        got = self.changes("pull_request", ["src/x.rs"])
        self.assertEqual((got["code"], got["suite"]), ("true", "true"))

    def test_the_suite_jobs_wait_for_the_suite_flag_and_the_bench_does_not(self):
        for job in SUITE_JOBS:
            head = header(job_block(self.text, job))
            self.assertIn("needs.changes.outputs.suite == 'true'", head, job)
            self.assertNotIn("outputs.heavy", head, job)
        for job in HEAVY_JOBS:
            head = header(job_block(self.text, job))
            self.assertIn("needs.changes.outputs.heavy == 'true'", head, job)
            self.assertNotIn("outputs.suite", head, job)
        for job in PR_JOBS:
            head = header(job_block(self.text, job))
            self.assertNotIn("outputs.suite", head, job)
            self.assertNotIn("outputs.heavy", head, job)

    def tune_guard(self, files):
        """Run the `what changed` script for a `tune/` PR that writes `files`, stopped where the
        toolchain install starts (the numbers-only compare needs a base worktree). Returns
        (exit code, stdout, stderr)."""
        script = script_after(job_block(self.text, "changes"), "      - id: diff")
        script, n = re.subn(r"^\s*rustup toolchain install$", "echo guard-passed; exit 0", script, flags=re.M)
        self.assertEqual(n, 1)
        with tempfile.TemporaryDirectory() as tmp:
            self.git(tmp, "init", "-q")
            os.makedirs(os.path.join(tmp, "src"))
            for name in ("README.md", "src/lib.rs"):
                with open(os.path.join(tmp, name), "w") as f:
                    f.write("base")
            self.git(tmp, "add", "-A")
            self.git(tmp, "commit", "-q", "-m", "base")
            parent = self.git(tmp, "rev-parse", "HEAD")
            for name in files:
                os.makedirs(os.path.dirname(os.path.join(tmp, name)), exist_ok=True)
                with open(os.path.join(tmp, name), "w") as f:
                    f.write("changed")
            self.git(tmp, "add", "-A")
            self.git(tmp, "commit", "-q", "-m", "change")
            sha = self.git(tmp, "rev-parse", "HEAD")
            env = {**os.environ, "EVENT": "pull_request", "BASE_REF": "main", "HEAD_REF": "tune/x",
                   "BASE": parent, "BEFORE": parent, "SHA": sha,
                   "GITHUB_OUTPUT": os.path.join(tmp, "out"), "RUNNER_TEMP": tmp}
            done = subprocess.run(["bash", "-c", script], cwd=tmp, env=env, capture_output=True, text=True)
            return done.returncode, done.stdout, done.stderr

    TUNE_ALLOWED = [
        "content/pack.json",
        "tests/corpus/current/x/run.replay",
        "tests/golden/x.snap",
        "tests/bench_pins.toml",
        "tests/pack_pins.toml",
        "fuzz/regressions/replay_load/equipment-action.replay",
        "README.md",
    ]

    def test_a_tune_pr_may_touch_every_file_a_pack_or_corpus_bless_writes(self):
        for f in self.TUNE_ALLOWED:
            code, out, err = self.tune_guard([f])
            self.assertEqual(code, 0, f"{f}: {err}")
            self.assertIn("guard-passed", out, f)

    def test_a_tune_pr_may_not_touch_other_files(self):
        for f in ("fuzz/regressions/replay_load/split-input-run.replay", "src/x.rs"):
            code, _, err = self.tune_guard([f])
            self.assertEqual(code, 1, f)
            self.assertIn(f, err)

    def test_the_tune_guard_error_names_the_two_pins(self):
        error = next(l for l in self.text.splitlines() if "Error: tune/ PR touches files outside" in l)
        self.assertIn("tests/pack_pins.toml", error)
        self.assertIn("fuzz/regressions/replay_load/equipment-action.replay", error)

    def test_the_bless_job_runs_on_a_tune_pr_and_its_comment_lists_every_set(self):
        header = job_block(self.text, "bless").split("    steps:")[0]
        self.assertIn("if: needs.changes.outputs.code == 'true' && needs.changes.outputs.suite == 'true'\n", header)
        self.assertNotIn("tune-changes", header)
        lines = self.text.split("  bless:\n")[0].splitlines()
        comment = []
        for l in reversed(lines):
            if not l.strip().startswith("#"):
                break
            comment.append(l)
        for word in ("schema", "corpus", "goldens", "content pack", "pack pins", "fuzz regression", "bench pins"):
            self.assertIn(word, " ".join(comment), word)

    def test_every_push_has_its_own_concurrency_group(self):
        group = self.text.split("concurrency:")[1].split("env:")[0]
        self.assertIn("github.event.pull_request.number || github.run_id", group)
        self.assertNotIn("github.sha", group)
        self.assertNotIn("github.ref }}", group)
        # A label other than ci:heavy runs in its own group, so it never cancels the real run.
        self.assertIn("(github.event.action == 'labeled' || github.event.action == 'unlabeled')"
                      " && github.event.label.name != 'ci:heavy'"
                      " && format('-label-{0}', github.event.label.name) || ''", group)
        self.assertIn("cancel-in-progress: ${{ github.event_name == 'pull_request' }}", group)


class Tiers(unittest.TestCase):
    """The two tiers: what starts the workflow, the heavy gate, and `rust checks`."""

    def setUp(self):
        self.text = read("rust.yml")

    def test_the_triggers(self):
        self.assertTrue(self.text.split("\nname: Rust\n")[1].startswith("\n"))
        types = re.search(r"^    types: \[([^\]]*)\]$", trigger(self.text, "pull_request"), re.M)
        self.assertIsNotNone(types)
        self.assertEqual([t.strip() for t in types.group(1).split(",")],
                         ["opened", "synchronize", "reopened", "labeled", "unlabeled"])
        for name in ("workflow_dispatch", "workflow_call"):
            block = trigger(self.text, name)
            self.assertRegex(block, r"(?m)^    inputs:\n      heavy:\n(?:        .*\n)*", name)
            heavy = block.split("      heavy:\n", 1)[1]
            self.assertIn("        type: boolean\n", heavy, name)
            self.assertIn("        default: false\n", heavy, name)
        self.assertIn("    branches: [main]\n", trigger(self.text, "push"))
        self.assertIn("cron:", trigger(self.text, "schedule"))

    def test_every_job_is_in_the_table_and_the_fast_tier_never_waits_for_a_heavy_job(self):
        ids = job_ids(self.text)
        checks = set(needs_of(job_block(self.text, "checks")))
        self.assertEqual(set(ids) - {"checks"}, checks)
        for job in FAST_JOBS + PR_JOBS + ("changes",):
            waits = set(needs_of(job_block(self.text, job))) if "    needs:" in header(job_block(self.text, job)) else set()
            self.assertFalse(waits & set(HEAVY_JOBS), job)

    def test_every_heavy_job_has_the_heavy_gate_and_waits_for_the_fast_gates(self):
        for job, want in HEAVY_IFS.items():
            head = header(job_block(self.text, job))
            self.assertIn("    if: ${{ " + want + " }}\n", head, job)
            self.assertEqual(needs_of(job_block(self.text, job)), HEAVY_NEEDS[job], job)
        profile = job_block(self.text, "bench-profile")
        self.assertIn("    if: " + BENCH_PROFILE_IF + "\n", header(profile))
        self.assertEqual(needs_of(profile), ["changes", "bench"])

    def test_rust_checks_runs_the_script(self):
        block = job_block(self.text, "checks")
        self.assertIn("    name: rust checks\n", block)
        self.assertIn("    if: always()\n", block)
        self.assertIn("    permissions:\n      contents: read\n", block)
        self.assertNotIn("permissions: {}", block)
        self.assertIn("      - uses: actions/checkout@v7\n        with:\n"
                      "          sparse-checkout: .github/scripts\n"
                      "          persist-credentials: false\n", block)
        self.assertIn("          EVENT: ${{ github.event_name }}\n"
                      "          NEEDS: ${{ toJSON(needs) }}\n", block)
        self.assertIn("        run: python3 -I .github/scripts/rust_checks.py table\n", block)
        self.assertNotIn("jq ", block)
        self.assertIn("\nname: Rust\n", self.text)

    def test_changes_computes_the_flag_with_the_script(self):
        block = job_block(self.text, "changes")
        checkout = block.split("      - id: flags")[0]
        self.assertIn("uses: actions/checkout@v7", checkout)
        self.assertNotIn("if:", checkout.split("    steps:")[1])
        self.assertIn("      heavy: ${{ steps.flags.outputs.heavy }}\n", block)
        self.assertIn("          EVENT: ${{ github.event_name }}\n"
                      "          LABELS: ${{ toJSON(github.event.pull_request.labels.*.name) }}\n"
                      "          HEAVY_INPUT: ${{ inputs.heavy }}\n", block)
        self.assertIn('python3 -I .github/scripts/rust_checks.py heavy >> "$GITHUB_OUTPUT"', block)
        self.assertIn(r"grep -qv '\.md$'", block)

    def flags(self, **env):
        run = re.search(r"^        run: (python3 .*)$", step_block(job_block(self.text, "changes"), "flags"), re.M)
        script = run.group(1)
        with tempfile.TemporaryDirectory() as tmp:
            out = os.path.join(tmp, "out")
            base = {k: v for k, v in os.environ.items() if k not in ("EVENT", "LABELS", "HEAVY_INPUT")}
            subprocess.run(["bash", "-c", script], cwd=ROOT, check=True, capture_output=True,
                           env={**base, "GITHUB_OUTPUT": out, **env})
            with open(out) as f:
                return f.read()

    def test_the_flags_step_writes_one_output_line(self):
        self.assertEqual(self.flags(EVENT="pull_request", LABELS='["ci:heavy"]', HEAVY_INPUT=""), "heavy=true\n")
        self.assertEqual(self.flags(EVENT="pull_request", LABELS="[]", HEAVY_INPUT=""), "heavy=false\n")
        self.assertEqual(self.flags(EVENT="push", LABELS="null", HEAVY_INPUT=""), "heavy=false\n")


if __name__ == "__main__":
    unittest.main()
