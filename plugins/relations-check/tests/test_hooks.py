"""hooks/에 있는 훅 진입점의 테스트."""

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
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Callable

from support import PLUGIN, config_data, relation, write


class HookCase(unittest.TestCase):
    """훅 진입점을 실제 프로세스로 실행한다. 표준 입력으로는 Claude Code가 넘기는 것과 같은 모양의 훅 JSON을 준다."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name).resolve()
        self.root = base / "project"
        self.scratch = base / "scratch"
        # 호출 내역은 임시 디렉터리 아래에 생기므로, 테스트용 임시 디렉터리를 주어 실제 호출 내역을 건드리지 않는다.
        temp = base / "tmp"
        temp.mkdir()
        self.env = dict(os.environ, CLAUDE_PROJECT_DIR=str(self.root),
                        CLAUDE_CONFIG_DIR=str(base / "no-config"), TMPDIR=str(temp))
        self.ledger = temp / "relations-check" / getpass.getuser() / "ledger"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def hook(self, script: str, payload: dict[str, object], error: str = "") -> str:
        """훅의 표준 출력. error는 표준 오류에 나와야 하는 말이고, 비어 있으면 오류가 없어야 한다."""
        payload = {"session_id": "s1", "scratchpad_dir": str(self.scratch), "cwd": str(self.root), **payload}
        done = subprocess.run([sys.executable, str(PLUGIN / "hooks" / script)], input=json.dumps(payload),
                              capture_output=True, text=True, env=self.env, check=True)
        self.assertIn(error, done.stderr)
        self.assertEqual(bool(done.stderr), bool(error), done.stderr)
        return done.stdout

    def command(self, tool_use_id: str, change: Callable[[], object], end_event: str = "PostToolUse") -> str:
        """Bash 호출 하나를 흉내 낸다: 시작 훅, 그동안의 파일 변경, 끝 훅. 끝 훅의 출력을 돌려준다."""
        self.hook("call_start.py", {"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_use_id": tool_use_id})
        time.sleep(0.02)
        change()
        return self.hook("call_end.py", {"hook_event_name": end_event, "tool_name": "Bash",
                                         "tool_use_id": tool_use_id})

    def edit(self, path: Path) -> str:
        """Edit 호출 하나를 흉내 내고, 고친 직후의 안내를 돌려준다. 호출마다 id가 다르다."""
        out = self.hook("post_edit.py", {"tool_name": "Edit", "tool_use_id": uuid.uuid4().hex,
                                         "tool_input": {"file_path": str(path)}})
        return json.loads(out)["hookSpecificOutput"]["additionalContext"] if out else ""

    def stop(self, active: bool = False) -> str:
        return self.hook("stop.py", {"hook_event_name": "Stop", "stop_hook_active": active})


class HookTest(HookCase):
    def setUp(self) -> None:
        super().setUp()
        for name in ("AGENTS.md", "AGENTS.ko.md", "CLAUDE.md"):
            write(self.root, name)
        write(self.root, "docs/relations.json",
              json.dumps(config_data(relation("AGENTS.md", "CLAUDE.md", why="import", both=True))))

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
        self.assertIn(f"- `CLAUDE.md` (under `{self.root}`)\n  - `AGENTS.md`: import", notice)
        self.assertIn("Files that name this path: `docs/notes.md`", notice)
        self.assertEqual(self.command("b2", lambda: write(self.root, "CLAUDE.md", "again\n")), "")  # 한 번만
        self.assertEqual(self.command("b3", lambda: None), "")  # 아무것도 바꾸지 않은 명령

    def test_a_new_file_asks_for_a_relation_once(self) -> None:
        def wrote(path: Path, kind: str, call: str) -> str:
            return self.hook("post_edit.py", {"tool_name": "Write", "tool_use_id": call,
                                              "tool_input": {"file_path": str(path)}, "tool_response": {"type": kind}})
        new = write(self.root, "docs/new.md")
        context = json.loads(wrote(new, "create", "w1"))["hookSpecificOutput"]["additionalContext"]
        self.assertIn(f"new files: `docs/new.md` (under `{self.root}`).", context)
        self.assertEqual(wrote(new, "update", "w2"), "")
        self.assertEqual(wrote(write(self.root, "docs/old.md"), "update", "w3"), "")
        self.assertEqual(wrote(write(self.root, "build/out.txt"), "create", "w4"), "")  # scan 범위 밖

    def test_a_shell_command_names_the_files_it_created(self) -> None:
        write(self.root, "docs/old.md")

        def create_and_replace() -> None:
            write(self.root, "docs/new.md")
            os.replace(write(self.root, "docs/old.tmp", "replaced\n"), self.root / "docs/old.md")  # sed -i처럼 바꿔 쓴다
        context = json.loads(self.command("b1", create_and_replace))["hookSpecificOutput"]["additionalContext"]
        self.assertIn(f"new files: `docs/new.md` (under `{self.root}`).", context)
        self.assertEqual(list((self.scratch / "relations-check-before").iterdir()), [])  # 시작한 때의 자료는 읽은 뒤 지운다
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

    def test_a_relation_added_after_the_command_counts(self) -> None:
        # 명령이 고칠 때는 어느 관계에도 없던 파일이다. 관계 파일을 고친 시각이 명령보다 늦어도 그 명령까지 본다.
        write(self.root, "app.toml", "a\n")
        self.command("b1", lambda: write(self.root, "app.toml", "b\n"))
        self.edit(write(self.root, "docs/relations.json", json.dumps(config_data(relation("app.toml", "CLAUDE.md", why="added later")))))
        self.assertIn("`CLAUDE.md`: added later", json.loads(self.stop())["reason"])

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
            relation("scripts/", "docs/spec.md", why="spec"), ignore=["**/__pycache__/**"])))
        self.command("b1", lambda: write(self.root, "scripts/__pycache__/tool.cpython-314.pyc", "bytecode\n"))
        self.assertEqual(self.stop(), "")

    def test_a_deleted_side_is_reported_once(self) -> None:
        (self.root / "AGENTS.md").unlink()
        block = json.loads(self.stop())
        self.assertEqual(block["decision"], "block")
        self.assertIn('relations["AGENTS.md"] `AGENTS.md`', block["reason"])
        self.assertEqual(self.stop(), "")

    def test_nothing_without_a_relations_file(self) -> None:
        outside = Path(self.tmp.name) / "elsewhere.md"
        outside.write_text("x\n", encoding="utf-8")
        self.assertEqual(self.hook("post_edit.py", {"tool_name": "Write", "tool_input": {"file_path": str(outside)}}), "")


class BlockedResponseTest(HookCase):
    """이 훅이 막은 응답의 변경을 다음 응답에서 판단할 때."""

    def setUp(self) -> None:
        super().setUp()
        for name in ("rules.md", "checks.md", "left.md", "right.md"):
            write(self.root, name)
        write(self.root, "docs/relations.json", json.dumps(config_data(relation("rules.md", "checks.md", why="rows"),
                                                                       relation("left.md", "right.md", why="same"))))

    def change(self, call: str, *names: str) -> None:
        self.command(call, lambda: [write(self.root, name, f"{call}\n") for name in names])

    def blocked_response(self, call: str, *names: str, then: tuple[str, ...] = ()) -> None:
        """names와 rules.md를 고쳐 checks.md 때문에 한 번 막히고, 이어서 then을 고친 뒤 끝난 응답."""
        self.change(call, "rules.md", *names)
        self.assertIn("`checks.md`: rows", json.loads(self.stop())["reason"])
        if then:
            self.change(f"{call}-then", *then)
        self.assertEqual(self.stop(active=True), "")

    def test_a_partner_changed_in_it_does_not_count_for_the_next_response(self) -> None:
        self.blocked_response("b1", "left.md", then=("right.md",))
        self.change("b2", "left.md")
        reason = json.loads(self.stop())["reason"]
        self.assertIn("`right.md`: same", reason)
        self.assertNotIn("`checks.md`", reason)

    def test_a_response_interrupted_after_the_block_is_kept_apart_too(self) -> None:
        self.change("b1", "rules.md", "left.md", "right.md")
        self.assertIn("`checks.md`: rows", json.loads(self.stop())["reason"])  # 사용자가 여기서 멈춰 둘째 Stop이 없다
        self.change("b2", "left.md")
        self.assertIn("`right.md`: same", json.loads(self.stop())["reason"])

    def test_work_interrupted_after_the_block_counts_for_the_next_response(self) -> None:
        self.change("b1", "rules.md")
        self.assertIn("`checks.md`: rows", json.loads(self.stop())["reason"])
        self.change("b1-then", "right.md")  # 사용자가 여기서 멈춰 둘째 Stop이 없다
        self.change("b2", "left.md")
        self.assertEqual(self.stop(), "")

    def test_blocked_responses_in_a_row_do_not_pile_up(self) -> None:
        self.blocked_response("b1", "left.md", "right.md")
        self.blocked_response("b2")
        self.change("b3", "left.md")
        self.assertIn("`right.md`: same", json.loads(self.stop())["reason"])

    def test_a_blocked_response_is_judged_again_only_once(self) -> None:
        self.blocked_response("b1", "left.md")
        self.blocked_response("b2")
        write(self.root, "left.md", "by hand\n")  # 다시 고쳐진 파일은 다시 알리므로, b1을 또 판단하면 여기서 드러난다
        self.change("b3", "checks.md")
        self.assertEqual(self.stop(), "")

    def test_work_after_the_block_is_judged_when_the_next_response_ends(self) -> None:
        self.blocked_response("b1", then=("left.md",))
        self.change("b2", "checks.md")
        self.assertIn("`right.md`: same", json.loads(self.stop())["reason"])

    def test_a_partner_changed_in_the_next_response_counts_for_it(self) -> None:
        self.blocked_response("b1", then=("left.md",))
        self.change("b2", "right.md")
        self.assertEqual(self.stop(), "")


class MustHookTest(HookCase):
    """rules.md를 고치면 checks.md와 langs/를 꼭 확인하게 하는 필수 관계가 있을 때."""

    def setUp(self) -> None:
        super().setUp()
        for name in ("rules.md", "checks.md", "langs/a.md", "langs/b.md"):
            write(self.root, name)
        write(self.root, "docs/relations.json", json.dumps(config_data(
            relation("rules.md", "checks.md", why="rows", must=True), relation("rules.md", "langs/", why="terms", must=True))))
        self.edit(write(self.root, "rules.md", "changed\n"))

    def tool(self, script: str, tool_input: dict[str, object]) -> str:
        return self.hook(script, {"hook_event_name": "PostToolUse", "tool_use_id": "t9", "tool_input": tool_input})

    def again(self) -> str:
        """훅이 막은 뒤 다시 마치려 할 때의 출력."""
        return self.hook("stop.py", {"stop_hook_active": True})

    def test_it_blocks_even_when_the_partner_changed_too(self) -> None:
        for name in ("checks.md", "langs/a.md"):
            self.edit(write(self.root, name, "changed\n"))
        reason = json.loads(self.stop())["reason"]
        self.assertIn("have to follow the change", reason)
        self.assertIn("  - `checks.md` (has to follow): rows\n  - `langs/**` (has to follow): terms\n", reason)

    def test_an_unopened_partner_blocks_once_more_and_then_passes(self) -> None:
        self.stop()
        self.tool("post_read.py", {"file_path": str(self.root / "checks.md")})
        reason = json.loads(self.again())["reason"]
        self.assertIn("have not been opened", reason)
        self.assertIn("`langs/**`, tied to `rules.md`", reason)
        self.assertNotIn("checks.md", reason)
        self.assertEqual(self.again(), "")

    def test_it_blocks_even_when_old_records_cannot_be_removed(self) -> None:
        stuck = self.ledger / "stuck"
        stuck.mkdir()  # 디렉터리는 파일을 지우는 방법으로 지워지지 않는다
        os.utime(stuck, (0, 0))
        out = self.hook("stop.py", {"stop_hook_active": False}, error="stuck")
        self.assertIn("have to follow the change", json.loads(out)["reason"])

    def test_it_blocks_once_more_even_when_the_ledger_cannot_be_read(self) -> None:
        self.stop()
        write(self.ledger, "broken.json")
        out = self.hook("stop.py", {"stop_hook_active": True}, error="not a ledger record name")
        self.assertIn("have not been opened", json.loads(out)["reason"])

    def test_every_way_of_opening_counts(self) -> None:
        ways: list[Callable[[], object]] = [
            lambda: self.tool("post_read.py", {"file_path": str(self.root / "langs/a.md")}),
            lambda: self.tool("post_read.py", {"pattern": "x", "path": str(self.root / "langs")}),
            lambda: self.tool("post_read.py", {"pattern": "x"}),  # 작업 디렉터리 전체를 찾는다
            lambda: self.tool("call_end.py", {"command": "grep -n x langs/*.md"}),
            lambda: self.edit(write(self.root, "langs/b.md", "fixed\n"))]
        for index, way in enumerate(ways):
            with self.subTest(index):
                self.edit(write(self.root, "rules.md", f"changed {index}\n"))
                self.stop()
                self.tool("call_end.py", {"command": "sed -n 1,9p checks.md"})
                way()
                self.assertEqual(self.again(), "")

    def test_naming_the_root_in_a_command_opens_nothing(self) -> None:
        """상대가 여러 디렉터리에 흩어져 있으면 함께 담은 디렉터리가 root다. 그 이름은 어느 상대도 가리키지 않는다."""
        write(self.root, "docs/relations.json", json.dumps(config_data(relation("rules.md", "**/a.md", why="terms", must=True))))
        write(self.root, "notes/a.md")
        self.edit(write(self.root, "rules.md", "changed again\n"))
        self.stop()
        self.tool("call_end.py", {"command": f"cd {self.root} && ls"})
        self.assertIn("have not been opened", self.again())

    def test_naming_another_file_of_the_same_name_opens_nothing(self) -> None:
        write(self.root, "notes/checks.md")
        self.stop()
        self.tool("call_end.py", {"command": "cat notes/checks.md && ls langs"})
        reason = self.again()
        self.assertIn("`checks.md`, tied to `rules.md`", reason)
        self.assertNotIn("langs", reason)

    def test_a_partner_named_from_another_directory_is_opened(self) -> None:
        self.stop()
        self.tool("call_end.py", {"command": f"D={self.root.parent}; cat $D/project/checks.md && cd langs && head -3 b.md"})
        self.assertEqual(self.again(), "")

    def test_a_path_is_read_from_where_the_command_started(self) -> None:
        notes = write(self.root, "notes/checks.md").parent
        elsewhere = write(self.root.with_name("elsewhere"), "checks.md").parent
        for command, start, end, opened in (("cat checks.md && cd notes", self.root, notes, True),
                                            ("cat checks.md && cd ..", notes, self.root, False),
                                            ('cat checks.md && cd "$(./find)"', elsewhere, self.root, False)):
            with self.subTest(command):
                # 앞의 명령이 찾은 저장소를 이어서 지켜보지 않게 세션 자료를 따로 둔다.
                self.env["CLAUDE_PROJECT_DIR"], self.scratch = str(start), Path(tempfile.mkdtemp(dir=self.tmp.name))
                self.edit(write(self.root, "rules.md", f"{command}\n"))
                self.stop()
                call: dict[str, object] = {"tool_use_id": "t1", "tool_input": {"command": command}}
                self.hook("call_start.py", {"hook_event_name": "PreToolUse", "cwd": str(start), **call})
                self.hook("call_end.py", {"hook_event_name": "PostToolUse", "cwd": str(end), **call})
                self.assertEqual("`checks.md`, tied to" not in self.again(), opened)

    def test_opening_before_the_block_does_not_count(self) -> None:
        self.tool("post_read.py", {"pattern": "x"})
        self.stop()
        self.assertIn("have not been opened", self.again())

    def test_the_next_response_asks_again_only_after_another_change(self) -> None:
        self.stop()
        self.tool("post_read.py", {"pattern": "x"})
        self.edit(write(self.root, "checks.md", "fixed\n"))
        self.assertEqual(self.again(), "")
        self.assertEqual(self.stop(), "")
        self.edit(write(self.root, "rules.md", "changed again\n"))
        self.assertIn("have to follow the change", self.stop())


class ElsewhereTest(HookCase):
    """세션의 프로젝트와 작업 디렉터리 밖에 있는 저장소를 셸 명령이 고칠 때."""

    def setUp(self) -> None:
        super().setUp()
        self.elsewhere = self.root.with_name("elsewhere")
        self.elsewhere.mkdir()
        self.env["CLAUDE_PROJECT_DIR"] = str(self.elsewhere)
        self.make(self.root)

    def make(self, root: Path) -> None:
        for name in ("rules.md", "checks.md"):
            write(root, name)
        write(root, "docs/relations.json", json.dumps(config_data(relation("rules.md", "checks.md", why="rows"))))

    def shell(self, text: str, change: Callable[[], object], call: str, ends_in: Path | None = None, response: object = None) -> str:
        """Bash 호출 하나. ends_in은 명령이 `cd`로 옮겨 간 작업 디렉터리이고, response는 도구의 결과(tool_response)다."""
        payload: dict[str, object] = {"cwd": str(self.elsewhere), "tool_name": "Bash", "tool_use_id": call, "tool_input": {"command": text}}
        self.hook("call_start.py", {"hook_event_name": "PreToolUse", **payload})
        time.sleep(0.02)
        change()
        return self.hook("call_end.py", {"hook_event_name": "PostToolUse", **payload, "cwd": str(ends_in or self.elsewhere),
                                         "tool_response": response})

    def finish(self, cwd: Path | None = None) -> str:
        return self.hook("stop.py", {"cwd": str(cwd or self.elsewhere), "stop_hook_active": False})

    def test_a_repository_the_command_names_is_watched(self) -> None:
        notice = self.shell(f"cd {self.root} && ./edit", lambda: write(self.root, "rules.md", "changed\n"), "b1")
        self.assertIn("`checks.md`: rows", notice)
        self.assertIn("`checks.md`: rows", self.finish())

    def test_a_repository_named_through_a_variable_or_another_directory_is_watched(self) -> None:
        above = self.root.parent
        for index, text in enumerate((f"D={above}; sed -i s/x/y/ $D/project/rules.md", f"cd {above} && sed -i s/x/y/ project/rules.md")):
            with self.subTest(text):
                self.scratch = above / f"scratch{index}"  # 안내는 세션마다 파일에 한 번 나오므로 세션 자료를 따로 둔다
                self.assertIn("`checks.md`: rows", self.shell(text, lambda: write(self.root, "rules.md", "changed\n"), f"b{index}"))

    def test_a_repository_claude_code_reports_as_changed_is_watched(self) -> None:
        response = {"stdout": "", "bashEditDiff": {"changedFiles": [str(self.root / "rules.md"), str(self.root / "gone" / "x.md")]}}
        self.assertIn("`checks.md`: rows", self.shell("./edit", lambda: write(self.root, "rules.md", "changed\n"), "b1", response=response))
        self.assertIn("`checks.md`: rows", self.finish())

    def test_a_repository_an_earlier_command_named_stays_watched(self) -> None:
        self.shell(f"ls {self.root}", lambda: None, "b1")
        self.assertIn("`checks.md`: rows", self.shell("./edit", lambda: write(self.root, "rules.md", "changed\n"), "b2"))
        self.assertIn("`checks.md`: rows", self.finish())

    def test_a_repository_nothing_named_is_not_watched(self) -> None:
        self.assertEqual(self.shell("./edit", lambda: write(self.root, "rules.md", "changed\n"), "b1"), "")
        self.assertEqual(self.finish(), "")

    def test_a_repository_the_command_makes_does_not_count_as_changed(self) -> None:
        copy = self.root.with_name("copy")
        self.assertEqual(self.shell(f"git worktree add {copy}", lambda: self.make(copy), "b1"), "")
        self.shell(f"ls {copy}", lambda: None, "b2")
        self.assertEqual(self.finish(), "")
        self.assertIn("`checks.md`: rows", self.shell("./edit", lambda: write(copy, "rules.md", "changed\n"), "b3"))

    def test_files_made_with_the_repository_are_not_changed_together_with_a_later_change(self) -> None:
        copy = self.root.with_name("copy")
        self.shell(f"git worktree add {copy}", lambda: self.make(copy), "b1")
        self.shell(f"./edit {copy}", lambda: write(copy, "rules.md", "changed\n"), "b2")
        self.assertIn("`checks.md`: rows", self.finish())

    def test_a_repository_the_command_makes_and_enters_does_not_count_as_changed(self) -> None:
        copy = self.root.with_name("copy")
        self.assertEqual(self.shell(f"git worktree add {copy} && cd {copy}", lambda: self.make(copy), "b1", ends_in=copy), "")
        self.edit(write(copy, "rules.md", "changed\n"))
        self.assertIn("`checks.md`: rows", self.finish(cwd=copy))

    def test_a_change_made_before_the_repository_was_named_counts(self) -> None:
        self.shell("./edit", lambda: write(self.root, "rules.md", "changed\n"), "b1")
        self.shell(f"ls {self.root}", lambda: None, "b2")
        self.assertIn("`checks.md`: rows", self.finish())

    def test_a_relation_cut_off_in_a_repository_only_looked_at_is_not_reported(self) -> None:
        (self.root / "checks.md").unlink()
        self.shell(f"ls {self.root}", lambda: None, "b1")
        self.assertEqual(self.finish(), "")
        self.shell("./edit", lambda: write(self.root, "rules.md", "changed\n"), "b2")
        self.assertIn("point at no file", self.finish())


class NestedHookTest(HookCase):
    """저장소 전체의 관계 파일과 그 안의 디렉터리(plugins/x)의 관계 파일이 함께 있을 때."""

    def setUp(self) -> None:
        super().setUp()
        self.inner = self.root / "plugins" / "x"
        write(self.root, "list.json")
        for name in ("plugin.json", "schema.py", "README.md", "README.ko.md", "data/table.csv"):
            write(self.inner, name)
        write(self.root, "docs/relations.json", json.dumps(config_data(
            relation("plugins/x/plugin.json", "list.json", why="outer"),
            scan=["*.md", "docs/**", "plugins/**/*.md", "plugins/**/docs/**"])))
        write(self.inner, "docs/relations.json", json.dumps(config_data(
            relation("plugin.json", "schema.py", why="inner"),
            relation("data/", "schema.py", why="columns"))))

    def shell(self, change: Callable[[], object], call: str = "b1") -> str:
        out = self.command(call, change)
        return json.loads(out)["hookSpecificOutput"]["additionalContext"] if out else ""

    def test_an_edit_shows_the_links_of_every_relations_file_above(self) -> None:
        notice = self.edit(write(self.inner, "plugin.json", "changed\n"))
        self.assertIn(f"`plugin.json` (under `{self.inner}`)", notice)
        self.assertIn("`schema.py`: inner", notice)
        self.assertIn(f"`plugins/x/plugin.json` (under `{self.root}`)", notice)
        self.assertIn("`list.json`: outer", notice)

    def test_a_shell_command_shows_the_same_right_after_it_ends(self) -> None:
        notice = self.shell(lambda: write(self.inner, "plugin.json", "by a script\n"))
        self.assertIn(f"- `plugin.json` (under `{self.inner}`)\n  - `schema.py`: inner", notice)
        self.assertIn(f"- `plugins/x/plugin.json` (under `{self.root}`)\n  - `list.json`: outer", notice)

    def test_a_shell_command_counts_files_only_the_inner_relations_file_watches(self) -> None:
        notice = self.shell(lambda: write(self.inner, "data/table.csv", "by a script\n"))
        self.assertIn(f"- `data/table.csv` (under `{self.inner}`)\n  - `schema.py`: columns", notice)

    def test_a_name_pair_known_to_both_is_shown_once(self) -> None:
        self.assertEqual(self.edit(write(self.inner, "README.ko.md", "changed\n")).count("Same document"), 1)
        self.assertEqual(json.loads(self.stop())["reason"].count("Same document"), 1)

    def test_the_outer_partner_is_judged_when_the_session_is_elsewhere(self) -> None:
        elsewhere = self.scratch.with_name("elsewhere")
        elsewhere.mkdir()
        self.env["CLAUDE_PROJECT_DIR"] = str(elsewhere)
        path = write(self.inner, "plugin.json", "changed\n")
        self.edit(path)
        reason = json.loads(self.hook("stop.py", {"cwd": str(elsewhere)}))["reason"]
        self.assertIn("`schema.py`: inner", reason)
        self.assertIn("`list.json`: outer", reason)

    def test_a_relation_cut_off_inside_is_reported(self) -> None:
        self.command("b1", lambda: (self.inner / "schema.py").unlink())
        reason = json.loads(self.stop())["reason"]
        self.assertIn(f'relations["plugin.json"][0] `schema.py` in `{self.inner / "docs/relations.json"}`', reason)

    def test_a_broken_inner_file_is_named_and_the_outer_one_still_works(self) -> None:
        write(self.inner, "docs/relations.json", "{")
        notice = self.edit(write(self.inner, "plugin.json", "changed\n"))
        self.assertIn(f"{self.inner / 'docs/relations.json'} is invalid", notice)
        self.assertIn("`list.json`: outer", notice)

    def test_a_new_file_is_named_once_by_the_inner_root(self) -> None:
        def wrote() -> str:
            out = self.hook("post_edit.py", {"tool_name": "Write", "tool_use_id": "w1",
                                             "tool_input": {"file_path": str(write(self.inner, "docs/a.md"))},
                                             "tool_response": {"type": "create"}})
            return json.loads(out)["hookSpecificOutput"]["additionalContext"]
        self.assertIn(f"new files: `docs/a.md` (under `{self.inner}`).", wrote())
        notice = self.shell(lambda: write(self.inner, "docs/b.md"))
        self.assertIn(f"new files: `docs/b.md` (under `{self.inner}`).", notice)

    def test_a_copy_the_outer_relations_file_does_not_watch_stands_alone(self) -> None:
        # 저장소 안에 만든 다른 작업 사본(git worktree)에서 일하는 동안 원래 저장소의 파일이 바뀌어도, 이 세션의 변경으로 보지 않는다
        copy = self.root / ".claude" / "worktrees" / "w"
        write(copy, "docs/relations.json", (self.root / "docs/relations.json").read_text(encoding="utf-8"))
        path = write(copy, "plugins/x/plugin.json")
        write(copy, "list.json")
        self.env["CLAUDE_PROJECT_DIR"] = str(copy)

        def hook(script: str, payload: dict[str, object]) -> str:
            return self.hook(script, {"cwd": str(copy), "tool_name": "Bash", "tool_use_id": "b1", **payload})
        hook("call_start.py", {})
        time.sleep(0.02)
        write(self.root, "list.json", "changed by another session\n")
        self.assertEqual(hook("call_end.py", {}), "")
        self.assertEqual(hook("stop.py", {}), "")
        self.assertIn(f"`plugins/x/plugin.json` (under `{copy}`)", self.edit(path))
        reason = json.loads(hook("stop.py", {}))["reason"]
        self.assertIn(f"`plugins/x/plugin.json` (under `{copy}`)", reason)
        self.assertNotIn(f"(under `{self.root}`)", reason)
