"""relations-check 스크립트의 테스트. 표준 라이브러리 unittest로 돌린다(저장소 루트 docs/development.ko.md '검사').

실행: plugins/relations-check에서 `python3 -m unittest discover -s tests`
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

PLUGIN = Path(__file__).resolve().parent.parent
SCRIPTS = PLUGIN / "scripts"
sys.path.insert(0, str(SCRIPTS))

from messages import messages_dir, read_messages  # noqa: E402
from notices import MAX_ITEMS, config_error_notice, edit_notice, read_notice_text, stop_reason  # noqa: E402
from relations import (ConfigError, Link, Pending, Unmatched, expand, match, pair_names,  # noqa: E402
                       parse_config, pattern_problems, pending_links, scan_links, scan_mentions,
                       scan_sides, unmatched_sides)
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
        parsed = parse_hook_input({"session_id": "s1", "cwd": "/p", "stop_hook_active": True,
                                   "tool_input": {"file_path": "/p/a.md"}, "other": 1})
        self.assertEqual(parsed, HookInput("s1", "/p", "", True, "/p/a.md"))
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
        self.assertEqual(parse_state({"started_at": 5, "edited": ["/a"]}), State(5.0, ("/a",)))
        for data in ({}, {"started_at": "5"}, {"started_at": True}, {"started_at": 5, "warned": [1]}):
            self.assertIsNone(parse_state(data))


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
        # 문구의 {이름}이 코드가 넘기는 값과 어긋나면 str.format이 KeyError를 낸다. 상한을 넘는 목록까지 모두 지나게 한다.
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
    """명령줄 도구를 실제 프로세스로 돌린다. 문구 파일(messages/cli.json)의 문구가 쓰이는 길을 지나게 한다."""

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
    """훅 진입점을 실제 프로세스로 돌린다. 표준 입력은 Claude Code가 넘기는 훅 JSON을 흉내 낸다."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        self.root = base / "project"
        self.scratch = base / "scratch"
        for name in ("AGENTS.md", "AGENTS.ko.md", "CLAUDE.md"):
            write(self.root, name)
        write(self.root, "docs/relations.json",
              json.dumps(config_data(relation("CLAUDE.md", "AGENTS.md", why="import"))))
        self.env = dict(os.environ, CLAUDE_PROJECT_DIR=str(self.root),
                        CLAUDE_CONFIG_DIR=str(base / "no-config"))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def hook(self, script: str, payload: dict[str, object]) -> str:
        payload = {"session_id": "s1", "scratchpad_dir": str(self.scratch), "cwd": str(self.root), **payload}
        done = subprocess.run([sys.executable, str(SCRIPTS / script)], input=json.dumps(payload),
                              capture_output=True, text=True, env=self.env, check=True)
        self.assertEqual(done.stderr, "")
        return done.stdout

    def test_edit_notice_then_one_stop_block(self) -> None:
        self.hook("session_start.py", {"hook_event_name": "SessionStart"})
        time.sleep(0.05)
        path = write(self.root, "AGENTS.ko.md", "changed\n")
        out = self.hook("post_edit.py", {"hook_event_name": "PostToolUse", "tool_name": "Edit",
                                         "tool_input": {"file_path": str(path)}})
        context = json.loads(out)["hookSpecificOutput"]["additionalContext"]
        self.assertIn("`AGENTS.md`", context)
        self.assertEqual(self.hook("post_edit.py", {"tool_name": "Edit", "tool_input": {"file_path": str(path)}}), "")
        block = json.loads(self.hook("stop.py", {"hook_event_name": "Stop", "stop_hook_active": False}))
        self.assertEqual(block["decision"], "block")
        self.assertIn("AGENTS.ko.md", block["reason"])
        self.assertEqual(self.hook("stop.py", {"stop_hook_active": True}), "")
        self.assertEqual(self.hook("stop.py", {"stop_hook_active": False}), "")

    def test_change_outside_claude_is_seen_by_mtime(self) -> None:
        self.hook("session_start.py", {})
        time.sleep(0.05)
        write(self.root, "CLAUDE.md", "edited by a person\n")
        block = json.loads(self.hook("stop.py", {"stop_hook_active": False}))
        self.assertIn("`CLAUDE.md`", block["reason"])
        self.assertIn("import", block["reason"])

    def test_rewritten_bytecode_does_not_block(self) -> None:
        # 훅이나 시험이 Python을 돌리면 __pycache__가 다시 쓰인다. ignore에 맞으므로 바뀐 파일이 아니다.
        write(self.root, "docs/spec.md")
        write(self.root, "scripts/tool.py")
        write(self.root, "docs/relations.json", json.dumps(config_data(
            relation("docs/spec.md", "scripts/", "doc-code", why="spec"), ignore=["**/__pycache__/**"])))
        self.hook("session_start.py", {})
        time.sleep(0.05)
        write(self.root, "scripts/__pycache__/tool.cpython-314.pyc", "bytecode\n")
        self.assertEqual(self.hook("stop.py", {"stop_hook_active": False}), "")

    def test_a_deleted_side_is_reported_once(self) -> None:
        self.hook("session_start.py", {})
        (self.root / "AGENTS.md").unlink()
        block = json.loads(self.hook("stop.py", {"stop_hook_active": False}))
        self.assertEqual(block["decision"], "block")
        self.assertIn("relations[0].to `AGENTS.md`", block["reason"])
        self.assertEqual(self.hook("stop.py", {"stop_hook_active": False}), "")

    def test_nothing_without_a_relations_file(self) -> None:
        outside = Path(self.tmp.name) / "elsewhere.md"
        outside.write_text("x\n", encoding="utf-8")
        self.assertEqual(self.hook("post_edit.py", {"tool_name": "Write", "tool_input": {"file_path": str(outside)}}), "")


if __name__ == "__main__":
    unittest.main()
