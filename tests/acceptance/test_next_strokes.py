"""완료 기준 2 (next-strokes): 긋는 중에, 이어서 그을 수 있는 방향과 그 동작이 함께 보인다."""

import unittest

import live
from live import wait_until

START = (600, 300)
LONG = "지금까지 고친 내용을 모두 확인하고 시험을 돌린 다음 커밋하고 푸시해줘. " * 20


class HintTest(unittest.TestCase):
    def start(self, saved=None, **settings):
        self.tern = self.enterContext(live.running_tern(saved=saved, **settings))

    def label(self):
        return self.tern.text(".plugin-mount .label")

    def next(self):
        """이어서 그을 방향과 동작. 보이는 순서대로다."""
        cells = self.tern.text(".plugin-mount .next>div>div").splitlines()  # 방향이 모두 나온 뒤 동작이 나온다
        half = len(cells) // 2
        return list(zip(cells[:half], cells[half:], strict=True))

    def cancel(self):
        self.tern.feed("cancel")
        wait_until(lambda: not self.tern.elements(".plugin-mount"), "안내가 사라지는 것")

    def expect(self, strokes, label, *following):
        """strokes를 긋고 멈추면 지금 동작(label)과 이어질 동작이 보인다. 확인한 뒤 취소한다."""
        self.tern.draw(START, strokes, release=None)
        wait_until(lambda: self.label() == label, f"{strokes}를 그으면 {label}이 보이는 것", seconds=5)
        self.assertEqual(list(following), self.next())
        self.cancel()


class DefaultGestures(HintTest):
    def test_every_continuation_is_shown(self):
        self.start()
        self.expect("D", "↓ Jump to my next message", ("→", "Close tab"), ("↑↓", "Scroll to bottom"))
        self.expect("U", "↑ Jump to my previous message", ("↓↑", "Scroll to top"))
        self.expect("L", "← Previous tab", ("↑", "Reopen closed tab"))
        self.expect("R", "→ Next tab", ("↑", "New tab"))
        # 지금까지 그은 방향만으로는 동작이 없어도 보인다
        self.expect("DU", "↓↑ no action", ("↓", "Scroll to bottom"))
        self.expect("UD", "↑↓ no action", ("↑", "Scroll to top"))
        # 이어질 것이 없다
        self.expect("DR", "↓→ Close tab")
        self.expect("DUD", "↓↑↓ Scroll to bottom")
        self.expect("DRU", "↓→↑ no action")

    def test_follows_the_stroke(self):
        """누른 채 더 그으면 바뀐다. 이어질 것이 있든 없든 지금 동작은 같은 자리에 보인다."""
        self.start()
        self.tern.feed("size 1200 700", "down 600 300", "move 600 340")
        wait_until(lambda: ("→", "Close tab") in self.next(), "↓ 다음에 이어질 동작이 보이는 것", seconds=5)
        x, y, width, height = self.tern.elements(".plugin-mount .label")[0]
        self.tern.feed("move 640 340")
        wait_until(lambda: self.label() == "↓→ Close tab", "↓→의 동작이 보이는 것", seconds=5)
        self.assertEqual([], self.tern.elements(".plugin-mount .next"))
        after = self.tern.elements(".plugin-mount .label")[0]
        self.assertEqual((y, height), (after[1], after[3]))
        self.assertAlmostEqual(x + width / 2, after[0] + after[2] / 2, delta=1)

    def test_korean(self):
        self.start(language="ko")
        self.expect("D", "↓ 내가 보낸 다음 메시지로 이동", ("→", "탭 닫기"), ("↑↓", "맨 아래로 스크롤"))

    def test_nothing_is_shown_while_adding_a_gesture(self):
        self.start()
        self.tern.run("plugin.gestures.edit")
        wait_until(lambda: "Add a gesture…" in self.tern.text("#pick"), "제스처를 바꾸는 창이 뜨는 것")
        self.tern.ctl("key Enter")  # 맨 위의 "제스처 추가…"
        wait_until(lambda: "Draw the new gesture now" in self.tern.text(".toast"), "새 제스처를 그어 달라는 알림이 뜨는 것")
        self.expect("D", "↓ new gesture")


class ChangedGestures(HintTest):
    def test_changed_and_turned_off(self):
        self.start(
            saved={
                "gestures": {
                    "D": False,  # 끈 것
                    "DR": "new_tab",  # 바꾼 것
                    "DUD": False,
                    "DL": {"message": "커밋해줘"},  # 더한 것
                    "DLU": "plugin.removed.command",  # 명령을 등록한 플러그인이 지워졌다
                    "RD": "zoom",
                    "RU": False,
                    "LU": False,
                }
            }
        )
        self.expect("D", "↓ no action", ("←", "Send “커밋해줘”"), ("→", "New tab"))
        self.expect("DU", "↓↑ no action")
        self.expect("DL", "↓← Send “커밋해줘”")
        self.expect("L", "← Previous tab")
        self.expect("U", "↑ Jump to my previous message", ("↓↑", "Scroll to top"))


class LongSentences(HintTest):
    """긴 문장을 붙인 제스처가 많아도 안내가 창 안에 있다."""

    MANY = ["DL", "DR", "DU", "DLD", "DLR", "DLU", "DRD", "DRL", "DRU", "DUD", "DUL", "DUR", "DLDL", "DLDR", "DLDU", "DRDR"]

    def expect_inside(self, width, height):
        above, label = (self.tern.elements(f".plugin-mount {part}")[0] for part in (".next", ".label"))
        for x, y, w, h in (above, label):
            self.assertGreaterEqual(min(x, y), 0)
            self.assertLessEqual(x + w, width)
            self.assertLessEqual(y + h, height)
        self.assertLessEqual(above[1] + above[3], label[1])  # 지금 동작을 가리지 않는다
        self.assertEqual(self.shown_rows(".strokes"), self.shown_rows(".actions"))

    def shown_rows(self, column):
        """보이는 줄의 위쪽 자리. 자리가 모자라면 뒤의 줄은 열의 오른쪽 바깥으로 넘어가 가려진다. 반만 보이는 줄은 없다."""
        left, top, width, height = self.tern.elements(f".plugin-mount .next>{column}")[0]
        rows = self.tern.elements(f".plugin-mount .next>{column}>div")
        shown = [row for row in rows if row[0] < left + width - 1]
        self.assertEqual(rows[: len(shown)], shown)
        self.assertGreaterEqual(len(shown), 4)
        for _, y, _, h in shown:
            self.assertGreaterEqual(y, top - 0.1)
            self.assertLessEqual(y + h, top + height + 0.1)
        return [round(row[1]) for row in shown]

    def test_stays_inside_the_window(self):
        self.start(saved={"gestures": {strokes: {"message": LONG} for strokes in ["D", *self.MANY]}})
        for width, height, font in [(1200, 700, 13), (1200, 700, 20), (640, 400, 13), (640, 400, 20)]:
            with self.subTest(width=width, height=height, font=font):
                self.tern.ctl(f"resize {width} {height}")
                self.tern.ctl(f"font {font}")
                self.tern.size = (width, height)
                self.tern.draw((300, 150), "D", release=None)
                wait_until(lambda: self.next(), "이어질 동작이 보이는 것", seconds=5)
                self.expect_inside(width, height)
                self.cancel()


if __name__ == "__main__":
    unittest.main()
