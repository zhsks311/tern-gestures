"""완료 기준 3 (wheel-tabs): 오른쪽 버튼을 누른 채 휠을 굴리면 탭이 넘어가고, 그 누름은 다른 일을 하지 않는다.

진짜 휠은 굴리지 못한다. 여기서는 보조 프로그램이 보낸 줄을 받은 뒤의 화면만 본다. 언제 어떤 줄을 보내는지
(한 칸 모으기, 놓을 때 오른쪽 클릭을 돌려주지 않기, 버튼 없는 휠은 넘기기)는 gesture.rs의 cargo test가 본다.
"""

import time
import unittest

import live
from live import wait_until


class WheelTabs(unittest.TestCase):
    """탭 3개 중 가운데가 켜져 있다."""

    def setUp(self):
        self.tern = self.enterContext(live.running_tern())
        for count in (2, 3):
            self.tern.run("new_tab")
            self.expect_tabs(count, count)
        self.tern.run("previous_tab")
        self.expect_tabs(3, 2)

    def tabs(self):
        """열린 탭의 수와 켜진 탭의 순서."""
        tabs = self.tern.state("tabs")
        return len(tabs), next(index for index, tab in enumerate(tabs, 1) if tab["active"])

    def expect_tabs(self, count, active):
        wait_until(lambda: self.tabs() == (count, active), f"탭 {count}개 중 {active}번째가 켜지는 것")

    def expect_tabs_stay(self, count, active):
        self.expect_tabs(count, active)
        time.sleep(1)  # 늦게 일어나는 일까지 본다
        self.assertEqual((count, active), self.tabs())

    @unittest.expectedFailure
    def test_each_notch_moves_one_tab(self):
        self.tern.feed("wheel up")
        self.expect_tabs_stay(3, 1)
        self.tern.feed("wheel down")
        self.expect_tabs_stay(3, 2)
        self.tern.feed("wheel up", "wheel down", "wheel down")  # 빠르게 굴려 한꺼번에 온 줄
        self.expect_tabs_stay(3, 3)

    @unittest.expectedFailure
    def test_wheel_drops_the_stroke_being_drawn(self):
        self.tern.draw((600, 300), "DR", release=None)  # 놓았으면 탭을 닫는 제스처
        wait_until(lambda: "Close tab" in self.tern.text(".plugin-mount .label"), "안내가 뜨는 것")
        self.tern.feed("cancel", "wheel down")
        self.expect_tabs_stay(3, 3)
        self.assertEqual([], self.tern.elements(".plugin-mount .label"))
        self.tern.draw((600, 300), "L")  # 다음 제스처는 그대로 된다
        self.expect_tabs(3, 2)


if __name__ == "__main__":
    unittest.main()
