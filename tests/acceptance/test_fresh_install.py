"""새로 설치하면 보조 프로그램을 내려받아, 열려 있는 모든 창에서 바로 켠다.

다른 시험은 플러그인 폴더에 가짜 보조 프로그램을 넣어 두어서 내려받는 길을 지나지 않는다. 여기서는 그 파일을
시험 서버에 올리고 helper.luau의 주소와 해시만 바꾼다. GitHub에는 접속하지 않는다.
"""

import contextlib
import hashlib
import json
import re
import subprocess
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

import live
from live import wait_until

# 배포판만 한 크기로 늘린다. 몇 KB면 저장이 금방 끝나서, 다 저장하기 전에 켜는 결함이 있어도 가끔 통과한다
HELPER_BYTES = 300_000


class Release(BaseHTTPRequestHandler):
    def do_GET(self):
        with contextlib.suppress(threading.BrokenBarrierError):
            self.server.together.wait()
        self.send_response(200)
        self.end_headers()
        self.wfile.write(self.server.helper)

    def log_message(self, *_):
        pass


def output(*command):
    return subprocess.run(command, env=live.test_env(), capture_output=True, text=True, encoding="utf-8", check=True).stdout


def powershell(command):
    return output("powershell", "-NoProfile", "-Command", command)


def tern_command(*words):
    return output(live.TERN.with_name("tern.com"), *words)


def count_windows():
    return sum(client["kind"] == "window" for client in json.loads(tern_command("inspect", "--json"))["clients"])


def count_helpers():
    """내려받은 자리에서 도는 보조 프로그램의 수. 창마다 하나씩 뜬다."""
    return int(powershell(f"@(Get-Process *gesture | Where-Object Path -Like '{live.DATA}*').Count"))


class FreshInstall(unittest.TestCase):
    def setUp(self):
        self.release = ThreadingHTTPServer(("127.0.0.1", 0), Release)
        self.release.together = threading.Barrier(2, timeout=3)  # 두 창의 내려받기가 같은 순간에 끝나게 한다
        self.addCleanup(self.release.server_close)
        threading.Thread(target=self.release.serve_forever, daemon=True).start()
        self.addCleanup(self.release.shutdown)

    def build_package(self):
        """보조 프로그램 없이, 그것을 시험 서버에서 받아 가는 플러그인 폴더."""
        package = live.HOME / "package"
        live.install_plugin(package)
        self.release.helper = (package / "gesture.exe").read_bytes().ljust(HELPER_BYTES, b"\0")
        (package / "gesture.exe").unlink()
        code = (package / "helper.luau").read_text("utf-8")
        code, addresses = re.subn(r"https://github\.com/[^`{]+", f"http://127.0.0.1:{self.release.server_port}/", code)
        digest = hashlib.sha256(self.release.helper).hexdigest()
        code, hashes = re.subn(r'("gesture\.exe", sha256 = )"\w+"', rf'\1"{digest}"', code)
        self.assertEqual((1, 1), (addresses, hashes))
        (package / "helper.luau").write_text(code, "utf-8")
        return package

    def test_helper_starts_in_every_window(self):
        with mock.patch.object(live, "install_plugin", (live.DATA / "feed.lines").touch):  # 플러그인 없이 띄운다
            self.enterContext(live.running_tern()).run("new_window")
        wait_until(lambda: count_windows() == 2, "두 번째 창이 뜨는 것")
        # 느린 PC처럼 만든다. 코어가 여럿이면 먼저 받은 창의 저장이 금방 끝나서, 두 창이 함께 저장하는 결함이 드러나지 않는다
        powershell(f"(Get-Process -Id (Get-NetTCPConnection -LocalPort {live.PORT} -State Listen).OwningProcess).ProcessorAffinity = 1")
        tern_command("plugin", "install", self.build_package())
        wait_until(lambda: count_helpers() == 2, "두 창의 보조 프로그램이 모두 켜지는 것")


if __name__ == "__main__":
    unittest.main()
