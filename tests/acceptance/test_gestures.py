"""완료 기준 4: 0.1.3에서 되던 제스처와, 0.1.3에서 저장한 제스처·문장·선 색이 그대로 된다."""

import unittest

import live
from live import wait_until

START = (600, 300)


class DefaultGestures(unittest.TestCase):
    """처음부터 들어 있는 제스처 9개."""

    def setUp(self):
        self.tern = self.enterContext(live.running_tern())

    def tabs(self):
        """열린 탭의 수와 켜진 탭의 순서."""
        tabs = self.tern.state("tabs")
        return len(tabs), next(index for index, tab in enumerate(tabs, 1) if tab["active"])

    def expect_tabs(self, count, active):
        wait_until(lambda: self.tabs() == (count, active), f"탭 {count}개 중 {active}번째가 켜지는 것")

    def test_tabs(self):
        self.expect_tabs(1, 1)
        for strokes, count, active in [("RU", 2, 2), ("L", 2, 1), ("R", 2, 2), ("DR", 1, 1), ("LU", 2, 2)]:
            self.tern.draw(START, strokes)
            self.expect_tabs(count, active)

    def test_two_quick_strokes(self):
        self.tern.run("new_tab", "new_tab", "split_right")  # 나눈 탭에서는 칸을 찾은 뒤에 실행한다
        self.expect_tabs(3, 3)
        stroke = ("size 1200 700", "down 600 300", "move 560 300", "up")
        self.tern.feed(*stroke, *stroke)  # 앞 동작이 끝나기 전에 다음 획이 시작된다
        self.expect_tabs(3, 1)

    def test_conversation(self):
        chat = self.tern.open_omp("chat", 8)
        for strokes, number in [("U", 8), ("U", 7), ("U", 6), ("D", 7)]:
            self.tern.draw(START, strokes)
            wait_until(lambda: chat.current() == number, f"{strokes}로 {number}번 질문에 가는 것")
        self.tern.draw(START, "UDU")
        wait_until(chat.is_at_top, "맨 위로 가는 것")
        self.tern.draw(START, "DUD")
        wait_until(chat.is_at_bottom, "맨 아래로 가는 것")
        self.assertEqual([], [prompt for prompt in self.tern.model.prompts if "chat" in prompt])


class SavedBy013(unittest.TestCase):
    """0.1.3이 kv.json에 저장한 값을 그대로 읽는다."""

    SAVED = {
        "gestures": {"L": "new_tab", "R": False, "UR": {"message": "커밋해줘"}},
        "color": "#22c55e",
    }

    def setUp(self):
        self.tern = self.enterContext(live.running_tern(saved=self.SAVED))

    def hint(self, strokes):
        """놓기 전에 보이는 안내. 확인한 뒤 취소한다."""
        self.tern.draw(START, strokes, release=None)
        # 안내는 방향이 늘 때마다 다시 그려진다. 그은 방향이 모두 담길 때까지 기다린다
        arrows = strokes.translate(str.maketrans("LRUD", "←→↑↓")) + " "
        label = wait_until(lambda: (text := self.tern.text(".plugin-mount .label")).startswith(arrows) and text, f"{arrows}안내가 뜨는 것")
        self.tern.feed("cancel")
        wait_until(lambda: not self.tern.elements(".plugin-mount .label"), "안내가 사라지는 것")
        return label

    def test_hints(self):
        self.assertEqual("← New tab", self.hint("L"))
        self.assertEqual("→ no action", self.hint("R"))
        self.assertEqual("↑→ Send “커밋해줘”", self.hint("UR"))
        self.assertEqual("↓→ Close tab", self.hint("DR"))

    def test_line_color(self):
        self.tern.draw(START, "R", release=None)
        self.addCleanup(self.tern.feed, "cancel")
        self.assertTrue(wait_until(lambda: self.tern.elements('.plugin-mount path[stroke="#22c55e"]'), "저장한 색으로 선이 그려지는 것"))

    def test_changed_command(self):
        self.tern.draw(START, "L")
        wait_until(lambda: len(self.tern.state("tabs")) == 2, "바꿔 둔 ←가 새 탭을 여는 것")

    def test_message(self):
        self.tern.open_omp("chat", 1)
        self.tern.draw(START, "UR")
        wait_until(lambda: any(prompt.endswith("커밋해줘") for prompt in self.tern.model.prompts), "저장한 문장이 omp에 가는 것")


if __name__ == "__main__":
    unittest.main()
