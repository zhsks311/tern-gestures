"""완료 기준 1 (send-here): 문장은 긋기 시작한 칸의 omp에만 간다. 어느 칸인지 알 수 없거나 칸이 아니면 보내지 않고 이유를 알린다."""

import re
import shutil
import socket
import threading
import time
import unittest
from contextlib import contextmanager
from pathlib import Path
from unittest import mock

import live
from live import wait_until

LEFT, RIGHT = (300, 350), (900, 350)
TAB_BAR = (900, 20)
SENTENCE, OTHER = "커밋하고 푸시해줘", "테스트를 돌려줘"
MESSAGES = {"DL": SENTENCE, "UR": OTHER}
SAVED = {"gestures": {"UL": "close_pane"} | {strokes: {"message": message} for strokes, message in MESSAGES.items()}}

OUTSIDE = "Start the stroke on the omp chat that should get it."
UNKNOWN = "Couldn't tell which pane the stroke started on. Click the omp chat and draw again."
NOT_READY = "It is sent only to an omp chat whose input box is empty."


class SendTest(unittest.TestCase):
    def start(self, replace_ctl=None, **settings):
        """replace_ctl(플러그인 폴더)로 시험용으로 설치한 플러그인의 ctl.luau를 바꿀 수 있다."""
        install = live.install_plugin

        def install_and_replace():
            install()
            if replace_ctl:
                replace_ctl(live.HOME / "cfg/plugins/gestures")

        with mock.patch.object(live, "install_plugin", install_and_replace):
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

    def drawn(self, pane):
        return self.tern.elements(self.chats[pane].pane)[0]

    def on_top(self, x, y):
        """(x, y)에서 맨 앞에 그려진 omp의 칸 번호."""
        nth = self.tern.ctl(f"pick {x} {y}")["nth"].split(">")
        return next((pane for pane, chat in self.chats.items() if chat.pane.split(">")[-1] in nth), None)

    def toast(self):
        return self.tern.text(".toast")

    def delivered(self):
        """omp마다 받은 문장, 그리고 입력창이나 대기열에 있는 문장. None은 어느 대화인지 모르는 요청이다."""
        found = {None: [texts for texts in self.tern.model.requests if not any(texts[0].endswith(f"{chat.name} 1") for chat in self.chats.values())]}
        for pane, chat in self.chats.items():
            dock = self.tern.text(f"{chat.pane} .sf-dock")
            found[pane] = chat.received(), {message: dock.count(message) for message in MESSAGES.values()}
        return found

    @contextmanager
    def expect(self, sent=(), reason=None, queued=False):
        """안에서 그은 획의 결과를 모든 omp에서 본다. sent는 (칸, 문장)의 목록이다. reason이 있으면 보내지 않았다는 알림이 떠야 한다."""
        wait_until(lambda: not self.toast(), "앞 획의 알림이 사라지는 것")
        before = expected = self.delivered()
        for pane, message in sent:
            received, waiting = expected[pane]
            after = (received, waiting | {message: waiting[message] + 1}) if queued else (received + [message], waiting)
            expected = expected | {pane: after}
        yield
        wait_until(lambda: self.toast() if reason else self.delivered() != before, "획의 결과가 나오는 것", seconds=8)
        time.sleep(1)  # 다른 칸에 늦게 가는 것까지 본다
        toast = self.toast()
        self.assertEqual(expected, self.delivered())
        if reason:
            self.assertIn("The message was not sent", toast)
            self.assertIn(reason, toast)
        else:
            self.assertEqual("", toast)

    def expect_sent(self, pane, start, strokes="DL", step=60, queued=False):
        """start에서 그으면 문장이 pane의 omp에만 한 번 가고, 입력 위치도 그 칸으로 온다."""
        with self.expect(sent=[(pane, MESSAGES[strokes])], queued=queued):
            self.tern.draw(start, strokes, step=step)
        self.assertEqual(pane, self.tern.focused())

    def rewind(self, focused):
        """명령(↑↓↑, 맨 위로)이 어느 칸에서 실행됐는지 보이게 모든 대화를 맨 아래로 내리고, 입력 위치를 focused에 둔다."""
        for pane, chat in self.chats.items():
            self.focus(pane)
            self.tern.run("scroll_bottom")
            wait_until(chat.is_at_bottom, "대화의 맨 아래로 가는 것")
        self.focus(focused)

    def expect_top(self, target):
        """target의 대화만 맨 위로 가고 입력 위치도 그 칸으로 온다."""
        wait_until(lambda: any(chat.is_at_top() for chat in self.chats.values()), "대화 하나가 맨 위로 가는 것", seconds=8)
        time.sleep(0.5)
        self.assertEqual([target], [pane for pane, chat in self.chats.items() if chat.is_at_top()])
        self.assertEqual(target, self.tern.focused())

    def middle(self, pane):
        x, y, width, height = self.drawn(pane)
        return round(x + width / 2), round(y + height / 2)

    def settle(self):
        """움직임이 끝나 칸이 같은 자리에 두 번 이어 그려지기를 기다린다."""
        seen = []

        def is_still():
            seen.append(self.tern.ctl("dump .tn-stage, .tn-stage>.tn-pane:not(.off)")["elements"])
            return len(seen) > 1 and seen[-1] == seen[-2]

        wait_until(is_still, "화면의 움직임이 끝나는 것")

    def summon(self, pane):
        """다른 탭에서 답을 기다리는 칸을 가운데에 띄워 맨 앞에 둔다."""
        for _ in range(3):
            self.tern.run("peek_next_waiting")
            time.sleep(0.2)
            if self.tern.focused() == pane:
                break
        wait_until(lambda: self.tern.focused() == pane and self.tern.elements(".tn-pane.on.summoned"), "기다리는 칸이 맨 앞에 뜨는 것")
        self.settle()

    def dismiss(self, focused):
        """띄운 칸을 모두 내려 입력 위치가 focused로 돌아오게 한다."""
        self.tern.ctl("key Escape")
        wait_until(lambda: self.tern.focused() == focused or self.tern.ctl("key Escape") and False, "띄운 칸이 내려가는 것")
        self.settle()

    def expect_not_sent(self, start, reason, strokes="DL"):
        """start에서 그으면 문장이 어느 omp에도 가지 않고, 이유가 보이고, 입력 위치도 그대로다."""
        focused = self.tern.focused()
        with self.expect(reason=reason):
            self.tern.draw(start, strokes)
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
        self.assertEqual({self.left: [], self.right: []}, {pane: chat.received() for pane, chat in self.chats.items()})
        self.assertEqual("", self.toast())
        self.assertEqual(self.right, self.tern.focused())

    def test_stroke_from_the_tab_bar(self):
        self.expect_not_sent(TAB_BAR, OUTSIDE)

    def test_stroke_from_the_divider(self):
        self.expect_not_sent((602, 350), OUTSIDE)

    def test_stroke_close_to_the_divider(self):
        """나눈 선(x=600)에서 12px 안이면 어느 쪽에서 그었는지 모르는 것으로 보고, 그 밖이면 보낸다."""
        self.expect_not_sent((590, 350), UNKNOWN)
        self.expect_not_sent((610, 350), UNKNOWN)
        self.expect_sent(self.left, (587, 350))
        self.expect_sent(self.right, (613, 350))

    def test_busy_conversations(self):
        """omp가 답하는 중이면 문장은 그 omp의 대기열에 들어가고, 답이 끝나면 그 omp에만 간다."""
        self.tern.model.may_answer.clear()
        for pane, start in ((self.left, LEFT), (self.right, RIGHT)):
            self.expect_sent(pane, start)
        self.expect_sent(self.left, LEFT, "UR", queued=True)
        self.expect_sent(self.right, RIGHT, queued=True)
        self.tern.model.may_answer.set()
        idle = {SENTENCE: 0, OTHER: 0}
        done = {None: [], self.left: ([SENTENCE, OTHER], idle), self.right: ([SENTENCE, SENTENCE], idle)}
        wait_until(lambda: self.delivered() == done, "대기하던 문장이 그 omp에 가는 것")

    def test_two_strokes_in_a_row(self):
        """앞 획의 칸을 찾는 동안 다른 칸에서 다른 문장을 그어도 섞이지 않는다."""
        for _ in range(3):
            with self.expect(sent=[(self.left, SENTENCE), (self.right, OTHER)]):
                self.tern.feed(*self.tern.stroke(LEFT, "DL"), "up", *self.tern.stroke(RIGHT, "UR"), "up")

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

    def test_commands_run_in_the_pane_under_the_stroke(self):
        """입력 위치가 그 칸에 있든 없든 같다."""
        second = self.float_omp("second")
        self.tern.ctl("pip dock right")
        floating = self.float_omp("floating")
        time.sleep(1)
        for target, start, before in (
            (self.first, (200, 200), self.first),
            (floating, self.middle(floating), floating),
            (floating, self.middle(floating), second),
            (second, (900, 150), floating),
        ):
            with self.subTest(target=self.chats[target].name, before=self.chats[before].name):
                self.rewind(before)
                self.tern.draw(start, "UDU")
                self.expect_top(target)

    def test_command_on_a_pane_brought_up_from_another_tab(self):
        self.open("new_tab")
        waiting = self.open_omp("waiting")
        self.open("split_right")  # 칸이 하나뿐인 탭에서 온 칸이면 플러그인이 칸을 찾지 않는다
        self.focus(waiting)
        self.tern.ctl('alert waiting "question"')
        self.tern.run("previous_tab")
        wait_until(lambda: self.tern.focused() == self.first, "앞 탭으로 가는 것")
        self.summon(waiting)
        self.tern.draw((600, 350), "UDU")
        self.expect_top(waiting)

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
        def ask_nothing(plugin):
            ctl = plugin / "ctl.luau"
            code = ctl.read_text("utf-8")
            assert '"tern", "ctl"' in code
            ctl.write_text(code.replace('"tern", "ctl"', '"tern", "no-such-command"'), "utf-8")

        self.start(ask_nothing)
        self.open_omp("left")
        self.open("split_right")
        self.open_omp("right")
        self.expect_not_sent(LEFT, UNKNOWN)
        self.expect_not_sent(RIGHT, UNKNOWN)


class HeldTern(SendTest):
    """Tern의 답을 정해 둔 단계에서 붙잡고, 그사이 화면을 바꾼다. 단계의 이름은 hold.luau에 있다.

    플러그인은 pick-1과 dump-1로 화면을 읽고, dump-2로 다시 읽어 확인한다. 떠 있는 칸이면 state-1과 state-3도 견준다(state-2는 명령을 실행할 칸을 찾는 데 쓴다)."""

    CONSTANTS = {}  # panes.luau의 상수를 시험용 값으로 바꾼다

    def setUp(self):
        def hold_ctl(plugin):
            (plugin / "ctl.luau").rename(plugin / "real_ctl.luau")
            shutil.copy(Path(__file__).with_name("hold.luau"), plugin / "ctl.luau")
            self.change_plugin(plugin)
            panes = plugin / "panes.luau"
            code = panes.read_text("utf-8")
            for name, value in self.CONSTANTS.items():
                code, count = re.subn(rf"^local {name} = [\d.]+$", f"local {name} = {value}", code, flags=re.MULTILINE)
                assert count == 1, name
            panes.write_text(code, "utf-8")

        self.start(hold_ctl)
        self.left = self.open_omp("left")
        self.open("split_right")
        self.right = self.open_omp("right")

    def change_plugin(self, plugin):
        pass

    def next_stroke(self, **steps):
        """다음 획의 단계를 둘 폴더를 만든다. 획마다 따로라서, 앞 획을 붙잡은 채 그은 획은 붙잡히지 않는다."""
        folder = live.DATA / "hold" / str(time.monotonic_ns())
        folder.mkdir(parents=True)
        for step, text in steps.items():
            (folder / step).write_text(text)
        (folder.parent / "round").write_text(folder.name)
        return folder

    def draw_until(self, *steps, start=LEFT, strokes="DL", release="up"):
        """start에서 긋고, 플러그인이 steps에 모두 닿아 붙잡힐 때까지 기다린다."""
        self.held = self.next_stroke(**dict.fromkeys(steps, ""))
        self.tern.draw(start, strokes, release=release)
        for step in steps:
            wait_until((self.held / f"{step}.held").exists, f"{step}에서 붙잡히는 것", seconds=8)

    def move_on(self, step, until=None):
        """draw_until로 붙잡은 획을 step에서 놓아 준다. until이 있으면 그 단계에서 다시 붙잡는다."""
        if until:
            (self.held / until).touch()
        (self.held / step).unlink()
        if until:
            wait_until((self.held / f"{until}.held").exists, f"{until}에서 붙잡히는 것", seconds=8)

    def read(self, *calls):
        """부르기 전에 붙잡아 둔 창 명령이 지금 화면을 읽게 하고, 답은 넘기지 않고 붙잡아 둔다."""
        for call in calls:
            self.move_on(f"{call}-ask", until=f"{call}-answer")

    def answer(self, *calls, then=()):
        """read로 붙잡아 둔 답을 플러그인에 넘긴다. 플러그인이 이어서 묻는 then은 화면을 읽기 전에 붙잡는다."""
        for call in then:
            (self.held / f"{call}-ask").touch()
        for call in calls:
            (self.held / f"{call}-answer").unlink()
        for call in calls:
            wait_until((self.held / f"{call}.done").exists, f"{call}의 답을 넘기는 것", seconds=8)
        for call in then:
            wait_until((self.held / f"{call}-ask.held").exists, f"{call}에서 붙잡히는 것", seconds=8)

    def is_left_of(self, a, b):
        return self.tern.elements(self.chats[a].pane)[0][0] < self.tern.elements(self.chats[b].pane)[0][0]


class SlowTern(HeldTern):
    """칸을 찾는 동안 화면이 바뀌거나 답이 늦다."""

    def test_late_confirmation(self):
        """처음 본 것은 제때 읽었고 확인만 늦었다. 화면이 그대로면 늦게라도 그 칸에 간다."""
        for start, pane in ((LEFT, self.left), (RIGHT, self.right)):
            with self.expect(sent=[(pane, SENTENCE)]):
                self.draw_until("dump-2-ask", start=start)
                time.sleep(1)
                self.move_on("dump-2-ask")

    def test_late_first_look(self):
        """긋기 시작한 순간의 화면이었는지 알 수 없을 만큼 늦게 읽었다."""
        for step in ("pick-1-ask", "pick-1-answer", "dump-1-ask", "dump-1-answer"):
            with self.subTest(step), self.expect(reason=UNKNOWN):
                self.draw_until(step)
                time.sleep(0.6)
                self.move_on(step)

    def test_focus_moves(self):
        # 입력 위치가 갔다 돌아온다. 자리를 짚는 동안만 왼쪽 칸에 있고, 답을 받을 때는 오른쪽 칸에 있다.
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask")
            self.focus(self.left)
            self.move_on("pick-1-ask", until="pick-1-answer")
            self.focus(self.right)
            self.move_on("pick-1-answer")
        self.assertEqual(self.right, self.tern.focused())
        for back in (False, True):
            self.focus(self.right)
            with self.subTest(back=back), self.expect(sent=[(self.left, SENTENCE)]):
                self.draw_until("dump-2-ask")
                self.focus(self.left)
                if back:
                    self.focus(self.right)
                self.move_on("dump-2-ask")
            self.assertEqual(self.left, self.tern.focused())

    def test_command_runs_under_the_stroke_when_focus_moves(self):
        """명령은 찾는 동안 입력 위치만 옮겨졌으면 그은 칸에서 실행한다. 그은 칸에 처음부터 입력 위치가 있었어도 같다."""
        self.focus(self.right)
        shell = self.open("split_down")
        for target, start, before, after in (
            (self.left, LEFT, shell, self.right),
            (self.right, (900, 200), self.right, self.left),
        ):
            for step in ("pick-1-ask", "pick-1-answer"):
                with self.subTest(target=self.chats[target].name, step=step):
                    self.rewind(before)
                    self.draw_until(step, start=start, strokes="UDU")
                    self.focus(after)
                    self.move_on(step)
                    self.expect_top(target)

    def test_command_runs_under_the_stroke_when_focus_comes_back(self):
        """자리를 짚는 동안만 입력 위치가 그은 칸에 있고, 답을 받을 때는 원래 칸에 돌아와 있어도 그은 칸에서 실행한다."""
        self.tern.ctl("reduce-motion on")

        def expect_stroke_pane(target, start, before):
            self.rewind(before)
            self.settle()
            self.draw_until("pick-1-ask", "dump-1-ask", start=start, strokes="UDU")
            self.read("dump-1")
            self.focus(target)
            self.read("pick-1")
            self.focus(before)
            self.settle()
            self.answer("pick-1", "dump-1")
            self.expect_top(target)

        with self.subTest("side by side"):
            expect_stroke_pane(self.left, LEFT, self.right)
        self.focus(self.right)
        self.tern.ctl("pip float br")
        self.focus(self.left)
        self.settle()
        with self.subTest("floating"):
            expect_stroke_pane(self.right, self.middle(self.right), self.left)

    def test_panes_swap_places(self):
        with self.expect(reason=UNKNOWN):
            self.draw_until("dump-2-ask")
            self.focus(self.right)
            self.tern.run("move_pane:left")
            wait_until(lambda: self.is_left_of(self.right, self.left), "두 칸이 자리를 바꾸는 것")
            self.move_on("dump-2-ask")
        # 바뀐 자리에서 다시 긋고, 확인하는 화면만 자리가 바뀐 동안 읽는다
        with self.expect(reason=UNKNOWN):
            self.draw_until("dump-2-ask")
            self.tern.run("move_pane:right")
            wait_until(lambda: self.is_left_of(self.left, self.right), "두 칸이 자리를 바꾸는 것")
            self.move_on("dump-2-ask", until="dump-2-answer")
            self.tern.run("move_pane:left")
            wait_until(lambda: self.is_left_of(self.right, self.left), "두 칸이 제자리로 오는 것")
            self.move_on("dump-2-answer")
        self.expect_sent(self.right, LEFT)

    def test_tab_changes(self):
        self.open("new_tab")
        other_left = self.open_omp("other")
        self.open("split_right")
        self.open_omp("another")
        self.tern.run("previous_tab")
        wait_until(lambda: self.tern.focused() == self.right, "앞 탭으로 가는 것")

        def go(action, pane):
            self.tern.run(action)
            wait_until(lambda: self.tern.focused() == pane, "탭이 바뀌는 것")

        another = next(reversed(self.chats))
        with self.expect(reason=UNKNOWN):  # 다른 탭으로 가서 머문다
            self.draw_until("dump-2-ask")
            go("next_tab", another)
            self.move_on("dump-2-ask")
        go("previous_tab", self.right)
        with self.expect(reason=UNKNOWN):  # 다른 탭에 있는 동안 화면을 읽고 돌아온다
            self.draw_until("dump-2-ask")
            go("next_tab", another)
            self.move_on("dump-2-ask", until="dump-2-answer")
            go("previous_tab", self.right)
            self.move_on("dump-2-answer")
        with self.expect(reason=UNKNOWN):  # 칸을 찾은 뒤, 놓기 전에 다른 탭으로 간다
            self.tern.draw(LEFT, "DL", release=None)
            time.sleep(1)
            go("next_tab", another)
            self.tern.feed("up")
        self.assertEqual(another, self.tern.focused())
        self.expect_sent(other_left, LEFT)

    def test_target_closes(self):
        with self.expect(reason=UNKNOWN):
            self.draw_until("dump-2-ask")
            self.focus(self.left)
            self.tern.ctl("close")
            wait_until(lambda: self.tern.focused() == self.right, "왼쪽 칸이 닫히는 것")
            self.move_on("dump-2-ask")
        self.expect_sent(self.right, LEFT)

    def test_target_closes_before_release(self):
        with self.expect(reason=UNKNOWN):
            self.tern.draw(LEFT, "DL", release=None)
            time.sleep(1)
            self.focus(self.left)
            self.tern.ctl("close")
            wait_until(lambda: self.tern.focused() == self.right, "왼쪽 칸이 닫히는 것")
            self.tern.feed("up")

    def resize(self, width):
        self.tern.ctl(f"resize {width} 700")
        wait_until(lambda: self.tern.state("viewport")[0] == width, "창 크기가 바뀌는 것")

    def test_window_resized(self):
        place = (520, 350)  # 창 너비가 1200이면 왼쪽, 900이면 오른쪽 칸이다
        with self.expect(reason=UNKNOWN):  # 긋기 시작한 직후, 처음 읽기 전에 바뀐다
            self.resize(900)
            self.tern.draw(place, "DL")
        self.resize(1200)
        with self.expect(reason=UNKNOWN):  # 확인하기 전에 바뀐다
            self.draw_until("dump-2-ask", start=place)
            self.resize(900)
            self.move_on("dump-2-ask")
        self.resize(1200)
        with self.expect(reason=UNKNOWN):  # 바뀐 동안 확인하고 돌아온다
            self.draw_until("dump-2-ask", start=place)
            self.resize(900)
            self.move_on("dump-2-ask", until="dump-2-answer")
            self.resize(1200)
            self.move_on("dump-2-answer")
        self.expect_sent(self.left, place)

    def test_divider_moves(self):
        with self.expect(reason=UNKNOWN):
            self.draw_until("dump-2-ask", start=(520, 350))
            self.tern.run("size_pane:third")
            time.sleep(1)
            self.move_on("dump-2-ask")

    def open_palette(self):
        self.tern.run("palette")
        wait_until(lambda: "#pal" in self.tern.ctl("pick 600 250")["path"], "명령 팔레트가 열리는 것")

    def close_palette(self):
        self.tern.ctl("key Escape")
        wait_until(lambda: "#pal" not in self.tern.ctl("pick 600 250")["path"], "명령 팔레트가 닫히는 것")

    def test_stroke_from_the_palette(self):
        """팔레트 위에서 긋기 시작했으면, 놓기 전에 팔레트가 닫혀도 그 뒤의 omp에 가지 않는다."""
        for close_left in (False, True):  # 칸이 둘일 때와 하나일 때
            if close_left:
                self.focus(self.left)
                self.tern.ctl("close")
                wait_until(lambda: self.tern.focused() == self.right, "왼쪽 칸이 닫히는 것")
            self.open_palette()
            with self.subTest(close_left=close_left), self.expect(reason=OUTSIDE):
                self.tern.draw((400, 250), "DL", release=None)
                time.sleep(0.5)
                self.close_palette()
                self.tern.feed("up")
            self.open_palette()
            with self.subTest(close_left=close_left, late=True), self.expect(reason=UNKNOWN):  # 읽기 전에 닫힌다
                self.draw_until("pick-1-ask", start=(400, 250), release=None)
                self.close_palette()
                time.sleep(0.5)
                self.move_on("pick-1-ask")
                self.tern.feed("up")
        self.expect_sent(self.right, LEFT)

    def test_floating_panes_move(self):
        self.tern.ctl("pip float br")
        self.focus(self.left)
        self.open("split_right")
        other = self.open_omp("other")
        self.tern.ctl("pip float tr")
        self.focus(self.left)
        time.sleep(1)

        def middle(pane):
            x, y, width, height = self.tern.elements(self.chats[pane].pane)[0]
            return round(x + width / 2), round(y + height / 2)

        def swap(right_corner, other_corner):
            self.tern.ctl(f'pip corner "#1" {right_corner}')
            self.tern.ctl(f'pip corner "#2" {other_corner}')
            time.sleep(1)

        place = middle(self.right)
        self.expect_sent(self.right, place)
        self.focus(self.left)
        time.sleep(1)
        with self.expect(reason=UNKNOWN):  # 짚은 뒤 두 칸이 자리를 바꾼다
            self.draw_until("state-3-ask", start=place)
            swap("tr", "br")
            self.move_on("state-3-ask")
        self.expect_sent(other, place)
        self.focus(self.left)
        time.sleep(1)
        with self.expect(reason=UNKNOWN):  # 자리가 바뀐 동안 칸 번호를 읽고 돌아온다
            self.draw_until("state-3-ask", start=place)
            time.sleep(0.5)  # 함께 묻는 dump-2는 자리가 바뀌기 전에 읽는다
            swap("br", "tr")
            self.move_on("state-3-ask", until="state-3-answer")
            swap("tr", "br")
            self.move_on("state-3-answer")


class StrokesInARow(HeldTern):
    """이어 그은 획의 동작은 그은 순서대로 실행된다. 앞 획의 칸 찾기를 붙잡아 뒤 획의 칸 찾기가 먼저 끝나게 한다."""

    def tabs(self):
        """탭마다 켜져 있는가."""
        return [tab["active"] for tab in self.tern.state("tabs")]

    def draw_behind(self, strokes, start=LEFT, last=("dump-2",), slowly=False):
        """붙잡힌 획의 뒤에 긋고, 이 획의 칸 찾기가 끝나고 줄에 설 때까지 기다린다. last는 이 획이 마지막으로 묻는 창 명령이다.

        slowly면 칸을 다 찾은 뒤에 놓는다."""
        folder = self.next_stroke()
        self.tern.draw(start, strokes, release=None if slowly else "up")
        for call in last:
            wait_until((folder / f"{call}.done").exists, f"뒤 획이 {call}의 답까지 받는 것", seconds=4)
        if slowly:
            self.tern.feed("up")
        wait_until(lambda: not self.tern.elements(".trail"), "뒤 획을 놓는 것", seconds=4)

    def expect_new_tab_then_previous(self):
        wait_until(lambda: len(self.tabs()) == 2, "새 탭이 열리는 것")
        time.sleep(0.5)
        self.assertEqual([True, False], self.tabs())  # 순서가 바뀌면 새 탭이 켜져 있다

    def test_two_commands(self):
        self.draw_until("pick-1-answer", strokes="RU")
        self.draw_behind("L")
        self.assertEqual([True], self.tabs())
        self.move_on("pick-1-answer")
        self.expect_new_tab_then_previous()

    def test_messages(self):
        """뒤 문장의 칸을 먼저 찾아도, 문장마다 자기가 그은 칸에 그은 순서대로 간다."""
        with self.expect(sent=[(self.left, SENTENCE), (self.left, OTHER), (self.left, SENTENCE), (self.right, OTHER)]):
            before = self.delivered()
            self.draw_until("dump-2-answer")
            self.draw_behind("UR")  # 같은 omp에 이어 보낸다. Tern은 앞 문장의 일이 시작되기 전에는 다음 문장을 받지 않는다
            self.draw_behind("DL")
            self.draw_behind("UR", start=RIGHT, slowly=True)
            self.assertEqual(before, self.delivered())
            self.move_on("dump-2-answer")

    def test_first_lookup_is_never_answered(self):
        """앞 획의 창 명령에 아무도 답하지 않으면, 제한 시간이 지난 뒤 순서대로 실행된다."""
        with socket.create_server(("127.0.0.1", 0)) as nobody:
            nobody.settimeout(8)
            self.next_stroke(**{"pick-1-nobody": str(nobody.getsockname()[1])})
            self.tern.draw(LEFT, "RU")
            with nobody.accept()[0]:
                self.draw_behind("L")
                self.assertEqual([True], self.tabs())
                self.expect_new_tab_then_previous()

    def test_message_then_command(self):
        for name, pane in (("two panes", self.left), ("one pane", None)):  # 칸이 하나뿐인 탭의 명령은 칸을 찾지 않는다
            pane = pane or self.open_omp("alone")
            before = self.tabs()
            with self.subTest(name), self.expect(sent=[(pane, SENTENCE)]):
                self.draw_until("dump-2-ask")
                self.draw_behind("RU")
                self.assertEqual(before, self.tabs())
                self.move_on("dump-2-ask")
            self.assertEqual([False] * len(before) + [True], self.tabs())

    def test_command_then_message(self):
        with self.expect(sent=[(self.left, SENTENCE)]):
            self.draw_until("pick-1-answer", start=RIGHT, strokes="UDU")
            self.draw_behind("DL")
            self.assertEqual([], self.chats[self.left].received())
            self.move_on("pick-1-answer")
        self.assertTrue(self.chats[self.right].is_at_top())
        self.assertEqual(self.left, self.tern.focused())

    def test_message_behind_a_command_that_leaves_the_tab(self):
        self.open("new_tab")
        other = self.open_omp("other")
        self.tern.run("previous_tab")
        wait_until(lambda: self.tern.focused() == self.right, "앞 탭으로 가는 것")
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-answer", strokes="R")
            self.draw_behind("DL")
            self.move_on("pick-1-answer")
        self.assertEqual(other, self.tern.focused())

    def test_message_behind_a_command_that_closes_the_pane(self):
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-answer", strokes="UL")
            self.draw_behind("DL")
            self.move_on("pick-1-answer")
        self.assertEqual(self.right, self.tern.focused())

    def test_message_behind_a_command_that_asks_first(self):
        """닫기 전에 늘 묻게 해 두었으면, 답하기 전에는 칸이 그대로 있어 그 칸에 간다."""
        self.tern.ctl("confirm-close always")
        with self.expect(sent=[(self.left, SENTENCE)]):
            self.draw_until("pick-1-answer", strokes="UL")
            self.draw_behind("DL")
            self.move_on("pick-1-answer")
            wait_until(lambda: self.tern.elements(".mdl-layer.alert"), "닫을지 묻는 창이 뜨는 것")

    def wait_while(self, change, start, now_there, **stroke):
        """칸을 확인한 문장이 앞 명령을 기다리는 동안 change로 화면을 바꿔, start에 now_there의 omp가 오게 한다."""
        self.draw_until("pick-1-answer", start=TAB_BAR, strokes="DUD")
        self.draw_behind("DL", start=start, **stroke)
        change()
        self.assertEqual(now_there, self.on_top(*start))
        self.move_on("pick-1-answer")

    def test_other_pane_takes_the_place_of_a_waiting_message(self):
        """기다리는 동안 그은 자리에 다른 omp가 와도, 문장은 그은 칸의 omp에만 간다."""
        place = (120, 120)  # 왼쪽 칸의 구석. 왼쪽 위에 띄운 칸이 여기를 덮는다

        def swap():
            self.tern.run("move_pane:left")

        def swap_back():
            self.focus(self.right)
            self.tern.run("move_pane:right")

        def zoom():
            self.tern.run("zoom")

        def zoom_out():
            if self.tern.state("tabs")[0]["zoomed"]:
                self.tern.run("zoom")

        def float_over():
            self.tern.ctl("pip float tl")

        def dock():
            self.focus(self.right)
            self.tern.ctl("pip dock right")

        for change, undo in ((swap, swap_back), (zoom, zoom_out), (float_over, dock)):
            self.focus(self.right)
            with self.subTest(change.__name__):
                with self.expect(sent=[(self.left, SENTENCE)]):
                    self.wait_while(change, place, self.right)
                self.assertEqual(self.left, self.tern.focused())
            undo()

    def test_floating_pane_leaves_the_place_of_a_waiting_message(self):
        self.tern.ctl("pip float br")
        self.focus(self.left)
        time.sleep(1)
        x, y, width, height = self.drawn(self.right)
        place = round(x + width / 2), round(y + height / 2)
        with self.expect(sent=[(self.right, SENTENCE)]):
            self.wait_while(lambda: self.tern.ctl('pip corner "#1" tl'), place, self.left, last=("dump-2", "state-3"))
        self.assertEqual(self.right, self.tern.focused())

    def test_pane_of_a_waiting_message_moves_to_another_tab(self):
        def move():
            self.focus(self.left)
            self.tern.ctl("move-pane new-tab")
            self.tern.run("previous_tab")
            wait_until(lambda: self.tern.focused() == self.right, "앞 탭으로 돌아오는 것")

        with self.expect(reason=UNKNOWN):
            self.wait_while(move, LEFT, self.right)
        self.assertEqual(self.right, self.tern.focused())

    def test_first_lookup_never_ends(self):
        """앞 획의 칸 찾기가 끝나지 않으면 기다리던 동작까지 그만두고, 늦게 온 답으로도 실행하지 않는다. 새로 그은 획은 그대로 된다."""
        for step, strokes in (("pick-1-answer", "RU"), ("dump-2-answer", "DL")):  # 명령과 문장. 저마다 마지막 답을 붙잡는다
            with self.subTest(strokes):
                with self.expect(reason=UNKNOWN):
                    self.draw_until(step, strokes=strokes)
                    self.draw_behind("RU")
                    self.draw_behind("UR", start=RIGHT)
                self.assertEqual([True], self.tabs())
                self.expect_sent(self.right, RIGHT)  # 답이 아직 오지 않았어도 새로 그은 획은 된다
                before = self.delivered()
                self.move_on(step)
                wait_until((self.held / f"{step.removesuffix('-answer')}.done").exists, "늦은 답을 넘기는 것")
                time.sleep(1)
                self.assertEqual(before, self.delivered())
                self.assertEqual(("", [True], self.right), (self.toast(), self.tabs(), self.tern.focused()))

    def test_finished_stroke_does_not_drop_a_later_one(self):
        """이미 실행한 획의 제한 시간이 지나도, 그때 칸을 찾고 있던 획은 버려지지 않는다."""
        with self.expect(sent=[(self.left, SENTENCE)]):
            self.draw_until("dump-2-ask")
            first = time.monotonic()
            self.move_on("dump-2-ask")
        with self.expect(sent=[(self.right, OTHER)]):
            time.sleep(max(0, first + 3 - time.monotonic()))
            self.draw_until("dump-2-ask", start=RIGHT, strokes="UR")
            self.assertLess(time.monotonic(), first + 4.5)  # 앞 획의 제한 시간 5초가 아직 지나지 않았다
            time.sleep(first + 5.5 - time.monotonic())
            self.move_on("dump-2-ask")

    def test_nothing_to_wait_for(self):
        """앞에 기다리는 획이 없고 칸이 하나뿐이면, 창 명령이 답하기 전에 바로 실행한다. 답이 와도 다시 실행하지 않는다."""
        self.open("new_tab")
        self.draw_until("pick-1-ask", strokes="RU")
        wait_until(lambda: self.tabs() == [False, False, True], "붙잡힌 채로 새 탭이 열리는 것", seconds=2)
        self.move_on("pick-1-ask")
        wait_until((self.held / "pick-1.done").exists, "늦은 답을 넘기는 것")
        time.sleep(1)
        self.assertEqual([False, False, True], self.tabs())


class FloatsDrawnAtOnePlace(SendTest):
    """떠 있는 칸 둘이 한 자리에 그려진 것으로 읽혀, 둘 다 같은 칸 번호와 맞는다."""

    CTL = """--!strict
local real = require("./real_ctl")
return function(words: { string }, done: (reply: any?, cx: WindowCx) -> ())
	real(words, function(reply, cx)
		if reply and words[1] == "dump" and tern.fs.exists(`{tern.plugin.data}/one-place`) then
			local rect = nil
			for _, element in reply.elements do
				if string.find(element.path, ">section[^>]*%.pip[^>]*$") then
					rect = rect or element.rect
					element.rect = rect
				end
			end
		end
		done(reply, cx)
	end)
end
"""

    def test_nothing_is_sent(self):
        def replace_ctl(plugin):
            (plugin / "ctl.luau").rename(plugin / "real_ctl.luau")
            (plugin / "ctl.luau").write_text(self.CTL, "utf-8")

        self.start(replace_ctl)
        base = self.open_omp("base")
        floats = []
        for name in ("one", "two"):
            self.focus(base)
            self.open("split_right")
            floats.append(self.open_omp(name))
            self.tern.ctl("pip float br")
        self.focus(base)
        time.sleep(1)
        x, y, width, height = self.tern.elements(".tn-stage>.tn-pane.pip")[0]
        place = round(x + width / 2), round(y + height / 2)
        self.expect_sent(floats[0], place)
        self.focus(base)
        time.sleep(1)
        (live.DATA / "one-place").touch()
        self.expect_not_sent(place, UNKNOWN)


class SwappedBeforeTheFirstLook(HeldTern):
    """첫 답이 늦은 것만으로 멈추지 않게 제한 시간을 늘리고, 칸의 배치가 바뀐 것을 알아차리는지 본다."""

    def change_plugin(self, plugin):
        panes = plugin / "panes.luau"
        code = panes.read_text("utf-8")
        assert "READ_WITHIN_SECONDS = 0.5" in code
        panes.write_text(code.replace("READ_WITHIN_SECONDS = 0.5", "READ_WITHIN_SECONDS = 5"), "utf-8")

    def test_panes_swap_places(self):
        """움직임을 끈 화면에서는 자리가 바로 바뀌어, 처음과 마지막에 읽은 화면이 같다."""
        self.tern.ctl("reduce-motion on")
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask")
            swap = threading.Thread(target=self.tern.run, args=("move_pane:left",))  # 자리는 바로 바뀌지만 답은 0.5초쯤 뒤에 온다
            swap.start()
            self.move_on("pick-1-ask")
            self.move_on("dump-1-ask")
            swap.join()
        self.assertTrue(self.is_left_of(self.right, self.left))


class ScreenComesBack(HeldTern):
    """창 명령이 화면을 읽는 동안만 화면이 바뀌어 있고, 답을 받을 때는 돌아와 있다. 창 명령의 답끼리는 서로 맞는다.

    창 명령마다 어느 화면을 읽을지 read로 정한다. 화면을 여러 번 바꾸는 동안 제한 시간에 먼저 걸리지 않게 늘려 둔다."""

    CONSTANTS = {"READ_WITHIN_SECONDS": 60, "GIVE_UP_SECONDS": 60}

    def setUp(self):
        super().setUp()
        self.tern.ctl("reduce-motion on")

    def test_divider_moves(self):
        """그은 자리에 옆 칸이 그려져 있었다."""
        half = self.drawn(self.right)

        def move(size):
            self.tern.run(f"size_pane:{size}")
            wait_until(lambda: (self.drawn(self.right) == half) == (size == "half"), "나눈 선이 옮겨지는 것")
            self.settle()

        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", start=(700, 350))
            move("third")
            self.assertEqual(self.left, self.on_top(700, 350))
            self.read("pick-1", "dump-1")
            move("half")
            self.answer("pick-1", "dump-1", then=["dump-2"])
            move("third")
            self.read("dump-2")
            move("half")
            self.answer("dump-2")

    def float_right(self):
        """오른쪽 omp를 오른쪽 아래에 띄우고 입력 위치는 왼쪽에 둔다. 띄운 칸의 가운데를 준다."""
        self.tern.ctl("pip float br")
        self.focus(self.left)
        self.settle()
        return self.middle(self.right)

    def float_two(self):
        """오른쪽 omp는 오른쪽 아래에, 새 omp는 오른쪽 위에 띄운다. 오른쪽 omp의 가운데와, 두 칸의 자리를 맞바꾸고 되돌리는 함수를 준다."""
        self.float_right()
        self.open("split_right")
        self.open_omp("other")
        self.tern.ctl("pip float tr")
        self.focus(self.left)
        self.settle()

        def put(right_corner, other_corner):
            self.tern.ctl(f'pip corner "#1" {right_corner}')
            self.tern.ctl(f'pip corner "#2" {other_corner}')
            wait_until(lambda: [pip["corner"] for pip in self.tern.state("pips")] == [right_corner, other_corner], "떠 있는 칸이 모서리를 옮기는 것")
            self.settle()

        return self.middle(self.right), lambda: put("tr", "br"), lambda: put("br", "tr")

    def test_floating_panes_swap_while_reading_their_numbers(self):
        """그려진 자리는 제자리일 때, 칸 번호는 두 번 다 바뀐 동안 읽어 옆의 떠 있는 칸과 맞는다."""
        place, swap, swap_back = self.float_two()
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", "state-1-ask", start=place)
            self.read("pick-1", "dump-1")
            swap()
            self.read("state-1")
            swap_back()
            self.answer("pick-1", "dump-1", "state-1", then=["dump-2", "state-3"])
            self.read("dump-2")
            swap()
            self.read("state-3")
            swap_back()
            self.answer("dump-2", "state-3")

    def test_other_tab_while_reading_the_numbers(self):
        """칸 번호는 두 번 다 다른 탭에서 읽어, 그 탭에서 같은 자리에 떠 있는 칸과 맞는다."""
        place = self.float_right()
        self.open("new_tab")
        base = self.open_omp("base")
        self.open("split_right")
        self.open_omp("other")
        self.tern.ctl("pip float br")
        self.focus(base)

        def go(tab, pane):
            self.tern.run(f"goto_tab:{tab}")
            wait_until(lambda: self.tern.focused() == pane, "탭이 바뀌는 것")
            self.settle()

        go(1, self.left)
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", "state-1-ask", start=place)
            self.read("pick-1", "dump-1")
            go(2, base)
            self.read("state-1")
            go(1, self.left)
            self.answer("pick-1", "dump-1", "state-1", then=["dump-2", "state-3"])
            self.read("dump-2")
            go(2, base)
            self.read("state-3")
            go(1, self.left)
            self.answer("dump-2", "state-3")

    def test_floating_pane_leaves(self):
        """그은 칸이 다른 모서리에 가 있어, 그은 자리에는 그 아래의 칸이 그려져 있었다."""
        place = self.float_right()

        def put(corner):
            self.tern.ctl(f'pip corner "#1" {corner}')
            wait_until(lambda: self.tern.state("pips")[0]["corner"] == corner, "떠 있는 칸이 모서리를 옮기는 것")
            self.settle()

        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", "state-1-ask", start=place)
            put("tl")
            self.assertEqual(self.left, self.on_top(*place))
            self.read("pick-1", "dump-1", "state-1")
            put("br")
            self.answer("pick-1", "dump-1", "state-1", then=["dump-2"])
            put("tl")
            self.read("dump-2")
            put("br")
            self.answer("dump-2")

    def test_command_when_floating_panes_swap(self):
        """그려진 자리나 칸 번호를 바뀐 동안 읽었으면, 옆의 떠 있는 칸이 아니라 입력 위치가 있는 칸에서 실행한다."""
        place, swap, swap_back = self.float_two()
        for call in ("dump-1", "state-2"):
            with self.subTest(call):
                self.rewind(self.left)
                self.settle()
                self.draw_until("pick-1-ask", "dump-1-ask", "state-1-ask", start=place, strokes="UDU")
                self.read("pick-1", "state-1")
                if call == "dump-1":
                    swap()
                self.read("dump-1")
                if call == "dump-1":
                    swap_back()
                    self.answer("pick-1", "dump-1", "state-1")
                else:
                    self.answer("pick-1", "dump-1", "state-1", then=["state-2"])
                    swap()
                    self.read("state-2")
                    swap_back()
                    self.answer("state-2")
                self.expect_top(self.left)


class SummonedPanes(HeldTern):
    """다른 탭의 칸이 가운데에 떠 있는 동안 읽는다. 앞 탭은 left와 right, 뒤 탭은 waiting과 beside이고 waiting이 답을 기다린다."""

    CONSTANTS = ScreenComesBack.CONSTANTS

    def setUp(self):
        super().setUp()
        self.tern.ctl("reduce-motion on")
        self.open("new_tab")
        self.waiting = self.open_omp("waiting")
        self.open("split_right")
        self.beside = self.open_omp("beside")
        self.wait_for_answer(self.waiting)
        self.go(1, self.right)

    def wait_for_answer(self, pane):
        self.focus(pane)
        self.tern.ctl('alert waiting "question"')

    def go(self, tab, pane):
        self.tern.run(f"goto_tab:{tab}")
        wait_until(lambda: self.tern.focused() == pane, "탭이 바뀌는 것")
        self.settle()

    def test_pane_comes_up(self):
        """긋기 시작할 때는 없던 칸이 두 번 다 떠 있었다. state는 떠 있을 때 읽을 수도, 내려간 뒤에 읽을 수도 있다."""
        for state_too in (True, False):
            with self.subTest(state_too=state_too), self.expect(reason=UNKNOWN):
                self.draw_until("pick-1-ask", "dump-1-ask")
                self.summon(self.waiting)
                self.read("pick-1", "dump-1")
                self.dismiss(self.right)
                self.answer("pick-1", "dump-1", then=["dump-2", "state-1"])
                self.summon(self.waiting)
                self.read("dump-2", *(["state-1"] if state_too else []))
                self.dismiss(self.right)
                if not state_too:
                    self.read("state-1")
                self.answer("dump-2", "state-1")

    def test_different_panes_come_up(self):
        """그려진 것은 waiting인데, 칸 번호는 긋기 시작할 때 입력 위치였던 right가 뒤 탭 위에 떠 있는 동안 읽는다."""
        self.wait_for_answer(self.right)
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask")
            self.summon(self.waiting)
            self.read("pick-1", "dump-1")
            self.dismiss(self.right)
            self.answer("pick-1", "dump-1", then=["dump-2", "state-1"])
            self.summon(self.waiting)
            self.read("dump-2")
            self.dismiss(self.right)
            self.go(2, self.waiting)
            self.summon(self.right)
            self.read("state-1")
            self.dismiss(self.waiting)
            self.go(1, self.right)
            self.answer("dump-2", "state-1")

    def test_pane_goes_down_while_reading_its_number(self):
        """처음부터 떠 있던 칸이라도, 칸 번호를 읽을 때 내려가 있었으면 확인하지 못한 것이다."""
        self.summon(self.waiting)
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", start=(600, 350))
            self.read("pick-1", "dump-1")
            self.answer("pick-1", "dump-1", then=["dump-2", "state-1"])
            self.read("dump-2")
            self.dismiss(self.right)
            self.read("state-1")
            self.summon(self.waiting)
            self.answer("dump-2", "state-1")
        self.expect_sent(self.waiting, (600, 350))

    def test_focus_moves_beside_the_pane(self):
        """떠 있던 칸의 탭으로 가서 옆 칸을 눌렀다. 탭과 배치는 같지만 답을 받을 때의 입력 위치가 다르다."""
        self.summon(self.waiting)
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", start=(600, 350))
            self.read("pick-1", "dump-1")
            self.answer("pick-1", "dump-1", then=["dump-2", "state-1"])
            self.read("dump-2", "state-1")
            self.go(2, self.waiting)
            self.focus(self.beside)
            self.answer("dump-2", "state-1")

    def test_pane_goes_down(self):
        """떠 있던 칸에서 긋기 시작했는데, 읽는 동안은 내려가 있어 앞 탭의 칸 둘이 그려져 있었다. 칸의 수는 뒤 탭과 같다."""
        self.summon(self.waiting)
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", start=RIGHT)
            self.dismiss(self.right)
            self.read("pick-1", "dump-1")
            self.summon(self.waiting)
            self.answer("pick-1", "dump-1", then=["dump-2"])
            self.dismiss(self.right)
            self.read("dump-2")
            self.summon(self.waiting)
            self.answer("dump-2")

    def test_leaves_the_tab_and_the_focused_pane_comes_up(self):
        """왼쪽에서 긋자마자 뒤 탭으로 갔고, 입력 위치였던 오른쪽 칸이 그 위에 떴다. 입력 위치와 배치는 긋기 시작할 때와 같다."""
        self.wait_for_answer(self.right)
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask")
            self.go(2, self.waiting)
            self.summon(self.right)
            self.read("pick-1", "dump-1")
            self.answer("pick-1", "dump-1", then=["dump-2", "state-1"])
            self.read("dump-2", "state-1")
            self.answer("dump-2", "state-1")

    def summon_both(self):
        """waiting과 beside를 모두 띄우고 beside를 맨 앞에 둔다."""
        self.go(2, self.waiting)
        self.wait_for_answer(self.beside)
        self.focus(self.waiting)
        self.go(1, self.right)
        self.summon(self.waiting)
        self.summon(self.beside)
        self.assertEqual({self.waiting, self.beside}, set(self.tern.state("inbox")["summoned"]))

    def test_another_pane_comes_to_the_front(self):
        """맨 앞의 beside에서 긋자마자, 화면을 읽기 전에 waiting이 앞으로 왔다."""
        self.summon_both()
        with self.expect(reason=UNKNOWN):
            self.draw_until("pick-1-ask", "dump-1-ask", start=(600, 350))
            self.summon(self.waiting)
            self.read("pick-1", "dump-1")
            self.answer("pick-1", "dump-1", then=["dump-2", "state-1"])
            self.read("dump-2", "state-1")
            self.answer("dump-2", "state-1")

    def test_command_when_several_panes_are_up(self):
        """여럿이 겹쳐 떠 있으면 맨 앞 칸에서 실행한다. 맨 앞 칸은 자기 탭에서 입력 위치가 있던 칸이 아닐 수 있다."""
        self.summon_both()
        self.tern.draw((600, 350), "UDU")
        wait_until(self.chats[self.beside].is_at_top, "맨 앞의 대화가 맨 위로 가는 것", seconds=8)
        self.assertEqual(self.beside, self.tern.focused())

    def test_command_when_a_pane_comes_up(self):
        """자리를 짚는 동안만 다른 탭의 칸이 떠 있었으면, 긋기 시작할 때가 아니라 실행할 때 입력 위치가 있는 칸에서 실행한다."""
        self.draw_until("pick-1-ask", "dump-1-ask", strokes="UDU")
        self.summon(self.waiting)
        self.read("pick-1", "dump-1")
        self.dismiss(self.right)
        self.focus(self.left)
        self.answer("pick-1", "dump-1")
        wait_until(lambda: self.chats[self.left].is_at_top() or self.chats[self.right].is_at_top(), "대화 하나가 맨 위로 가는 것")
        self.assertFalse(self.chats[self.right].is_at_top())
        self.assertEqual(self.left, self.tern.focused())

    def test_command_when_a_pane_goes_down(self):
        """떠 있던 칸에서 그었는데 읽는 동안만 내려가 있었으면, 그 칸의 옆 칸이 아니라 그 칸에서 실행한다."""
        self.summon(self.waiting)
        self.draw_until("pick-1-ask", "dump-1-ask", start=RIGHT, strokes="UDU")
        self.dismiss(self.right)
        self.read("pick-1", "dump-1")
        self.summon(self.waiting)
        self.answer("pick-1", "dump-1")
        wait_until(self.chats[self.waiting].is_at_top, "떠 있는 대화가 맨 위로 가는 것", seconds=8)
        self.assertEqual(self.waiting, self.tern.focused())


class MessagesInARow(HeldTern):
    """앞 문장 뒤에 두는 시간을 길게 해, 뒤 문장이 그 시간을 지켰는지 본다."""

    CONSTANTS = {"AFTER_MESSAGE_MS": 3000}

    def test_found_right_after_another_message(self):
        """앞 문장을 실행한 뒤에야 뒤 문장의 칸을 찾아도 바로 보내지 않는다. Tern은 앞 문장의 일이 시작되기 전에는 받지 않는다."""
        chat = self.chats[self.left]
        with self.expect(sent=[(self.left, SENTENCE), (self.left, OTHER)]):
            self.draw_until("dump-2-answer")
            first = self.held
            self.draw_until("dump-2-answer", strokes="UR")
            (first / "dump-2-answer").unlink()
            wait_until((first / "dump-2.done").exists, "앞 문장을 실행하는 것")
            self.answer("dump-2")
            time.sleep(1.5)
            self.assertEqual([SENTENCE], chat.received())
            wait_until(lambda: chat.received() == [SENTENCE, OTHER], "뒤 문장이 가는 것", seconds=4)


class StrayOmp(SendTest):
    """시험용 설정으로 켜지지 않은 omp에는 획을 보내기 전에 시험이 멈춘다."""

    def test_open_omp_fails(self):
        self.start()
        live.write_omp_settings(self.tern.model.server_port, "Demo model")  # 이름이 다른 것만으로 멈춰야 한다
        with self.assertRaisesRegex(AssertionError, "가짜 모델에 연결되는 것"):
            self.open_omp("chat")
        self.assertIn("Demo model", self.tern.text(".sf-dock"))
        self.assertEqual([], self.tern.model.requests)


if __name__ == "__main__":
    unittest.main()
