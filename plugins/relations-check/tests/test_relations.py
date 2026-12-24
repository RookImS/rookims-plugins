"""relations-check 스크립트의 테스트. 표준 라이브러리 unittest로 실행한다(저장소 루트 docs/development.ko.md '검사').

실행: plugins/relations-check에서 `python3 -m unittest discover -s tests`
"""

from __future__ import annotations

import getpass
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Callable

PLUGIN = Path(__file__).resolve().parent.parent
SCRIPTS = PLUGIN / "scripts"
HOOKS = PLUGIN / "hooks"
sys.path.insert(0, str(SCRIPTS))

from calls import (Change, Edit, Span, prune_ledger, read_ledger, record_call_end,  # noqa: E402
                   record_call_start, record_edit, record_shell_changes, scan_shell_changes,
                   without_other_sessions)
from links import (Link, Pending, Unmatched, pair_names, pending_links, scan_links, scan_mentions,  # noqa: E402
                   scan_mentions_of, scan_sides, unmatched_sides)
from messages import messages_dir, read_messages  # noqa: E402
from notices import MAX_ITEMS, config_error_notice, edit_notice, read_notice_text, stop_reason  # noqa: E402
from patterns import expand, match, pattern_problems  # noqa: E402
from relations import ConfigError, parse_config  # noqa: E402
from render import replace_tables  # noqa: E402
from session import HookInput, State, parse_hook_input, parse_state  # noqa: E402


def write(root: Path, name: str, text: str = "x\n") -> Path:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def relation(source: str, target: str, kind: str = "doc-doc", why: str = "because") -> dict[str, object]:
    return {"from": source, "to": target, "kind": kind, "why": why}


def config_data(*relations: dict[str, object], **extra: object) -> dict[str, object]:
    data: dict[str, object] = {"version": 1, "pair_tags": ["ko"], "scan": ["*.md", "docs/**"],
                               "relations": list(relations)}
    data.update(extra)
    return data


class PatternTest(unittest.TestCase):
    def test_placeholder_binds_and_fills_the_other_side(self) -> None:
        bindings = match("skills/{skill}/SKILL.md", "skills/a/SKILL.md")
        assert bindings is not None
        self.assertEqual(bindings, {"skill": "a"})
        self.assertEqual(expand("skills/{skill}/agent-reference/", bindings), "skills/a/agent-reference/**")

    def test_unbound_placeholder_becomes_one_segment_glob(self) -> None:
        self.assertEqual(expand("skills/{skill}/scripts/validate.py", {}), "skills/*/scripts/validate.py")

    def test_single_star_stays_in_one_segment_and_double_star_crosses(self) -> None:
        self.assertIsNotNone(match("t/*.tmpl", "t/a.tmpl"))
        self.assertIsNone(match("t/*.tmpl", "t/x/a.tmpl"))
        self.assertIsNotNone(match("t/**", "t/x/a.tmpl"))
        self.assertIsNotNone(match("docs/**/a.md", "docs/a.md"))

    def test_directory_pattern_covers_files_below(self) -> None:
        self.assertIsNotNone(match("skills/agents-md/", "skills/agents-md/scripts/validate.py"))

    def test_problems(self) -> None:
        self.assertEqual(pattern_problems("docs/a.md"), [])
        self.assertTrue(pattern_problems("/abs/a.md"))
        self.assertTrue(pattern_problems("../a.md"))
        self.assertTrue(pattern_problems("a/{Bad}/b"))
        self.assertTrue(pattern_problems("a/{x/b"))


class PairTest(unittest.TestCase):
    def test_every_member_names_the_other_two(self) -> None:
        self.assertEqual(pair_names("AGENTS.md", ("ko",)), ["AGENTS.ko.md", "AGENTS.guide.ko.md"])
        self.assertEqual(pair_names("AGENTS.ko.md", ("ko",)), ["AGENTS.md", "AGENTS.guide.ko.md"])
        self.assertEqual(pair_names("d/X.guide.ko.md", ("ko",)), ["d/X.md", "d/X.ko.md"])

    def test_non_markdown_and_other_suffixes(self) -> None:
        self.assertEqual(pair_names("a.py", ("ko",)), [])
        self.assertEqual(pair_names("AGENTS.ko.copy.md", ("ko",)),
                         ["AGENTS.ko.copy.ko.md", "AGENTS.ko.copy.guide.ko.md"])


class ConfigTest(unittest.TestCase):
    def test_collects_every_problem(self) -> None:
        bad = config_data({"from": "a.md", "to": "/b", "kind": "other", "why": ""}, {"from": "a.md"},
                          extra=1)
        with self.assertRaises(ConfigError) as caught:
            parse_config(Path("."), bad)
        message = str(caught.exception)
        for fragment in ("unknown key 'extra'", "kind must be", "why must", "missing 'to'", "relative"):
            self.assertIn(fragment, message)

    def test_valid(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.py", "doc-code")))
        self.assertEqual(len(config.relations), 1)

    def test_template_passes(self) -> None:
        # 템플릿은 다른 코드가 읽지 않으므로, 형식이 바뀌면 이 테스트만 알아챈다.
        data = json.loads((PLUGIN / "templates" / "relations.template.json").read_text(encoding="utf-8"))
        self.assertTrue(parse_config(Path("."), data).relations)


class LinkTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for name in ("AGENTS.md", "AGENTS.ko.md", "AGENTS.guide.ko.md", "CLAUDE.md",
                     "skills/a/SKILL.md", "skills/a/agent-reference/x.md", "skills/b/SKILL.md"):
            write(self.root, name)
        write(self.root, "docs/notes.md", "see `AGENTS.md` and skills/AGENTS.md\n")
        self.config = parse_config(self.root, config_data(
            relation("CLAUDE.md", "AGENTS.md", why="import"),
            relation("skills/{skill}/SKILL.md", "skills/{skill}/agent-reference/", why="by path")))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_relation_both_ways_and_pairs(self) -> None:
        links = scan_links(self.config, "AGENTS.md")
        self.assertEqual([(l.via, l.files) for l in links],
                         [("relation", ("CLAUDE.md",)), ("pair", ("AGENTS.ko.md",)),
                          ("pair", ("AGENTS.guide.ko.md",))])

    def test_placeholder_keeps_the_same_skill(self) -> None:
        links = scan_links(self.config, "skills/a/SKILL.md")
        self.assertEqual(links[0].files, ("skills/a/agent-reference/x.md",))
        self.assertEqual(scan_links(self.config, "skills/b/SKILL.md"), [])

    def test_mentions_need_a_path_boundary(self) -> None:
        self.assertEqual(scan_mentions(self.config, "AGENTS.md", skip=set()), ["docs/notes.md"])
        self.assertEqual(scan_mentions(self.config, "SKILL.md", skip=set()), [])

    def test_mentions_of_several_paths_in_one_pass(self) -> None:
        found = scan_mentions_of(self.config, {"AGENTS.md": set(), "SKILL.md": set(), "CLAUDE.md": {"docs/notes.md"}})
        self.assertEqual(found, {"AGENTS.md": ["docs/notes.md"], "SKILL.md": [], "CLAUDE.md": []})

    def test_mention_followed_by_a_korean_particle(self) -> None:
        write(self.root, "docs/ko.md", "설치 방법은 AGENTS.md가 정한다. AGENTS.mdx는 다른 파일이다.\n")
        self.assertIn("docs/ko.md", scan_mentions(self.config, "AGENTS.md", skip=set()))
        write(self.root, "docs/ko.md", "AGENTS.mdx는 다른 파일이다.\n")
        self.assertNotIn("docs/ko.md", scan_mentions(self.config, "AGENTS.md", skip=set()))

    def test_ignored_files_drop_out_of_every_list(self) -> None:
        write(self.root, "skills/a/agent-reference/__pycache__/x.cpython-314.pyc")
        config = parse_config(self.root, config_data(
            relation("skills/{skill}/SKILL.md", "skills/{skill}/agent-reference/", why="by path"),
            ignore=["**/__pycache__/**"]))
        self.assertEqual(scan_links(config, "skills/a/SKILL.md")[0].files, ("skills/a/agent-reference/x.md",))
        self.assertEqual(scan_links(config, "skills/a/agent-reference/__pycache__/x.cpython-314.pyc"), [])

    def test_unmatched_sides_are_the_ones_pointing_at_no_file(self) -> None:
        config = parse_config(self.root, config_data(
            relation("CLAUDE.md", "AGENTS.md"),
            relation("CLAUDE.md", "gone.md"),
            relation("skills/{skill}/SKILL.md", "skills/{skill}/missing/")))
        found = unmatched_sides(config, scan_sides(config))
        self.assertEqual(found, [Unmatched(1, "to", "gone.md"),
                                 Unmatched(2, "to", "skills/{skill}/missing/")])

    def test_pending_keeps_only_untouched_partners(self) -> None:
        changed = {"AGENTS.ko.md", "AGENTS.md"}
        links = {name: scan_links(self.config, name) for name in changed}
        pending = pending_links(changed, links)
        self.assertEqual([p.changed for p in pending], ["AGENTS.ko.md", "AGENTS.md"])
        self.assertEqual([l.files for l in pending[0].links], [("AGENTS.guide.ko.md",)])


class SessionTest(unittest.TestCase):
    def test_hook_input_takes_the_values_it_uses(self) -> None:
        parsed = parse_hook_input({"session_id": "s1", "cwd": "/p", "stop_hook_active": True, "tool_use_id": "t1",
                                   "tool_input": {"file_path": "/p/a.md"}, "tool_response": {"type": "create"},
                                   "other": 1})
        self.assertEqual(parsed, HookInput(session_id="s1", cwd="/p", stop_hook_active=True, tool_use_id="t1",
                                           edited_file="/p/a.md", created=True))
        notebook = parse_hook_input({"tool_input": {"notebook_path": "/p/n.ipynb"}})
        self.assertEqual(notebook.edited_file, "/p/n.ipynb")

    def test_absent_and_null_values_are_defaults(self) -> None:
        self.assertEqual(parse_hook_input({}), HookInput())
        self.assertEqual(parse_hook_input({"scratchpad_dir": None, "stop_hook_active": None,
                                           "tool_input": None}), HookInput())

    def test_hook_input_of_another_shape_is_refused(self) -> None:
        shapes: list[object] = [[], {"cwd": 1}, {"stop_hook_active": "yes"}, {"tool_input": []},
                                {"tool_input": {"file_path": 3}}]
        for data in shapes:
            with self.assertRaises(ValueError):
                parse_hook_input(data)

    def test_state_file_of_another_shape_is_not_read(self) -> None:
        self.assertEqual(parse_state({"warned": ["m"], "judged": ["n"], "passed": ["p"], "blocked": True}),
                         State(("m",), ("n",), ("p",), True))
        # 예전 형식의 상태 파일(started_at, edited, notified)도 쓰는 키만 읽는다.
        self.assertEqual(parse_state({"started_at": 5, "edited": ["/b"], "notified": ["/a"], "warned": ["m"]}),
                         State(("m",)))
        shapes: list[object] = [[], {"warned": "m"}, {"judged": [1]}, {"passed": "p"}, {"blocked": "yes"}]
        for data in shapes:
            self.assertIsNone(parse_state(data))


class CallsTest(unittest.TestCase):
    def test_own_records_since_the_last_pass_and_other_sessions_edits(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ledger = Path(tmp) / "ledger"
            record_call_start(ledger, "s1", "t0", 1.0)   # 이미 판단한 명령: 보지 않는다
            record_call_end(ledger, "s1", "t0", 2.0)
            record_call_start(ledger, "s1", "t1", 10.0)
            record_call_end(ledger, "s1", "t1", 12.0)
            record_call_start(ledger, "s1", "t2", 20.0)  # 끝이 없는 호출: 치지 않는다
            record_call_end(ledger, "s1", "t3", 30.0)    # 시작이 없는 호출: 치지 않는다
            record_call_start(ledger, "s1", "", 40.0)    # tool_use_id가 없으면 남기지 않는다
            record_edit(ledger, "s1", "e0", Edit("/p/old.md", 1.0, 2.0))  # 이미 판단한 edit
            record_edit(ledger, "s1", "late", Edit("/p/late.md", 1.0, 0.5))  # 시각은 이르지만 판단하지 않은 edit
            record_edit(ledger, "s1", "e1", Edit("/p/a.md", 5.0, 11.0))
            record_edit(ledger, "s1", "", Edit("/p/b.md", None, 13.0))
            record_edit(ledger, "s2", "e2", Edit("/p/c.md", 15.0, 15.5))
            record_edit(ledger, "s2", "e3", Edit("/p/d.md", None, 16.0))  # 수정 시각이 없으면 가릴 수 없다
            record_call_start(ledger, "s2", "t4", 10.0)                    # 다른 세션의 명령은 쓰지 않는다
            record_call_end(ledger, "s2", "t4", 12.0)
            record_shell_changes(ledger, "s1", "t1", [Edit("/p/e.md", 7.0, 12.0)])
            record_shell_changes(ledger, "s2", "t4", [Edit("/p/f.md", 8.0, 12.0)])  # 추정이라 다른 세션은 쓰지 않는다
            judged = frozenset({"s1.t0.start.json", "s1.t0.end.json", "s1.e0.edit.json"})
            found = read_ledger(ledger, "s1", judged)
            self.assertEqual(found.spans, (Span(10.0, 12.0),))
            self.assertEqual(sorted(edit.path for edit in found.edits), ["/p/a.md", "/p/b.md", "/p/e.md", "/p/late.md"])
            self.assertEqual(found.others, frozenset({("/p/c.md", 15.0)}))
            self.assertIn("s1.t1.start.json", found.used)
            self.assertNotIn("s1.t2.start.json", found.used)  # 짝이 없는 내역은 다음 판단을 위해 남긴다
            self.assertTrue(judged <= found.present)
            self.assertEqual(read_ledger(Path(tmp) / "missing", "s1", frozenset()).present, frozenset())

    def test_a_record_removed_while_reading_is_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ledger = Path(tmp)
            record_call_start(ledger, "s1", "t1", 1.0)
            # 목록에는 있지만 읽을 때는 없는 파일: 다른 세션의 Stop 훅이 그사이 지운 경우와 같다
            (ledger / "s2.gone.edit.json").symlink_to(ledger / "nowhere.json")
            found = read_ledger(ledger, "s1", frozenset())
            self.assertEqual(found.others, frozenset())
            self.assertEqual(found.present, frozenset({"s1.t1.start.json"}))

    def test_shell_changes_use_the_later_time_and_leave_out_other_sessions(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, mtime in (("a.md", 100.0), ("c.md", 200.0)):
                write(root, name)
                os.utime(root / name, (mtime, mtime))  # 수정 시각은 옛 값이어도 상태 변경 시각은 지금이 된다
            now = time.time()
            found = scan_shell_changes(root, ["a.md", "c.md", "missing.md"], [Span(now - 60, now + 60)])
            self.assertEqual(found, [Change("a.md", 100.0), Change("c.md", 200.0)])
            self.assertEqual(scan_shell_changes(root, ["a.md"], [Span(0.0, 1.0)]), [])
            others = frozenset({(str(root / "c.md"), 200.0)})
            self.assertEqual(without_other_sessions(root, found, others), [Change("a.md", 100.0)])

    def test_pruning_removes_only_old_records(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ledger = Path(tmp)
            record_call_start(ledger, "s1", "old", 1.0)
            record_call_start(ledger, "s1", "new", 2.0)
            os.utime(ledger / "s1.old.start.json", (1000.0, 1000.0))
            prune_ledger(ledger, before=time.time() - 60)
            self.assertEqual([p.name for p in ledger.glob("*.json")], ["s1.new.start.json"])

    def test_a_record_of_another_shape_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            shapes = (("s1.t1.start.json", '{"at": "x"}'), ("s1.t1.other.json", "{}"), ("s1.t1.edit.json", "[]"),
                      ("s1.t1.shell.json", '{"files": {}}'),
                      ("s2.t1.edit.json", '{"path": 1, "mtime": null, "at": 1}'), ("loose.json", "{}"))
            for name, text in shapes:
                ledger = Path(tmp) / name
                write(ledger, name, text)
                with self.assertRaises(ValueError):
                    read_ledger(ledger, "s1", frozenset())


class MessagesTest(unittest.TestCase):
    def test_every_problem_in_a_messages_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = write(Path(tmp), "m.json", json.dumps({"$comment": "c", "a": "x", "b": 1, "extra": "y"}))
            with self.assertRaises(ValueError) as caught:
                read_messages(path, ("a", "b", "c"))
            for fragment in ("unknown key 'extra'", "'b' must be a string", "missing 'c'"):
                self.assertIn(fragment, str(caught.exception))
            ok = write(Path(tmp), "ok.json", json.dumps({"$comment": "c", "a": "x"}))
            self.assertEqual(read_messages(ok, ("a",)), {"a": "x"})

    def test_every_notice_fills_its_placeholders(self) -> None:
        # 문구의 {이름}이 코드가 넘기는 값과 어긋나면 str.format이 KeyError를 낸다. 상한을 넘는 목록까지 넣어 모든 문구를 한 번씩 써 본다.
        text = read_notice_text(messages_dir())
        many = MAX_ITEMS + 1
        links = [Link(f"`f{i}.md`", (f"f{i}.md",), "why", "relation") for i in range(many)]
        edit = edit_notice(text, "a.md", links, [f"m{i}.md" for i in range(many)])
        self.assertIsNotNone(edit)
        reason = stop_reason(text, [("/r", Pending("c.md", tuple(links)))] * many,
                             [("/r/docs/relations.json", Unmatched(0, "to", "gone.md"))] * many)
        self.assertIn("relations[0].to `gone.md` in `/r/docs/relations.json`", reason)
        self.assertIn("/r/docs/relations.json is invalid", config_error_notice(text, "/r/docs/relations.json", "x"))


class CliTest(unittest.TestCase):
    """명령줄 도구를 실제 프로세스로 실행해, 문구 파일(messages/cli.json)의 문구를 쓰는 코드를 거치게 한다."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for name in ("AGENTS.md", "CLAUDE.md"):
            write(self.root, name)
        write(self.root, "docs/notes.md", "see AGENTS.md\n")
        write(self.root, "docs/REFERENCES.md", "<!-- relations:doc-doc -->\n<!-- /relations:doc-doc -->\n")
        write(self.root, "docs/relations.json", json.dumps(config_data(
            relation("CLAUDE.md", "AGENTS.md", why="import"), relation("CLAUDE.md", "gone/*.md"))))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def cli(self, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run([sys.executable, str(PLUGIN / "bin" / "relations-check"), *args], cwd=self.root,
                              capture_output=True, text=True)

    def test_commands_print_their_lines(self) -> None:
        self.assertIn("check that every relation", self.cli("--help").stdout)
        links = self.cli("links", "AGENTS.md")
        self.assertIn("  relation: `CLAUDE.md` — import\n      CLAUDE.md\n  names it: docs/notes.md", links.stdout)
        audit = self.cli("audit")
        self.assertEqual(audit.returncode, 1)
        self.assertIn("relations[1].to `gone/*.md` matches no file", audit.stdout)
        self.assertIn("2 relations, 1 problems", audit.stdout)
        self.assertIn("REFERENCES.md: updated", self.cli("render", "--write").stdout)
        self.assertIn("REFERENCES.md: already up to date", self.cli("render", "--write").stdout)

    def test_errors_go_to_stderr(self) -> None:
        write(self.root, "docs/relations.json", "{}")
        invalid = self.cli("audit")
        self.assertEqual(invalid.returncode, 2)
        self.assertIn("invalid relations file:", invalid.stderr)
        outside = tempfile.TemporaryDirectory()
        self.addCleanup(outside.cleanup)
        self.assertIn("no docs/relations.json in this directory or any parent",
                      self.cli("audit", outside.name).stderr)


class RenderTest(unittest.TestCase):
    def test_tables_go_between_markers_and_missing_kinds_are_reported(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.md"),
                                                     relation("c.py", "d.py", "code-code")))
        text = "intro\n<!-- relations:doc-doc -->\nold\n<!-- /relations:doc-doc -->\nend\n"
        new_text, missing = replace_tables(text, config)
        self.assertIn("| `a.md` | `b.md` | because |", new_text)
        self.assertNotIn("old", new_text)
        self.assertTrue(new_text.startswith("intro\n") and new_text.endswith("end\n"))
        self.assertEqual(missing, ["code-code"])

    def test_empty_markers_are_filled_and_render_is_stable(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.md")))
        text = "<!-- relations:doc-doc -->\n<!-- /relations:doc-doc -->\n"
        once, missing = replace_tables(text, config)
        self.assertIn("| `a.md` | `b.md` | because |\n<!-- /relations:doc-doc -->", once)
        self.assertEqual(missing, [])
        self.assertEqual(replace_tables(once, config)[0], once)


class HookTest(unittest.TestCase):
    """훅 진입점을 실제 프로세스로 실행한다. 표준 입력으로는 Claude Code가 넘기는 것과 같은 모양의 훅 JSON을 준다."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        self.root = base / "project"
        self.scratch = base / "scratch"
        for name in ("AGENTS.md", "AGENTS.ko.md", "CLAUDE.md"):
            write(self.root, name)
        write(self.root, "docs/relations.json",
              json.dumps(config_data(relation("CLAUDE.md", "AGENTS.md", why="import"))))
        # 호출 내역은 임시 디렉터리 아래에 생기므로, 테스트용 임시 디렉터리를 주어 실제 호출 내역을 건드리지 않는다.
        temp = base / "tmp"
        temp.mkdir()
        self.env = dict(os.environ, CLAUDE_PROJECT_DIR=str(self.root),
                        CLAUDE_CONFIG_DIR=str(base / "no-config"), TMPDIR=str(temp))
        self.ledger = temp / "relations-check" / getpass.getuser() / "ledger"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def hook(self, script: str, payload: dict[str, object]) -> str:
        payload = {"session_id": "s1", "scratchpad_dir": str(self.scratch), "cwd": str(self.root), **payload}
        done = subprocess.run([sys.executable, str(HOOKS / script)], input=json.dumps(payload),
                              capture_output=True, text=True, env=self.env, check=True)
        self.assertEqual(done.stderr, "")
        return done.stdout

    def command(self, tool_use_id: str, change: Callable[[], object], end_event: str = "PostToolUse") -> str:
        """Bash 호출 하나를 흉내 낸다: 시작 훅, 그동안의 파일 변경, 끝 훅. 끝 훅의 출력을 돌려준다."""
        self.hook("call_start.py", {"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_use_id": tool_use_id})
        time.sleep(0.02)
        change()
        return self.hook("call_end.py", {"hook_event_name": end_event, "tool_name": "Bash",
                                         "tool_use_id": tool_use_id})

    def stop(self, active: bool = False) -> str:
        return self.hook("stop.py", {"hook_event_name": "Stop", "stop_hook_active": active})

    def test_edit_notice_then_one_stop_block(self) -> None:
        path = write(self.root, "AGENTS.ko.md", "changed\n")
        out = self.hook("post_edit.py", {"hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_use_id": "e1",
                                         "tool_input": {"file_path": str(path)}})
        context = json.loads(out)["hookSpecificOutput"]["additionalContext"]
        self.assertIn("`AGENTS.md`", context)
        self.assertEqual(self.hook("post_edit.py", {"tool_name": "Edit", "tool_use_id": "e2",
                                                    "tool_input": {"file_path": str(path)}}), "")
        block = json.loads(self.stop())
        self.assertEqual(block["decision"], "block")
        self.assertIn("AGENTS.ko.md", block["reason"])
        self.assertEqual(self.stop(active=True), "")
        self.assertEqual(self.stop(), "")

    def test_a_change_during_a_command_counts(self) -> None:
        for end_event in ("PostToolUse", "PostToolUseFailure"):
            with self.subTest(end_event=end_event):
                self.command(f"b-{end_event}", lambda: write(self.root, "CLAUDE.md", f"{end_event}\n"), end_event)
                block = json.loads(self.stop())
                self.assertIn("`CLAUDE.md`", block["reason"])
                self.assertIn("import", block["reason"])
                self.assertEqual(self.stop(), "")

    def test_a_shell_command_gives_the_notice_right_after_it_ends(self) -> None:
        write(self.root, "docs/notes.md", "see CLAUDE.md\n")
        out = self.command("b1", lambda: write(self.root, "CLAUDE.md", "by a script\n"), "PostToolUseFailure")
        output = json.loads(out)["hookSpecificOutput"]
        self.assertEqual(output["hookEventName"], "PostToolUseFailure")
        notice = output["additionalContext"]
        self.assertIn("- `CLAUDE.md`\n  - `AGENTS.md`: import", notice)
        self.assertIn("Files that name this path: `docs/notes.md`", notice)
        self.assertEqual(self.command("b2", lambda: write(self.root, "CLAUDE.md", "again\n")), "")  # 한 번만
        self.assertEqual(self.command("b3", lambda: None), "")  # 아무것도 바꾸지 않은 명령

    def test_a_new_file_asks_for_a_relation_once(self) -> None:
        def wrote(path: Path, kind: str, call: str) -> str:
            return self.hook("post_edit.py", {"tool_name": "Write", "tool_use_id": call,
                                              "tool_input": {"file_path": str(path)}, "tool_response": {"type": kind}})
        new = write(self.root, "docs/new.md")
        context = json.loads(wrote(new, "create", "w1"))["hookSpecificOutput"]["additionalContext"]
        self.assertIn("new files: `docs/new.md`", context)
        self.assertEqual(wrote(new, "update", "w2"), "")
        self.assertEqual(wrote(write(self.root, "docs/old.md"), "update", "w3"), "")
        self.assertEqual(wrote(write(self.root, "build/out.txt"), "create", "w4"), "")  # scan 범위 밖

    def test_a_shell_command_names_the_files_it_created(self) -> None:
        write(self.root, "docs/old.md")

        def create_and_replace() -> None:
            write(self.root, "docs/new.md")
            os.replace(write(self.root, "docs/old.tmp", "replaced\n"), self.root / "docs/old.md")  # sed -i처럼 바꿔 쓴다
        context = json.loads(self.command("b1", create_and_replace))["hookSpecificOutput"]["additionalContext"]
        self.assertIn("new files: `docs/new.md`.", context)
        self.assertEqual(list((self.scratch / "relations-check-names").iterdir()), [])  # 목록은 읽은 뒤 지운다
        self.assertEqual(self.command("b2", lambda: write(self.root, "docs/new.md", "again\n")), "")

    def test_a_shell_change_overwritten_later_still_counts(self) -> None:
        # 명령이 끝난 직후 호출 내역에 경로로 남으므로, 응답을 마치기 전에 다른 세션이나 사람이 다시 고쳐도 놓치지 않는다
        self.command("b1", lambda: write(self.root, "CLAUDE.md", "by a script\n"))
        time.sleep(0.02)
        write(self.root, "CLAUDE.md", "then edited by a person\n")
        self.assertIn("`CLAUDE.md`", json.loads(self.stop())["reason"])

    def test_the_working_directory_counts_when_it_differs_from_the_project(self) -> None:
        elsewhere = Path(self.tmp.name) / "elsewhere"
        elsewhere.mkdir()
        self.env["CLAUDE_PROJECT_DIR"] = str(elsewhere)  # cwd는 self.root 그대로
        out = self.command("b1", lambda: write(self.root, "CLAUDE.md", "by a script\n"))
        self.assertIn("`CLAUDE.md`", out)

    def test_a_copy_that_keeps_the_old_modification_time_counts(self) -> None:
        source = write(self.root, "docs/source.md", "copied in\n")
        os.utime(source, (1000.0, 1000.0))
        self.command("b1", lambda: shutil.copy2(source, self.root / "CLAUDE.md"))
        self.assertEqual((self.root / "CLAUDE.md").stat().st_mtime, 1000.0)
        self.assertIn("`CLAUDE.md`", json.loads(self.stop())["reason"])

    def test_a_change_outside_a_finished_command_does_not_count(self) -> None:
        # 사람이나 다른 세션이 도구 호출 밖에서 고친 파일, 끝이 기록되지 않은 호출 동안 바뀐 파일
        write(self.root, "CLAUDE.md", "edited by a person\n")
        self.hook("call_start.py", {"tool_name": "Bash", "tool_use_id": "open"})
        time.sleep(0.02)
        write(self.root, "AGENTS.md", "changed while the call never ended\n")
        self.assertEqual(self.stop(), "")

    def test_judging_starts_after_the_last_pass(self) -> None:
        # 앞선 응답에서 함께 바뀐 상대는 이번 응답의 변경을 덮지 못한다.
        names = ("CLAUDE.md", "AGENTS.md", "AGENTS.ko.md")
        self.command("b1", lambda: [write(self.root, name, "1\n") for name in names])
        self.assertEqual(self.stop(), "")
        self.command("b2", lambda: write(self.root, "AGENTS.md", "2\n"))
        block = json.loads(self.stop())
        self.assertIn("- `AGENTS.md`", block["reason"])
        self.assertIn("`CLAUDE.md`: import", block["reason"])

    def test_work_after_a_block_is_judged_with_it(self) -> None:
        self.command("b1", lambda: write(self.root, "CLAUDE.md", "1\n"))
        self.assertEqual(json.loads(self.stop())["decision"], "block")
        self.command("b2", lambda: [write(self.root, name, "follows\n") for name in ("AGENTS.md", "AGENTS.ko.md")])
        self.assertEqual(self.stop(active=True), "")
        self.assertEqual(self.stop(), "")

    def test_work_after_another_hooks_block_is_judged_in_the_same_response(self) -> None:
        self.assertEqual(self.stop(), "")  # 이 훅은 통과시켰지만 다른 Stop 훅이 막았다
        self.command("b1", lambda: write(self.root, "CLAUDE.md", "1\n"))
        self.assertIn("`CLAUDE.md`", json.loads(self.stop(active=True))["reason"])
        self.command("b2", lambda: write(self.root, "CLAUDE.md", "2\n"))
        self.assertEqual(self.stop(active=True), "")  # 이 훅이 이미 막은 응답
        self.assertIn("`CLAUDE.md`", json.loads(self.stop())["reason"])  # 다음 응답

    def test_a_side_changed_before_another_hooks_block_still_counts(self) -> None:
        names = ("CLAUDE.md", "AGENTS.md", "AGENTS.ko.md")
        self.command("b1", lambda: [write(self.root, name, "1\n") for name in names])
        self.assertEqual(self.stop(), "")
        self.command("b2", lambda: write(self.root, "CLAUDE.md", "2\n"))
        self.assertEqual(self.stop(active=True), "")  # 상대는 같은 응답에서 이미 바뀌었다
        self.command("b3", lambda: write(self.root, "CLAUDE.md", "3\n"))
        self.assertIn("`AGENTS.md`: import", json.loads(self.stop())["reason"])  # 다음 응답에서는 치지 않는다

    def test_a_version_another_session_made_does_not_count(self) -> None:
        # 이 세션의 명령이 실행되는 동안 다른 세션이 Edit로 고친 파일
        def other_session_edits() -> None:
            path = write(self.root, "CLAUDE.md", "edited by another session\n")
            self.hook("post_edit.py", {"session_id": "s2", "scratchpad_dir": str(self.scratch.with_name("scratch2")),
                                       "tool_name": "Edit", "tool_use_id": "o1",
                                       "tool_input": {"file_path": str(path)}})
        self.command("b1", other_session_edits)
        self.assertEqual(self.stop(), "")

    def test_parallel_edit_hooks_keep_every_notice_mark(self) -> None:
        names = [f"n{i}.md" for i in range(20)]
        paths = [write(self.root, name) for name in names]

        def edit(index: int) -> str:
            return self.hook("post_edit.py", {"tool_name": "Edit", "tool_use_id": f"p{index}",
                                              "tool_input": {"file_path": str(paths[index])}})
        with ThreadPoolExecutor(max_workers=20) as pool:
            list(pool.map(edit, range(len(paths))))
        self.assertEqual(len(list((self.scratch / "relations-check-notified").iterdir())), 20)

    def test_parallel_edit_hooks_of_one_file_give_one_notice(self) -> None:
        path = write(self.root, "AGENTS.ko.md", "changed\n")

        def edit(index: int) -> str:
            return self.hook("post_edit.py", {"tool_name": "Edit", "tool_use_id": f"q{index}",
                                              "tool_input": {"file_path": str(path)}})
        with ThreadPoolExecutor(max_workers=5) as pool:
            outputs = list(pool.map(edit, range(5)))
        self.assertEqual(sum(1 for out in outputs if out), 1)

    def test_a_record_that_appears_after_a_pass_is_still_judged(self) -> None:
        # 하위 에이전트의 훅이 내역의 시각을 정한 뒤, Stop 훅이 통과시킨 다음에야 내역 파일을 내놓은 경우.
        # 시작 시각은 통과보다 이르다.
        started = time.time()
        time.sleep(0.02)
        self.assertEqual(self.stop(), "")
        write(self.root, "CLAUDE.md", "changed by a late command\n")
        self.ledger.mkdir(parents=True, exist_ok=True)
        write(self.ledger, "s1.late.start.json", json.dumps({"at": started}))
        write(self.ledger, "s1.late.end.json", json.dumps({"at": time.time() + 1}))
        block = json.loads(self.stop())
        self.assertIn("`CLAUDE.md`", block["reason"])

    def test_old_records_are_pruned(self) -> None:
        self.hook("call_start.py", {"tool_name": "Bash", "tool_use_id": "old"})
        record = self.ledger / "s1.old.start.json"
        os.utime(record, (1000.0, 1000.0))
        self.assertEqual(self.stop(), "")
        self.assertFalse(record.exists())

    def test_rewritten_bytecode_does_not_block(self) -> None:
        # 훅이나 시험이 Python을 돌리면 __pycache__가 다시 쓰인다. ignore에 맞으므로 바뀐 파일이 아니다.
        write(self.root, "docs/spec.md")
        write(self.root, "scripts/tool.py")
        write(self.root, "docs/relations.json", json.dumps(config_data(
            relation("docs/spec.md", "scripts/", "doc-code", why="spec"), ignore=["**/__pycache__/**"])))
        self.command("b1", lambda: write(self.root, "scripts/__pycache__/tool.cpython-314.pyc", "bytecode\n"))
        self.assertEqual(self.stop(), "")

    def test_a_deleted_side_is_reported_once(self) -> None:
        (self.root / "AGENTS.md").unlink()
        block = json.loads(self.stop())
        self.assertEqual(block["decision"], "block")
        self.assertIn("relations[0].to `AGENTS.md`", block["reason"])
        self.assertEqual(self.stop(), "")

    def test_nothing_without_a_relations_file(self) -> None:
        outside = Path(self.tmp.name) / "elsewhere.md"
        outside.write_text("x\n", encoding="utf-8")
        self.assertEqual(self.hook("post_edit.py", {"tool_name": "Write", "tool_input": {"file_path": str(outside)}}), "")


if __name__ == "__main__":
    unittest.main()
