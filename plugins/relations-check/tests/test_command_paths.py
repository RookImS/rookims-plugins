"""command_paths.py의 테스트."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from support import write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from command_paths import command_paths, existing_places, names_any


class ExistingPlacesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.base = Path(self.directory.name).resolve()
        for name in ("work/sub", "repo/docs", "with space/docs"):
            (self.base / name).mkdir(parents=True)

    def named(self, command: str) -> set[Path]:
        return existing_places(command, self.base / "work") - {self.base / "work"}

    def assert_found(self, place: str, *commands: str) -> None:
        for command in commands:
            with self.subTest(command):
                self.assertIn(self.base / place, self.named(command))

    def test_every_way_of_writing_a_path(self) -> None:
        repo = self.base / "repo"
        home = {"HOME": str(self.base), "USERPROFILE": str(self.base), "REPO": str(repo)}
        with mock.patch.dict(os.environ, home):
            self.assert_found("repo", f"cd {repo} && ls", f"tool --out={repo}", "git -C ~/repo status")
            self.assert_found("repo/docs", f"echo x >{repo}/docs/new.md", "cat $HOME/repo/docs/x.md", "cat ${REPO}/docs/x.md",
                              "cat ../repo/docs/x.md", f"python3 - <<'EOF'\nopen('{repo}/docs/x.md', 'w')\nEOF")

    def test_a_variable_the_command_sets_is_read_with_its_value(self) -> None:
        self.assert_found("repo/docs", f"B={self.base}; sed -i s/a/b/ $B/repo/docs/x.md",
                          f"export B='{self.base}' && cat \"${{B}}/repo/docs/x.md\"", f"B={self.base}\nR=$B/repo\ncat \"$R\"/docs/x.md",
                          f"B=/nowhere; B={self.base}; cat $B/repo/docs/x.md")

    def test_the_last_value_before_the_word_counts(self) -> None:
        self.assertNotIn(self.base / "repo" / "docs", self.named(f"B={self.base}; B=/nowhere; cat $B/repo/docs/x.md; B={self.base}"))

    def test_a_relative_path_starts_from_a_directory_named_before_it(self) -> None:
        self.assert_found("repo/docs", f"cd {self.base} && cat repo/docs/x.md", f"cd {self.base}; cd repo && cat docs/x.md",
                          f"git -C {self.base} log -- repo/docs/x.md",
                          f"python3 - <<'EOF'\nbase = Path('{self.base}')\n(base / 'repo/docs/x.md').write_text('x')\nEOF")
        self.assertNotIn(self.base / "repo" / "docs", self.named(f"cat repo/docs/x.md; cd {self.base}"))

    def test_directories_named_again_and_again_are_read_once(self) -> None:
        self.assertIn(self.base / "repo" / "docs", self.named("cd ../repo && cd ../work && " * 20 + "cat ../repo/docs/x.md"))

    def test_a_slash_alone_starts_no_path(self) -> None:
        name = next(name for name in os.listdir("/") if os.path.isdir(f"/{name}"))
        self.assertEqual(self.named(f"python3 -c 'print(total / {name})'"), {Path("/")})

    def test_a_quoted_or_escaped_path_may_hold_a_space(self) -> None:
        self.assert_found("with space/docs", f"cat '{self.base}/with space/docs/x.md'", f"cat {self.base}/with\\ space/docs/x.md",
                          f"cat \"{self.base}\"/'with space'/docs/x.md",
                          f"sed -i '' s/a/b/ '{self.base}/with space/docs/x.md'",
                          f"python3 - <<'EOF'\nprint(['{self.base}/with space/docs/x.md'])\nEOF")

    def test_a_word_is_a_relative_path_only_when_it_is_there(self) -> None:
        self.assertEqual(existing_places("cd sub && make docs repo", self.base / "work"), {self.base / "work" / "sub"})

    def test_a_part_known_only_when_run_leads_as_far_as_the_part_before_it(self) -> None:
        self.assertEqual(self.named("cat $UNSET_NAME/docs {docs,sub}/x.md"), set())
        self.assertEqual(self.named(f"for d in a b; do cat {self.base}/repo/$d/x.md {self.base}/repo/{{a,b}}/x.md; done"),
                         {self.base / "repo"})

    def test_a_quote_without_its_pair_hides_nothing(self) -> None:
        self.assert_found("repo/docs", f"cat <<'EOF'\nit doesn't end\nEOF\nB={self.base}; cat \"$B\"/repo/docs/x.md")

    def test_other_words_lead_nowhere(self) -> None:
        self.assertEqual(self.named("curl https://example.com/a/b | grep -E 'x y' # note"), {Path("/")})


class NamesAnyTest(unittest.TestCase):
    """이름이 같은 파일이 여러 디렉터리에 있을 때, plugins/a/README.md가 명령에 적혔는지."""

    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()
        self.target = write(self.root, "plugins/a/README.md")
        for name in ("README.md", "plugins/b/README.md", "docs/README.md"):
            write(self.root, name)

    def names(self, command: str, cwd: str = "") -> bool:
        return names_any(tuple(command_paths(command, self.root / cwd)), [self.target])

    def test_every_way_of_naming_the_file(self) -> None:
        for command in ("cat plugins/a/README.md", f"cat {self.target}", "cat ./plugins/b/../a/README.md", "cd plugins/a && cat README.md",
                        "git -C plugins/a show HEAD:README.md", "git show HEAD:plugins/a/README.md", "P=plugins; cat \"$P\"/a/README.md",
                        "cat plugins/*/README.md", "cat plugins/{a,b}/README.md", "for d in a b; do cat plugins/$d/README.md; done",
                        "for d in plugins/*; do cat $d/README.md; done", "cat \"$(git rev-parse --show-toplevel)/plugins/a/README.md\"",
                        "python3 -c \"for n in 'ab': print(open(f'plugins/{n}/README.md').read())\""):
            with self.subTest(command):
                self.assertTrue(self.names(command))

    def test_another_file_of_the_same_name_is_not_it(self) -> None:
        for command in ("cat plugins/b/README.md", "cat README.md", "echo README.md", "cat */README.md docs/*.md", "cat /README.md",
                        "cat plugins/c/README.md", "cd plugins/b && cat README.md", "for f in x y; do cat $f; done", "cat plugins/a", "ls ."):
            with self.subTest(command):
                self.assertFalse(self.names(command))

    def test_a_path_from_an_unknown_directory_is_it_when_its_end_fits(self) -> None:
        for command in ("cd \"$(git rev-parse --show-toplevel)\" && cat plugins/a/README.md", "cat ${TOP}/plugins/a/README.md",
                        "cat $(git rev-parse --show-toplevel)/plugins/a/README.md"):
            with self.subTest(command):
                self.assertTrue(self.names(command, cwd="docs"))
        self.assertTrue(self.names("cd $(mktemp -d) && cat README.md", cwd="plugins"))
        self.assertFalse(self.names("cd \"$(git rev-parse --show-toplevel)\" && cat plugins/b/README.md", cwd="docs"))

    def test_a_path_from_a_known_directory_is_not_it_when_nothing_is_there(self) -> None:
        self.assertFalse(self.names("cat README.md && ls \"$(pwd)\"", cwd="plugins"))
        self.assertFalse(self.names("cat plugins/a/README.md", cwd="docs"))

    def test_a_name_with_pattern_characters_is_read_as_it_is(self) -> None:
        page = write(self.root, "app/[id]/page.tsx")
        write(self.root, "app/i/page.tsx")
        self.assertTrue(names_any(tuple(command_paths("cat 'app/[id]/page.tsx'", self.root)), [page]))
        self.assertFalse(names_any(tuple(command_paths("cat app/i/page.tsx", self.root)), [page]))

    def test_a_path_through_a_link_is_the_file_it_leads_to(self) -> None:
        (self.root / "link").symlink_to(self.root / "plugins" / "a")
        self.assertTrue(self.names("cat link/README.md"))
        linked = self.root / "NOTES.md"
        linked.symlink_to(self.root / "README.md")
        self.assertTrue(names_any(tuple(command_paths("cat NOTES.md", self.root)), [linked]))


if __name__ == "__main__":
    unittest.main()
