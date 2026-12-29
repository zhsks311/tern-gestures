"""완료 기준 1 (send-here): 문장은 긋기 시작한 칸의 omp에만 간다. 어느 칸인지 알 수 없거나 칸이 아니면 보내지 않고 이유를 알린다."""

import time
import unittest
from unittest import mock

import live
from live import wait_until

LEFT, RIGHT = (300, 350), (900, 350)
TAB_BAR = (900, 20)
SENTENCE = "커밋하고 푸시해줘"
SAVED = {"gestures": {"DL": {"message": SENTENCE}, "UR": {"message": SENTENCE}}}

OUTSIDE = "Start the stroke on the omp chat that should get it."
UNKNOWN = "Couldn't tell which pane the stroke started on. Click the omp chat and draw again."
NOT_READY = "It is sent only to an omp chat whose input box is empty."


class SendTest(unittest.TestCase):
    def start(self, **settings):
        self.tern = self.enterContext(live.running_tern(saved=SAVED, **settings))
        self.chats = {}  # 칸 번호 → 그 칸의 omp 대화

    def open_omp(self, name):
        pane = self.tern.focused()
        self.chats[pane] = self.tern.open_omp(name, 2)
        return pane

    def open(self, action):
        """지금 칸을 나누거나 새 탭을 열어 새 칸의 번호를 준다."""
        before = self.tern.focused()
        self.tern.run(action)
        return wait_until(lambda: self.tern.focused() != before and self.tern.focused(), "새 칸이 열리는 것")

    def focus(self, pane):
        for _ in range(8):
            if self.tern.focused() == pane:
                return
            self.tern.run("previous_pane")
            time.sleep(0.3)
        self.fail(f"{pane}번 칸으로 가지 못했다")

    def received(self):
        return {pane: chat.received() for pane, chat in self.chats.items()}

    def expect_sent(self, pane, start, strokes="DL", step=60):
        """start에서 그으면 문장이 pane의 omp에만 한 번 가고, 입력 위치도 그 칸으로 온다."""
        expected = self.received()
        expected[pane].append(SENTENCE)
        self.tern.draw(start, strokes, step=step)
        wait_until(lambda: self.received() != expected | {pane: expected[pane][:-1]}, f"{start}에서 그은 문장이 omp에 가는 것", seconds=5)
        time.sleep(1)  # 다른 칸에 늦게 가는 것까지 본다
        self.assertEqual(expected, self.received())
        self.assertEqual(pane, self.tern.focused())

    def expect_not_sent(self, start, reason, strokes="DL"):
        """start에서 그으면 문장이 어느 omp에도 가지 않고, 이유가 보이고, 입력 위치도 그대로다."""
        expected, focused = self.received(), self.tern.focused()
        self.tern.draw(start, strokes)
        wait_until(lambda: "The message was not sent" in self.tern.text(".toast"), "보내지 않았다는 알림이 뜨는 것", seconds=5)
        self.assertIn(reason, self.tern.text(".toast"))
        time.sleep(1)
        self.assertEqual(expected, self.received())
        self.assertEqual(focused, self.tern.focused())


class TwoConversations(SendTest):
    """omp 두 개가 나란히 있고 입력 위치는 오른쪽에 있다."""

    def setUp(self):
        self.start()
        self.left = self.open_omp("left")
        self.open("split_right")
        self.right = self.open_omp("right")

    def test_goes_to_the_conversation_under_the_stroke(self):
        self.expect_sent(self.left, LEFT)
        self.expect_sent(self.right, RIGHT)
        self.expect_sent(self.right, RIGHT)

    def test_stroke_that_crosses_into_the_next_pane(self):
        self.expect_sent(self.left, (560, 350), "UR", step=100)

    def test_larger_interface_font(self):
        self.tern.ctl("font 20")
        self.expect_sent(self.left, (580, 600))

    def test_cancelled_stroke(self):
        self.tern.draw(LEFT, "DL", release="cancel")
        time.sleep(1)
        self.assertEqual({self.left: [], self.right: []}, self.received())
        self.assertEqual(self.right, self.tern.focused())

    def test_stroke_from_the_tab_bar(self):
        self.expect_not_sent(TAB_BAR, OUTSIDE)

    def test_conversation_with_a_draft(self):
        self.focus(self.left)
        self.tern.ctl('type "unfinished"')
        self.focus(self.right)
        self.expect_not_sent(LEFT, NOT_READY)
        self.assertIn("unfinished", self.tern.text(f"{self.chats[self.left].pane} .sf-dock"))

    def test_zoomed_pane(self):
        self.focus(self.left)
        self.tern.run("zoom")
        wait_until(lambda: self.tern.state("tabs")[0]["zoomed"], "칸 하나를 크게 보는 것")
        self.expect_sent(self.left, RIGHT)  # 크게 보기 전에는 오른쪽 대화가 있던 자리
        self.expect_not_sent(TAB_BAR, OUTSIDE)
        self.assertTrue(self.tern.state("tabs")[0]["zoomed"])


class OneConversation(SendTest):
    """칸이 하나뿐인 탭."""

    def setUp(self):
        self.start()
        self.chat = self.open_omp("chat")

    def test_only_strokes_on_the_conversation_are_sent(self):
        self.expect_sent(self.chat, LEFT)
        self.expect_not_sent(TAB_BAR, OUTSIDE)

    def test_pane_brought_up_from_another_tab(self):
        """다른 탭에서 답을 기다리는 칸을 Tern이 가운데에 띄우면, 가려진 칸이 아니라 띄운 칸에 간다."""
        self.open("new_tab")
        waiting = self.open_omp("waiting")
        self.tern.ctl('alert waiting "question"')
        self.tern.run("previous_tab")
        wait_until(lambda: self.tern.focused() == self.chat, "앞 탭으로 가는 것")
        self.tern.run("peek_next_waiting")
        wait_until(lambda: self.tern.elements(".tn-pane.summoned"), "기다리는 칸이 가운데 뜨는 것")
        time.sleep(0.5)  # 뜨는 움직임이 끝나기를 기다린다
        self.expect_not_sent((20, 60), OUTSIDE)  # 띄운 칸의 바깥. 뒤에 있는 대화가 어둡게 보인다
        self.expect_sent(waiting, (600, 350))


class Layouts(SendTest):
    """칸을 나누고 띄운 여러 모양."""

    def setUp(self):
        self.start()
        self.first = self.open_omp("first")

    def test_split_twice(self):
        # first | right
        #       | shell
        self.open("split_right")
        right = self.open_omp("right")
        self.open("split_down")
        self.expect_not_sent((900, 600), NOT_READY)  # 셸
        self.expect_sent(self.first, LEFT)
        self.expect_sent(right, (900, 200))
        self.expect_not_sent((900, 600), NOT_READY)

    def float_omp(self, name):
        self.focus(self.first)
        self.open("split_right")
        pane = self.open_omp(name)
        self.tern.ctl("pip float br")
        return pane

    def drawn(self, pane):
        return self.tern.elements(self.chats[pane].pane)[0]

    def on_top(self, x, y):
        """(x, y)에서 맨 앞에 그려진 omp의 칸 번호."""
        nth = self.tern.ctl(f"pick {x} {y}")["nth"].split(">")
        return next((pane for pane, chat in self.chats.items() if chat.pane.split(">")[-1] in nth), None)

    def test_floating_panes(self):
        floats = [self.float_omp(name) for name in ("one", "two")]  # 같은 모서리에 위아래로 놓인다
        for pane in floats:
            self.focus(self.first)
            time.sleep(1)
            x, y, width, height = self.drawn(pane)
            self.expect_sent(pane, (round(x + width / 2), round(y + height / 2)))
        self.expect_sent(self.first, LEFT)

    def test_stacked_floating_panes(self):
        floats = [self.float_omp(name) for name in ("one", "two", "three")]  # 자리가 모자라 한곳에 겹쳐 쌓인다
        self.focus(self.first)
        time.sleep(1)
        x, y, width, _ = min(map(self.drawn, floats), key=lambda rect: rect[1])
        self.assertTrue(self.tern.elements(".tn-pane.pip-peek"))
        self.expect_not_sent((round(x + width / 2), round(y + 4)), UNKNOWN)  # 뒤에 깔린 칸의 끝
        reached = set()
        for pane in floats:  # 포인터를 올리면 펼쳐진다. 펼친 칸끼리도 조금 겹친다
            for edge in (20, -20):
                self.focus(self.first)
                time.sleep(1)
                self.tern.ctl("pip fan")
                time.sleep(1)
                x, y, width, height = self.drawn(pane)
                place = round(x + width / 2), round(y + (edge if edge > 0 else height + edge))
                reached.add(self.on_top(*place))
                self.expect_sent(self.on_top(*place), place)
        self.assertEqual(set(floats), reached)


class SilentTern(SendTest):
    """Tern이 창 명령에 답하지 않아 어느 칸인지 알 수 없다."""

    def test_nothing_is_sent(self):
        install = live.install_plugin

        def install_without_ctl():
            install()
            ctl = live.HOME / "cfg/plugins/gestures/ctl.luau"
            code = ctl.read_text("utf-8")
            assert '"tern", "ctl"' in code
            ctl.write_text(code.replace('"tern", "ctl"', '"tern", "no-such-command"'), "utf-8")

        with mock.patch.object(live, "install_plugin", install_without_ctl):
            self.start()
        self.open_omp("left")
        self.open("split_right")
        self.open_omp("right")
        self.expect_not_sent(LEFT, UNKNOWN)
        self.expect_not_sent(RIGHT, UNKNOWN)


if __name__ == "__main__":
    unittest.main()
