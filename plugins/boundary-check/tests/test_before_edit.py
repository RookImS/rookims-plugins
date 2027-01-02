"""파일을 고치기 전에 알아야 할 것을, 아직 보지 못한 것만 한 번씩 알리는지 확인한다: 인터페이스 파일, 주의할 점, 생성한 코드."""

from __future__ import annotations

import os
import unittest
from pathlib import Path
from typing import Optional

from claude_code import Call, ClaudeCode, Said
from plugin import PLUGIN
from session_case import FEE, ORDER, RULES_END, TEXTS, SessionCase
from shop import FILES, Shop

APP = "app/_interface.toml"
STRUCTURE = "app/_structure.toml"
IN_ORDER = "app/order/_interface.toml"
PAYMENT = "app/order/payment/_interface.toml"
GATEWAY = "app/order/payment/gateway/_interface.toml"
REFUND = "app/order/refund/_interface.toml"
RETRY = "app/order/payment/gateway/retry_policy.py"
SETTINGS = "boundary-check.toml"
GENERATED = "app/user/generated/"
SCHEMA = f"{GENERATED}schema.py"
MADE_FROM = "made from schema.json with `make schema`"


class ReadingCase(SessionCase):
    """무엇을 읽어야 하는지 아직 모르는 Claude. 짧은 규칙만 세션을 시작할 때 받았다."""

    def setUp(self) -> None:
        super().setUp()
        self.claude = self.new_session()

    def new_session(self, **environment: str) -> ClaudeCode:
        claude = ClaudeCode(self.shop.directory, self.held, reads_first=False, **environment)
        self.assertTrue(claude.begin().context)
        return claude

    def opened(self, *names: str, agent: str = "", kind: str = "general-purpose") -> Said:
        """Claude가 파일들을 한꺼번에 읽는다."""
        return self.claude.use(*(self.claude.read(self.file(name)) for name in names), agent=agent, kind=kind)

    def shown(self, text: str, shop: Optional[Shop] = None) -> list[str]:
        """text에 지금 내용이 모두 적힌 인터페이스 파일들, 적힌 차례대로."""
        shop = shop or self.shop
        now = {name: shop.read(name).rstrip() for name in FILES if name.endswith("_interface.toml")}
        return sorted((name for name, content in now.items() if content in text), key=lambda name: text.index(now[name]))

    def assert_shows(self, said: Said, *names: str) -> None:
        """도구를 막지 않고 names의 내용을 이 차례로 보였는지 본다."""
        self.assertEqual(self.shown(said.context), list(names))
        self.assertEqual((said.refusal, said.stop_reason, said.message, said.failures), ("", "", "", []))


class InterfaceFilesTest(ReadingCase):
    def test_the_first_file_of_a_boundary_brings_the_interface_files_up_to_the_top_one(self) -> None:
        said = self.opened(RETRY)
        self.assert_shows(said, GATEWAY, PAYMENT, IN_ORDER, APP)
        self.assert_says(said.context, "interfaces", str(self.shop.directory), GATEWAY)
        self.assert_silent(self.opened(RETRY))
        self.assert_silent(self.opened("app/order/payment/gateway/gateway_client.py", "app/order/payment/fee_calculator.py"))
        self.assert_shows(self.opened("app/order/refund/refund_service.py"), REFUND)

    def test_files_opened_at_once_bring_each_interface_file_once(self) -> None:
        said = self.opened("app/order/refund/refund_service.py", ORDER, RETRY)
        self.assert_shows(said, REFUND, IN_ORDER, APP, GATEWAY, PAYMENT)
        self.assertEqual(said.context.count(self.shop.read(APP).rstrip()), 1)

    def test_a_file_of_no_boundary_brings_nothing(self) -> None:
        self.assert_silent(self.opened("README.md", "requirements.txt", SETTINGS))

    def test_a_command_that_names_a_file_counts_as_opening_it(self) -> None:
        (self.held / "my shop").symlink_to(self.shop.directory)
        for command in (f"cat {ORDER}", f"sed -n '1,5p' {self.file(ORDER)}", f"grep -n def '{ORDER}' | head -3",
                        "cd app/order && cat order_service.py", "cd app; cd order; head -2 order_service.py",
                        f"cd \"{self.shop.directory}/app\" && git diff --stat order/order_service.py",
                        "cd \"$CLAUDE_PROJECT_DIR/app\" && cat order/order_service.py",
                        f"cd {self.held}/my\\ shop/app && cat order/order_service.py"):
            with self.subTest(command=command):
                claude = self.new_session()
                self.assert_shows(claude.use(claude.shell(command)), IN_ORDER, APP)

    def test_every_tool_that_takes_a_path_counts(self) -> None:
        for tool, given in (("Grep", {"pattern": "def", "path": ORDER}), ("LSP", {"operation": "hover", "filePath": ORDER}),
                            ("mcp__files__read", {"path": str(self.file(ORDER))}),
                            ("mcp__files__read_all", {"paths": ["README.md", ORDER]}),
                            ("mcp__shell__run", {"command": ["cat", ORDER]}),
                            ("mcp__code__show", {"where": {"relative_path": ORDER, "line": 1}})):
            with self.subTest(tool=tool):
                claude = self.new_session()
                self.assert_shows(claude.use(Call(tool, {**given}, lambda: "found")), IN_ORDER, APP)

    def test_a_path_is_one_path_whatever_is_in_its_name(self) -> None:
        odd = Shop(self.held / "my [shop] (1), $HOME = 'x'")
        for name in ("order_service.py", "[id]/page.py", "(shop)/page.py", "posts.$id.py", "a b.py"):
            file = odd.directory / "app/order" / name
            odd.write(f"app/order/{name}", "VALUE = 1\n")
            for call in (self.claude.read(file), Call("Grep", {"pattern": "VALUE", "path": str(file)}, lambda: "found")):
                with self.subTest(name=name, tool=call.tool_name):
                    claude = self.new_session()
                    self.assertEqual(self.shown(claude.use(call).context, odd), [IN_ORDER, APP])

    def test_what_only_mentions_a_file_or_names_a_directory_does_not_count(self) -> None:
        for call in (Call("Agent", {"prompt": f"Read {ORDER}", "description": "Read"}, lambda: "done"),
                     Call("Grep", {"pattern": f"{ORDER}:", "path": "app"}, lambda: f"{ORDER}:1"),
                     self.claude.shell("ls app/order"), self.claude.shell("grep -rln place_order app"),
                     self.claude.shell("cat app/order/gone.py")):
            self.assert_silent(self.claude.use(call))

    def test_what_claude_reads_itself_is_not_repeated(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell(f"cat {IN_ORDER} {APP} {STRUCTURE}")))
        self.assert_silent(self.opened(ORDER))
        self.assert_silent(self.opened("app/user/_interface.toml", "app/user/user_profile.py"))
        blocks = [{"type": "text", "text": self.shop.read(PAYMENT)}]
        said = self.claude.use(Call("mcp__files__read", {"path": PAYMENT}, lambda: blocks))
        self.assert_silent(said)

    def test_what_claude_read_only_in_part_is_shown(self) -> None:
        self.assert_shows(self.claude.use(self.claude.read(self.file(IN_ORDER), 1, 2)), IN_ORDER, APP)
        self.assert_shows(self.claude.use(self.claude.shell(f"grep role {PAYMENT}")), PAYMENT)

    def test_an_interface_file_that_someone_else_changed_is_shown_again(self) -> None:
        self.opened(ORDER)
        for number, name in enumerate((ORDER, "app/order/validators/amount_validator.py")):  # 이미 연 파일과 처음 여는 파일
            self.shop.add(IN_ORDER, f"# {number}")
            self.assert_shows(self.opened(name), IN_ORDER)
            self.assert_silent(self.opened(name))

    def test_an_interface_file_that_claude_wrote_is_not_shown_again(self) -> None:
        self.opened(RETRY)
        whole = self.shop.read(PAYMENT).replace("cancels a payment", "takes a payment back")
        every: dict[str, object] = {"file_path": str(self.file(APP)), "old_string": " the ", "new_string": " that ", "replace_all": True}
        self.assertGreater(self.shop.read(APP).count(" the "), 1)
        for call in (self.claude.edit(self.file(IN_ORDER), "places an order", "places and cancels an order"),
                     Call("Edit", every, lambda: self.shop.replace(APP, " the ", " that ")),
                     self.claude.write(self.file(GATEWAY), self.shop.read(GATEWAY).replace("sends a payment", "sends it")),
                     self.claude.shell(f"cat > {PAYMENT} <<'END'\n{whole}END")):
            with self.subTest(tool=call.tool_name):
                said = self.claude.use(call)
                self.assertEqual((said.refusal, self.shown(said.context)), ("", []))
        self.shop.record()
        self.assert_silent(self.opened("app/order/validators/amount_validator.py", "app/order/payment/fee_calculator.py",
                                       "app/order/payment/gateway/gateway_client.py"))
        self.assert_silent(self.add_line("import os"))

    def test_what_a_command_made_of_an_interface_file_is_shown_once(self) -> None:
        self.opened(ORDER)
        said = self.claude.use(self.claude.shell(f"sed -i.old 's/places an order/places orders/' {IN_ORDER} && rm {IN_ORDER}.old"))
        self.assertEqual(self.shown(said.context), [IN_ORDER])
        self.assertIn("places orders", said.context)
        self.shop.record()
        self.assert_silent(self.opened(ORDER))

    def test_an_interface_file_that_someone_changed_while_a_command_ran_is_shown(self) -> None:
        # 명령이 그 파일을 읽었어도, 그 뒤에 바뀐 내용까지 안 것은 아니다.
        for command in ("make test", f"cat {IN_ORDER} && make test"):
            with self.subTest(command=command):
                self.claude.begin("clear")
                self.opened(RETRY)
                self.opened(RETRY, agent="a1")
                slow = Call("Bash", {"command": command}, lambda text=self.shop.read(IN_ORDER): text)
                edit = self.claude.edit(self.file(IN_ORDER), 'role = "', f'role = "{len(command)} ')
                self.claude.start(slow, "toolu_1")
                self.assertEqual(self.claude.start(edit, "toolu_2", agent="a1").refusal, "")
                before = slow.work()
                edit.work()
                self.claude.end(edit, "toolu_2", agent="a1")
                self.assert_silent(self.opened(RETRY, agent="a1"))
                said = self.claude.use(Call(slow.tool_name, slow.tool_input, lambda text=before: text))
                said.add(self.opened(RETRY))
                self.assertEqual(self.shown(said.context), [IN_ORDER])

    def test_an_interface_file_that_the_user_changes_around_a_cut_off_response_is_shown(self) -> None:
        def leave(_: ClaudeCode) -> Said:
            return Said()  # Claude Code를 끄면 아무 훅도 실행되지 않는다

        for how in (ClaudeCode.interrupt, ClaudeCode.fail, leave):
            for first in ("the user changes it", "the response ends"):
                with self.subTest(how=how.__name__, first=first):
                    claude = self.new_session()
                    claude.use(claude.read(self.file(ORDER)))
                    claude.start(claude.edit(self.file(IN_ORDER), "places an order", "places orders"), "toolu_1")  # 사용자가 거절한다
                    if first == "the response ends":
                        self.assert_silent(how(claude))
                    self.shop.add(IN_ORDER, f"# {how.__name__}, {first}")
                    if first != "the response ends":
                        self.assert_silent(how(claude))
                    claude.send()
                    claude.begin("resume")
                    self.assert_shows(claude.use(claude.read(self.file(ORDER))), IN_ORDER)

    def test_an_interface_file_that_claude_could_not_write_is_shown_once_it_is_there(self) -> None:
        self.opened("app/app_main.py")
        new = str(self.file("app/coupon/_interface.toml"))
        write = Call("Write", {"file_path": new, "content": 'role = "takes coupons"\n'}, lambda: "Permission denied")
        self.assert_silent(self.claude.use(write))
        self.shop.write("app/coupon/_interface.toml", 'role = "takes a coupon"\n')
        self.shop.write("app/coupon/coupon.py", "")
        self.assertIn("takes a coupon", self.opened("app/coupon/coupon.py").context)

    def test_what_was_only_named_is_shown_the_next_time(self) -> None:
        for name in (IN_ORDER, PAYMENT, GATEWAY):
            self.shop.add(name, "\n".join(f"# {line:02} {'x' * 95}" for line in range(40)))
        said = self.opened(RETRY)
        self.assertEqual(self.shown(said.context), [GATEWAY, PAYMENT])
        self.assert_says(said.context, "interfaces_left", IN_ORDER, APP)
        refused = self.add_line("import os", "app/app_main.py")
        self.assertEqual(self.shown(refused.refusal), [APP])
        self.assert_shows(self.opened("app/order/payment/gateway/gateway_client.py"), IN_ORDER)
        self.assert_silent(self.opened(RETRY))

    def test_what_never_fits_is_named_until_it_is_read_and_refuses_only_one_edit(self) -> None:
        self.shop.add(IN_ORDER, "#" * 12_000)
        for _ in range(2):
            self.assert_says(self.opened(ORDER).context, "interfaces_left", IN_ORDER)
        self.assert_says(self.add_line("import os").refusal, "interfaces_left", IN_ORDER)
        said = self.add_line("import os")
        self.assert_says(said.context, "interfaces_left", IN_ORDER)
        self.assertEqual(said.refusal, "")
        self.claude.begin("compact")
        self.assertEqual(self.shown(self.opened(IN_ORDER, APP).context), [])
        self.assert_silent(self.opened(ORDER))

    def test_the_structure_record_is_shown_before_the_first_edit(self) -> None:
        record = self.shop.read(STRUCTURE).rstrip()
        self.assert_says(self.opened(ORDER).context, "structure", record)
        self.assertNotIn(record, self.opened(PAYMENT).context)
        # 하위 에이전트는 메인 세션의 대화를 볼 수 없다. 짧은 규칙과 한 메시지에 들어가지 않으면 다음 파일을 열 때 보인다.
        texts = [self.opened(name, agent="helper").context for name in (ORDER, RETRY)]
        self.assertEqual((RULES_END in texts[0], sum(record in text for text in texts)), (True, 1))
        self.claude = self.new_session()
        self.assertIn(record, self.add_line("import os").refusal)
        self.assert_silent(self.add_line("import os"))

    def test_what_another_hook_kept_from_claude_is_shown_with_the_result(self) -> None:
        file = self.file("app/order/refund/refund_notice.py")
        for name, elsewhere in ((file, "Try again."), (file.with_name("second.py"), "")):
            with self.subTest(elsewhere=elsewhere):
                self.claude = self.new_session()
                said = self.claude.use(self.claude.write(name, "NOTICE = 1\n"), refused_elsewhere=elsewhere)
                names = ["app/order/refund/_interface.toml", IN_ORDER, APP]
                self.assertEqual(self.shown(said.refusal), names)
                self.assertEqual(self.shown(said.context), names if elsewhere else [])
                self.assertEqual(self.shop.read(STRUCTURE).rstrip() in said.context, bool(elsewhere))
                self.assert_silent(self.claude.use(self.claude.write(name, "NOTICE = 1\n")))

    def test_reading_the_documents_of_this_plugin_shows_nothing(self) -> None:
        linked = self.held / "plugin"
        linked.symlink_to(PLUGIN)
        for file in (PLUGIN / "docs/directory-boundary-rules.ko.md", PLUGIN / "skills/design/SKILL.md", linked / "docs/languages/README.ko.md"):
            self.assertTrue(file.is_file(), file)
            self.assert_silent(self.claude.use(self.claude.read(file)))
        said = self.claude.start(self.claude.edit(PLUGIN / "hooks/unread.py", "import", "import"), "toolu_1")
        self.assertIn((PLUGIN / "hooks/_interface.toml").read_text(encoding="utf-8").rstrip(), said.refusal)

    def test_a_boundary_that_was_made_around_an_opened_file_is_shown(self) -> None:
        validator = "app/order/validators/amount_validator.py"
        for name, call in ((validator, self.claude.read(self.file(validator))),
                           (ORDER, self.claude.shell(f"echo '' >> {ORDER}"))):
            with self.subTest(name=name):
                self.opened(name)
                new = self.file(name).with_name("_interface.toml")
                text = new.read_text(encoding="utf-8") if new.exists() else ""
                new.write_text(f'{text}\n# made by the user for {name}\n', encoding="utf-8")
                self.assertIn(f"made by the user for {name}", self.claude.use(call).context)

    def test_two_projects_bring_their_own(self) -> None:
        second = Shop(self.held / "second")
        for name in (IN_ORDER, APP):
            second.replace(name, 'role = "', 'role = "in another country, ')
        self.opened(ORDER)
        said = self.claude.use(self.claude.read(second.directory / ORDER))
        self.assert_says(said.context, "interfaces", str(second.directory))
        self.assertEqual(self.shown(said.context, second), [IN_ORDER, APP])

    def test_a_worktree_brings_only_what_differs_from_the_checkout_that_was_read(self) -> None:
        self.opened(RETRY)
        linked = self.held / "linked"
        self.assert_silent(self.claude.use(self.claude.shell(f"git worktree add --quiet {linked}")))
        self.assert_silent(self.claude.use(self.claude.read(linked / RETRY)))
        (linked / IN_ORDER).write_text(self.shop.read(IN_ORDER).replace("places an order", "places orders"), encoding="utf-8")
        said = self.claude.use(self.claude.read(linked / ORDER))
        self.assert_says(said.context, "interfaces", str(linked), IN_ORDER, "places orders")
        self.assertNotIn(f"--- {APP}", said.context)

    def test_the_same_name_in_another_project_is_another_file(self) -> None:
        second = Shop(self.held / "second")
        second.replace(APP, "runs the shop", "runs the other shop")
        self.opened("app/app_main.py")
        for _ in range(2):
            self.claude.use(self.claude.read(second.directory / "app/app_main.py"))
            self.assert_silent(self.add_line("import os", "app/app_main.py"))

    def test_a_file_reached_through_a_link_is_the_same_file(self) -> None:
        link = self.held / "link"
        link.symlink_to(self.shop.directory)
        self.assert_shows(self.claude.use(self.claude.read(link / ORDER)), IN_ORDER, APP)
        self.assert_silent(self.opened("app/order/validators/amount_validator.py"))

    def test_every_one_of_many_files_opened_at_once_counts(self) -> None:
        self.claude.use(self.claude.shell("mkdir -p app/order/notes && touch $(seq -f app/order/notes/%g.md 40)"))
        names = [f"app/order/notes/{number}.md" for number in range(1, 41)]
        self.assert_shows(self.opened(*names, "app/user/user_profile.py"), IN_ORDER, APP, "app/user/_interface.toml")


class EditWithoutReadingTest(ReadingCase):
    def test_a_new_file_is_refused_once_and_the_interface_files_come_with_the_refusal(self) -> None:
        new = self.file("app/order/refund/refund_notice.py")
        write = self.claude.write(new, "def notice() -> None:\n    pass\n")
        said = self.claude.use(write)
        self.assert_says(said.refusal, "refused_unread", str(self.shop.directory))
        self.assertEqual(self.shown(said.refusal), [REFUND, IN_ORDER, APP])
        self.assertEqual((said.context, said.message, said.failures), ("", "", []))
        self.assertFalse(new.exists())
        self.assert_silent(self.claude.use(write))
        self.assertTrue(new.exists())
        self.assert_only_asks(self.claude.finish())

    def test_a_refused_edit_changes_nothing_and_counts_as_no_work(self) -> None:
        before = self.shop.read(ORDER)
        self.assert_says(self.add_line(FEE).refusal, "refused_unread")
        self.assertEqual(self.shop.read(ORDER), before)
        self.assert_silent(self.claude.finish())

    def test_an_edit_after_reading_any_file_of_the_boundary_is_not_refused(self) -> None:
        self.opened("app/order/validators/amount_validator.py")
        self.assert_silent(self.add_line("import os"))

    def test_an_edit_is_refused_again_only_when_an_interface_file_changed(self) -> None:
        self.opened(ORDER)
        self.shop.replace(APP, "an order reads the member", "an order finds the member")
        said = self.add_line("import os")
        self.assertEqual(self.shown(said.refusal), [APP])
        self.assert_silent(self.add_line("import os"))

    def test_edits_sent_at_once_are_not_all_refused(self) -> None:
        other = "app/order/validators/amount_validator.py"
        said = self.claude.use(self.claude.edit(self.file(ORDER), "from app", "import os\nfrom app"),
                               self.claude.edit(self.file(other), "def", "import os\n\n\ndef"))
        self.assertEqual(said.refusal.count(self.shop.read(IN_ORDER).rstrip()), 1)
        self.assertNotIn("import os", self.shop.read(ORDER))
        self.assertIn("import os", self.shop.read(other))

    def test_a_compaction_between_two_edits_of_a_boundary_brings_them_again(self) -> None:
        self.opened(ORDER)
        self.assert_silent(self.add_line("import os"))
        self.claude.begin("compact")
        self.assertEqual(self.shown(self.add_line("import sys").refusal), [IN_ORDER, APP])
        self.assert_silent(self.add_line("import sys"))

    def test_a_new_boundary_and_its_files_can_be_written_at_once(self) -> None:
        self.opened("app/app_main.py")
        said = self.claude.use(
            self.claude.write(self.file("app/coupon/_interface.toml"), 'role = "takes a coupon"\n[public]\n"coupon.py" = "x"\n'),
            self.claude.write(self.file("app/coupon/coupon.py"), "def take() -> None:\n    pass\n"))
        self.assertEqual(said.refusal, "")
        self.assertNotIn("takes a coupon", said.context)
        self.assertTrue(self.file("app/coupon/coupon.py").exists())
        self.assertNotIn("takes a coupon", self.opened("app/coupon/coupon.py").context)
        new, text = self.file("app/card/_interface.toml"), 'role = "sends a card"\n'
        said = self.claude.use(Call("Edit", {"file_path": str(new), "old_string": "", "new_string": text},
                                    lambda: self.shop.write("app/card/_interface.toml", text)),
                               self.claude.write(self.file("app/card/card.py"), ""))
        self.assertEqual((said.refusal, "sends a card" in said.context), ("", False))
        command = "mkdir app/gift && cat > app/gift/_interface.toml <<'END'\nrole = \"sends a gift\"\nEND\ntouch app/gift/gift.py"
        said = self.claude.use(self.claude.shell(command))
        said.add(self.opened("app/gift/gift.py"))
        self.assertNotIn("sends a gift", said.context)

    def test_a_first_change_by_a_command_brings_them_with_what_it_broke(self) -> None:
        said = self.claude.use(self.claude.shell(f"printf '%s\\n' '{FEE}' | cat - {ORDER} > new && mv new {ORDER}"))
        self.assert_shows(said, IN_ORDER, APP)
        self.assert_says(said.context, "new_violations", "not_published")


class CheckerCallsTest(ReadingCase):
    """검사기를 부르는 만큼 도구를 기다리게 되므로, 필요할 때만 부른다."""

    def setUp(self) -> None:
        super().setUp()
        real = Path(os.environ.get("CARGO_TARGET_DIR") or PLUGIN / "checker/target") / "release/boundary-check"
        self.calls = self.held / "calls"
        checker = self.held / "target/release/boundary-check"
        checker.parent.mkdir(parents=True)
        checker.write_text(f"#!/bin/sh\necho \"$5\" >> {self.calls}\nexec '{real}' \"$@\"\n", encoding="utf-8")
        checker.chmod(0o755)
        self.claude = self.new_session(CARGO_TARGET_DIR=str(self.held / "target"))
        self.opened(ORDER)
        self.add_line("import os")

    def assert_calls(self, call: Call, *commands: str) -> None:
        """call을 실행하는 동안 검사기의 명령을 이 차례로 불렀고 알린 것은 없는지 본다."""
        self.calls.write_text("", encoding="utf-8")
        self.assert_silent(self.claude.use(call))
        self.assertEqual(self.calls.read_text(encoding="utf-8").split(), list(commands))

    def test_an_edit_of_an_opened_file(self) -> None:
        link = self.held / "link"
        link.symlink_to(self.shop.directory)
        for number, directory in enumerate((self.shop.directory, link)):
            self.assert_calls(self.claude.edit(directory / ORDER, "import os", f"import os  # {number}"), "usable", "check", "usable")

    def test_reading_an_opened_file(self) -> None:
        self.assert_calls(self.claude.read(self.file(ORDER)), "usable")  # 그사이에 새 경계가 생겼을 수도 있다

    def test_files_opened_at_once_are_asked_about_together(self) -> None:
        names = (ORDER, "app/order/validators/amount_validator.py", "README.md")
        self.calls.write_text("", encoding="utf-8")
        self.assert_silent(self.opened(*names))
        self.assertEqual(self.calls.read_text(encoding="utf-8").split(), ["usable"])

    def test_a_command_that_names_only_directories(self) -> None:
        self.assert_calls(self.claude.shell("ls app/user app/order/refund"))


class OtherContextsTest(ReadingCase):
    def test_what_was_shown_is_gone_after_a_compaction_or_a_clear(self) -> None:
        for source in ("compact", "clear", "startup"):
            with self.subTest(source=source):
                self.opened(ORDER)
                self.claude.begin(source)
                self.assert_shows(self.opened(ORDER), IN_ORDER, APP)

    def test_what_was_shown_may_be_gone_after_going_back_to_an_earlier_message(self) -> None:
        for reason, gone in (("stop", []), ("permission_denied", []), ("rewind", [IN_ORDER, APP])):
            with self.subTest(reason=reason):
                self.opened(ORDER)
                self.assert_silent(self.claude.interrupt(reason))
                self.claude.send()
                self.assert_shows(self.opened(ORDER), *gone)

    def test_what_was_shown_is_still_there_when_a_session_is_resumed(self) -> None:
        self.opened(ORDER)
        for source in ("resume", "fork"):
            self.assert_silent(self.claude.begin(source))
            self.assert_silent(self.opened("app/order/validators/amount_validator.py"))

    def test_a_subagent_has_seen_nothing_yet(self) -> None:
        self.opened(ORDER)
        for agent in ("a1", "a2"):
            said = self.opened(ORDER, agent=agent)
            self.assert_shows(said, IN_ORDER, APP)
            self.assertIn(RULES_END, said.context)
            self.assert_shows(self.opened(ORDER, agent=agent))  # 구조 기록은 앞의 메시지에 들어가지 않았으면 이때 보인다
            self.assert_silent(self.opened(ORDER, agent=agent))
        self.assertEqual(self.shown(self.add_line("import os", "app/user/user_profile.py", agent="a1").refusal),
                         ["app/user/_interface.toml"])

    def test_an_agent_that_cannot_edit_is_told_nothing(self) -> None:
        for kind in ("Explore", "Plan"):
            self.assert_silent(self.opened(ORDER, agent="a1", kind=kind))

    def test_a_compaction_of_a_subagent_is_only_its_own_when_its_id_is_known(self) -> None:
        self.opened(ORDER)
        self.opened(ORDER, agent="a1")
        self.claude.begin("compact", agent="a1")
        self.assert_silent(self.opened("app/order/validators/amount_validator.py"))
        self.assert_shows(self.opened(ORDER, agent="a1"), IN_ORDER, APP)

    def test_a_compaction_of_an_unknown_context_counts_for_all(self) -> None:
        self.opened(ORDER)
        self.opened(ORDER, agent="a1")
        self.claude.begin("compact")
        for agent in ("", "a1"):
            self.assert_shows(self.opened(ORDER, agent=agent), IN_ORDER, APP)


class NotesTest(ReadingCase):
    def test_a_hidden_relation_is_told_once(self) -> None:
        self.shop.replace(APP, "[relations]", '[hidden_relations]\n"user <-> order" = "the format of a member number"\n[relations]')
        said = self.opened("app/user/user_profile.py")
        self.assertIn("check `app/order` too", said.context)
        self.assertIn("the format of a member number (rule 8)", said.context)
        self.assertNotIn("check `", self.opened("app/user/password_hash.py").context)
        self.assertIn("check `app/user` too", self.opened(ORDER).context)

    def test_the_same_words_about_something_else_are_told_too(self) -> None:
        tied = '"user <-> order" = "the format of an id"\n"logging <-> order" = "the format of an id"\n'
        self.shop.replace(APP, "[relations]", f"[hidden_relations]\n{tied}[relations]")
        self.shop.write(SETTINGS, self.shop.read(SETTINGS).replace("[experiments]", '[experiments]\n"trial/" = "not adopted yet"'))
        self.shop.write("trial/new_user.py", "")
        for name, part in (("app/user/user_profile.py", "check `app/order` too"), ("app/logging/logger.py", "check `app/order` too"),
                           ("lab/new_order.py", "This is experimental code"), ("trial/new_user.py", "This is experimental code")):
            with self.subTest(name=name):
                self.assertIn(part, self.opened(name).context)
                self.assert_silent(self.opened(name))

    def test_a_boundary_to_be_split_later_is_told_once(self) -> None:
        self.shop.write(SETTINGS, f'{self.shop.read(SETTINGS)}[split_later]\n"app/user" = "passwords go to their own"\n')
        self.assertIn("passwords go to their own", self.opened("app/user/user_profile.py").context)
        self.assert_silent(self.opened("app/user/password_hash.py"))

    def test_what_tests_may_use_is_told_once_and_refuses_no_edit(self) -> None:
        self.opened(ORDER)
        new = self.claude.write(self.file("tests/order/test_amount.py"), "def test_amount() -> None:\n    pass\n")
        said = self.claude.use(new)
        self.assertEqual(said.refusal, "")
        self.assertIn("This is test code", said.context)
        self.assert_silent(self.opened("tests/order/test_order.py"))
        notebook = self.file("tests/order/tries.ipynb")
        self.claude = self.new_session()
        self.opened(ORDER)
        edit = Call("NotebookEdit", {"notebook_path": str(notebook)}, lambda: notebook.write_text("{}", encoding="utf-8"))
        self.assertIn("This is test code", self.claude.use(edit).context)


class GeneratedCodeTest(ReadingCase):
    def setUp(self) -> None:
        super().setUp()
        self.shop.write(SCHEMA, "MEMBER = 1\n")
        self.shop.write(f"{GENERATED}__init__.py", "")
        self.shop.write(SETTINGS, f'{self.shop.read(SETTINGS)}[do_not_edit]\n"{GENERATED}" = "{MADE_FROM}"\n')
        self.shop.commit()

    def test_every_edit_is_refused_and_says_what_it_is_made_from(self) -> None:
        file = self.file(SCHEMA)
        for call in (self.claude.edit(file, "1", "2"), self.claude.edit(file, "1", "2"), self.claude.write(file, "MEMBER = 2\n"),
                     Call("NotebookEdit", {"notebook_path": str(file)}, lambda: self.fail("it ran"))):
            with self.subTest(tool=call.tool_name):
                said = self.claude.use(call)
                self.assert_says(said.refusal, "refused_generated", SCHEMA, MADE_FROM, "(rule 3.7)")
                self.assertEqual((self.shown(said.refusal), said.context), ([], ""))
        self.assertEqual(self.shop.read(SCHEMA), "MEMBER = 1\n")
        self.assert_silent(self.claude.finish())

    def test_it_is_told_when_the_file_is_first_read(self) -> None:
        self.assertIn(MADE_FROM, self.opened(SCHEMA).context)
        self.assert_silent(self.opened(SCHEMA))

    def test_a_change_by_a_command_is_only_told_and_only_once(self) -> None:
        self.opened(SCHEMA)
        said = self.claude.use(self.claude.shell(f"echo 'AGE = 2' >> {SCHEMA}"))
        self.assert_says(said.context, "generated", SCHEMA, MADE_FROM)
        self.assertEqual(said.refusal, "")
        self.assert_silent(self.claude.use(self.claude.shell(f"echo 'AGE = 3' >> {SCHEMA}")))
        self.assert_only_asks(self.claude.finish())

    def test_a_change_by_a_command_that_does_not_name_the_file_is_told(self) -> None:
        script = self.held / "make_schema.sh"
        script.write_text(f"echo 'AGE = 2' >> {SCHEMA}; echo '' >> {ORDER}\n", encoding="utf-8")
        said = self.claude.use(self.claude.shell(f"sh {script}"))
        self.assert_says(said.context, "generated", SCHEMA)
        self.assertNotIn(ORDER, said.context)

    def test_a_change_in_a_worktree_that_the_same_command_made_is_told(self) -> None:
        linked = self.held / "linked"
        self.wait_until_commits_are_in_the_past()
        said = self.claude.use(self.claude.shell(f"git worktree add --quiet {linked} && echo 'AGE = 2' >> {linked / SCHEMA}"))
        self.assert_says(said.context, "generated", str(linked), SCHEMA)

    def test_what_git_brings_in_is_not_told(self) -> None:
        self.shop.git("switch", "--quiet", "--create", "other")
        self.shop.add(SCHEMA, "AGE = 2")
        self.shop.commit()
        self.shop.git("switch", "--quiet", "-")
        self.wait_until_commits_are_in_the_past()
        self.assert_silent(self.claude.use(self.claude.shell("git switch --quiet other")))
        self.assertIn("AGE = 2", self.shop.read(SCHEMA))

    def test_what_the_user_changes_is_not_told(self) -> None:
        self.claude.use(self.claude.shell("ls"))
        self.shop.add(SCHEMA, "AGE = 2")
        self.assert_silent(self.claude.use(self.claude.shell("ls")))

    def test_a_generated_file_that_a_command_deletes_is_not_told(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell(f"rm {SCHEMA} && echo '' >> README.md")))


class NoAnswerTest(ReadingCase):
    def claude_with_checker(self, script: str, **environment: str) -> ClaudeCode:
        checker = self.held / "target/release/boundary-check"
        checker.parent.mkdir(parents=True, exist_ok=True)
        checker.write_text(f"#!/bin/sh\n{script}\n", encoding="utf-8")
        checker.chmod(0o755)
        return self.new_session(CARGO_TARGET_DIR=str(self.held / "target"), **environment)

    def test_reading_goes_on_silently_without_an_answer(self) -> None:
        for script in ("exit 101", "echo '{}'", "echo '[]'"):
            with self.subTest(script=script):
                claude = self.claude_with_checker(script)
                self.assert_silent(claude.use(claude.read(self.file(ORDER))))
                self.assertEqual(self.add_line("import os", claude=claude).refusal, "")

    def test_declarations_that_cannot_be_read_refuse_no_edit(self) -> None:
        self.shop.replace(APP, "[relations]", "[relations")
        self.assert_silent(self.opened(ORDER))
        self.assertEqual(self.claude.use(self.claude.edit(self.file(APP), "[relations", "[relations]")).refusal, "")

    def test_a_checker_that_does_not_answer_is_not_asked_any_more_once_the_session_gave_up(self) -> None:
        called = self.held / "called"
        claude = self.claude_with_checker(f"echo \"$5\" >> {called}; exec sleep 20", BOUNDARY_CHECK_TIME_LIMIT="0.5")
        self.assert_silent(claude.use(claude.read(self.file(ORDER))))
        said = self.add_line("import os", claude=claude)
        self.assertEqual(said.refusal, "")
        self.assert_says(said.message, "too_slow")
        self.assert_silent(claude.use(claude.read(self.file("app/app_main.py"))))
        self.assert_silent(self.add_line("import sys", claude=claude))
        self.assertEqual(called.read_text(encoding="utf-8"), "usable\nusable\ncheck\n")

    def test_one_slow_answer_does_not_end_the_reading(self) -> None:
        slow = self.held / "slow"
        slow.touch()
        real = Path(os.environ.get("CARGO_TARGET_DIR") or PLUGIN / "checker/target") / "release/boundary-check"
        claude = self.claude_with_checker(f"rm {slow} 2>/dev/null && exec sleep 20; exec '{real}' \"$@\"", BOUNDARY_CHECK_TIME_LIMIT="5")
        self.assert_silent(claude.use(claude.read(self.file(ORDER))))
        self.assert_shows(claude.use(claude.read(self.file(ORDER))), IN_ORDER, APP)


class WordingTest(unittest.TestCase):
    def test_every_text_says_who_speaks(self) -> None:
        for name in ("interfaces", "refused_unread", "note", "notes_left", "refused_generated", "generated"):
            self.assertTrue(TEXTS[name].startswith("boundary-check: "), name)


if __name__ == "__main__":
    unittest.main()
