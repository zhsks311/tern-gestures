"""완료 기준 1 (split-pane): 화면을 나눠 쓸 때, 긋기 시작한 자리의 칸이 움직이고 입력 위치도 그 칸으로 옮겨 온다."""

import time
import unittest

import live
from live import wait_until

LEFT, RIGHT = (300, 350), (900, 350)
TOP, BOTTOM = (600, 200), (600, 550)


class OmpBesideShell(unittest.TestCase):
    """왼쪽은 omp, 오른쪽은 셸이고 입력 위치는 오른쪽에 있다."""

    SAVED = {"gestures": {"UR": "scroll_top", "R": False}}

    def setUp(self):
        self.tern = self.enterContext(live.running_tern(saved=self.SAVED))
        self.omp = self.tern.focused()
        self.chat = self.tern.open_omp("chat", 8)
        self.tern.run("split_right")
        self.shell = wait_until(lambda: self.tern.focused() != self.omp and self.tern.focused(), "오른쪽 셸이 열리는 것")
        wait_until(lambda: self.chat.is_at_bottom(), "대화가 좁은 칸에 다시 그려지는 것")

    def expect_nothing_happened(self):
        time.sleep(1)  # 칸을 찾는 데 0.1초쯤 걸린다. 늦게 일어나는 일까지 본다
        self.assertEqual(self.shell, self.tern.focused())
        self.assertTrue(self.chat.is_at_bottom())

    def test_up_moves_the_conversation_under_the_stroke(self):
        for number in (8, 7):
            self.tern.draw(LEFT, "U")
            wait_until(lambda: self.chat.current() == number, f"왼쪽 대화가 {number}번 질문으로 가는 것")
            self.assertEqual(self.omp, self.tern.focused())

    def test_tern_command_runs_in_the_pane_under_the_stroke(self):
        self.tern.draw(LEFT, "UDU")
        wait_until(self.chat.is_at_top, "왼쪽 대화가 맨 위로 가는 것")
        self.assertEqual(self.omp, self.tern.focused())

    def test_stroke_that_crosses_into_the_next_pane(self):
        self.tern.draw((560, 350), "UR", step=100)
        wait_until(self.chat.is_at_top, "긋기 시작한 왼쪽 대화가 맨 위로 가는 것")
        self.assertEqual(self.omp, self.tern.focused())

    def test_cancelled_stroke(self):
        self.tern.draw(LEFT, "U", release="cancel")
        self.expect_nothing_happened()

    def test_stroke_without_an_action(self):
        for strokes in ("DRU", "R"):  # 등록하지 않은 것, 사용자가 비운 것
            self.tern.draw(LEFT, strokes)
            self.expect_nothing_happened()

    def test_stroke_from_the_tab_bar_acts_on_the_focused_pane(self):
        self.tern.run("previous_pane")
        wait_until(lambda: self.tern.focused() == self.omp, "입력 위치가 왼쪽으로 가는 것")
        self.tern.draw((900, 20), "DUD")
        self.tern.draw((900, 30), "UDU")
        wait_until(self.chat.is_at_top, "입력 위치가 있는 대화가 맨 위로 가는 것")
        self.assertEqual(self.omp, self.tern.focused())


class Layouts(unittest.TestCase):
    """칸을 어떻게 나눠도 그은 자리의 칸을 찾는다. 모두 셸이라, 입력 위치가 옮겨 오는 것으로 확인한다."""

    def setUp(self):
        self.tern = self.enterContext(live.running_tern())
        self.first = self.tern.focused()

    def open(self, action):
        """지금 칸을 나눠 새 칸을 열고 그 번호를 준다."""
        before = self.tern.focused()
        self.tern.run(action)
        return wait_until(lambda: self.tern.focused() != before and self.tern.focused(), "새 칸이 열리는 것")

    def expect(self, *places):
        """(자리, 칸)마다 그 자리에서 그으면 그 칸으로 입력 위치가 간다. 바로 앞과 다른 칸이어야 옮긴 것이 보인다."""
        for start, pane in places:
            self.assertNotEqual(pane, self.tern.focused())
            self.tern.draw(start, "U")
            wait_until(lambda: self.tern.focused() == pane, f"{start}에서 그으면 {pane}번 칸으로 가는 것", seconds=5)

    def test_side_by_side(self):
        right = self.open("split_right")
        self.expect((LEFT, self.first), (RIGHT, right), ((590, 350), self.first), ((610, 350), right))

    def test_stacked(self):
        bottom = self.open("split_down")
        self.expect((TOP, self.first), (BOTTOM, bottom))

    def test_split_twice(self):
        # 왼쪽 위 | 오른쪽 위
        # 왼쪽 아래 | 오른쪽 아래. 여는 순서와 놓인 순서가 다르고, 크기도 같지 않다.
        right_top = self.open("split_right")
        right_bottom = self.open("split_down")
        self.tern.run("size_pane:third")
        self.tern.run("previous_pane", "previous_pane")
        self.assertEqual(self.first, self.tern.focused())
        left_bottom = self.open("split_down")
        self.expect(
            ((300, 150), self.first),
            ((900, 420), right_top),
            ((300, 600), left_bottom),
            ((900, 600), right_bottom),
        )

    def test_swapped_panes(self):
        right = self.open("split_right")
        self.tern.run("move_pane:left")
        self.expect((RIGHT, self.first), (LEFT, right))

    def test_larger_interface_font(self):
        right_top = self.open("split_right")
        right_bottom = self.open("split_down")
        self.tern.ctl("font 20")
        self.expect((LEFT, self.first), ((900, 340), right_top), ((900, 420), right_bottom))

    def test_floating_panes(self):
        lower = self.open("split_right")
        upper = self.open("split_right")
        self.tern.ctl("pip float br")
        self.tern.run("previous_pane")
        wait_until(lambda: self.tern.focused() in (self.first, lower), "바탕 칸으로 돌아가는 것")

        def middle(pane):
            """떠 있는 칸의 가운데. Tern은 바탕(.tn-stage)에서 떨어진 거리로 알려 준다."""
            x, y, width, height = next(pip["rect"] for pip in self.tern.state("pips") if pip["id"] == pane)
            left, top = self.tern.elements(".tn-stage")[0][:2]
            return round(left + x + width / 2), round(top + y + height / 2)

        place = middle(upper)
        self.expect((place, upper), (LEFT, self.first), ((900, 200), lower))
        self.tern.ctl("pip stash-all")  # 옆으로 치운 칸은 자리를 차지하지 않는다
        self.expect((LEFT, self.first), (place, lower))
        self.tern.ctl("pip stash-all")
        self.tern.ctl("pip float br")  # 같은 모서리에 하나 더 띄우면 위아래로 쌓인다
        self.expect((middle(upper), upper), (LEFT, self.first), (middle(lower), lower))

    def test_zoomed_pane(self):
        self.open("split_right")
        zoomed = self.open("split_down")
        self.tern.run("zoom")
        wait_until(lambda: self.tern.state("tabs")[0]["zoomed"], "칸 하나를 크게 보는 것")
        self.tern.draw(LEFT, "U")  # 크게 보기 전에는 다른 칸이 있던 자리
        time.sleep(1)
        self.assertEqual(zoomed, self.tern.focused())
        self.assertTrue(self.tern.state("tabs")[0]["zoomed"])


if __name__ == "__main__":
    unittest.main()
