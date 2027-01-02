"""새로 설치하면 보조 프로그램을 내려받아, Tern을 다시 켜지 않아도 제스처가 된다.

다른 시험은 플러그인 폴더에 가짜 보조 프로그램을 넣어 두어서 내려받는 길을 지나지 않는다. 여기서는 그 파일을
시험 서버에 올리고 helper.luau의 주소와 해시만 바꾼다. GitHub에는 접속하지 않는다.
"""

import hashlib
import re
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

import live

# 배포판만 한 크기로 늘린다. 몇 KB면 저장이 금방 끝나서, 다 저장하기 전에 켜는 결함이 있어도 가끔 통과한다
HELPER_BYTES = 300_000


class Release(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(self.server.helper)

    def log_message(self, *_):
        pass


class FreshInstall(unittest.TestCase):
    def setUp(self):
        self.release = ThreadingHTTPServer(("127.0.0.1", 0), Release)
        self.addCleanup(self.release.server_close)
        threading.Thread(target=self.release.serve_forever, daemon=True).start()
        self.addCleanup(self.release.shutdown)

    def install_without_helper(self, install=live.install_plugin):
        install()
        plugin = live.HOME / "cfg/plugins/gestures"
        self.release.helper = (plugin / "gesture.exe").read_bytes().ljust(HELPER_BYTES, b"\0")
        (plugin / "gesture.exe").unlink()
        code = (plugin / "helper.luau").read_text("utf-8")
        code, addresses = re.subn(r"https://github\.com/[^`{]+", f"http://127.0.0.1:{self.release.server_port}/", code)
        digest = hashlib.sha256(self.release.helper).hexdigest()
        code, hashes = re.subn(r'("gesture\.exe", sha256 = )"\w+"', rf'\1"{digest}"', code)
        self.assertEqual((1, 1), (addresses, hashes))
        (plugin / "helper.luau").write_text(code, "utf-8")

    def test_gestures_work_right_after_install(self):
        with mock.patch.object(live, "install_plugin", self.install_without_helper):
            tern = self.enterContext(live.running_tern())  # 보조 프로그램이 켜지지 않으면 여기서 실패한다
        tern.draw((600, 300), "RU")
        live.wait_until(lambda: len(tern.state("tabs")) == 2, "새 탭이 열리는 것")


if __name__ == "__main__":
    unittest.main()
