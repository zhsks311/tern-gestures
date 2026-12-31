"""수용 시험이 함께 쓰는 틀. 숨은 바탕 화면에 진짜 Tern을 따로 띄우고, 가짜 보조 프로그램으로 획을 보낸다.

사용자의 Tern, 설정, 마우스에는 닿지 않는다. 윈도우에서만 돈다.
"""

import ctypes
import json
import os
import re
import shutil
import socket
import subprocess
import threading
import time
from contextlib import contextmanager
from ctypes import wintypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
NAME = f"tern-{REPO.name}"  # worktree마다 달라서 여러 작업자의 시험이 섞이지 않는다
HOME = Path(os.environ["TEMP"]).resolve() / NAME / "live"
# 사용자의 Tern이 내려받아 둔 업데이트를 보면 알림이 떠서 시험의 알림을 가린다. 비어 있으면 켜는 데 15초쯤 걸려서 시험 사이에 지우지 않는다.
LOCAL = HOME.with_name("local")
DATA = HOME / "cfg/plugin-data/gestures"  # tern.plugin.data
SOCKET = rf"\\.\pipe\{NAME}"
PORT = int(os.environ.get("GESTURES_TEST_PORT", "47821"))  # 여러 worktree에서 동시에 돌릴 때만 바꾼다
TERN = Path(os.environ["LOCALAPPDATA"]) / "Programs/Tern/tern.exe"
CSC = Path(os.environ["WINDIR"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
WAIT_SECONDS = 30


def test_env():
    """지금 환경에서 사용자의 Tern, omp, 계정을 가리키는 값을 뺀 것."""
    private = re.compile(r"^(TERN|STENCIL|PI|OMP)_|KEY|TOKEN|SECRET", re.IGNORECASE)
    env = {name: value for name, value in os.environ.items() if not private.search(name)}
    return env | {
        "TERN_CONFIG_DIR": str(HOME / "cfg"),
        "TERN_DAEMON_SOCKET": SOCKET,
        "STENCIL_LOG_DIR": str(HOME / "logs"),
        "TERN_BLOB_DIR": str(HOME / "blobs"),
        "LOCALAPPDATA": str(LOCAL),
    }


def assert_isolated(env):
    for name in ("TERN_CONFIG_DIR", "STENCIL_LOG_DIR", "TERN_BLOB_DIR"):
        assert Path(env[name]).is_relative_to(HOME), f"{name}이 시험 폴더가 아니다"
    assert env["LOCALAPPDATA"] == str(LOCAL), "사용자의 Tern과 같은 폴더를 쓴다"
    assert env["TERN_DAEMON_SOCKET"] == SOCKET, "소켓이 시험용이 아니다"
    assert not is_running(), f"{NAME} 소켓이나 {PORT} 포트를 쓰는 프로그램이 이미 있다"


def is_running():
    with socket.socket() as probe:
        return NAME in os.listdir(r"\\.\pipe") or probe.connect_ex(("127.0.0.1", PORT)) == 0


def clean_up():
    """시험이 만든 폴더를 지운다. 막 끝난 프로세스가 파일을 잠깐 잡고 있을 수 있어 다시 해 본다."""

    def remove():
        for folder in (HOME, HOME.parent.with_name(f"{NAME}.prompt")):  # 뒤의 것은 Tern이 소켓 이름으로 만든다
            shutil.rmtree(folder, ignore_errors=True)
        return not HOME.exists()

    wait_until(remove, f"{HOME}을 지우는 것")


def wait_until(check, what, seconds=WAIT_SECONDS):
    """check가 참인 값을 줄 때까지 기다려 그 값을 준다."""
    deadline = time.monotonic() + seconds
    while True:
        value = check()
        if value:
            return value
        assert time.monotonic() < deadline, f"{seconds}초 안에 되지 않았다: {what}"
        time.sleep(0.05)


# --- 숨은 바탕 화면에서 프로세스 띄우기 ---

u32, k32 = (ctypes.WinDLL(name, use_last_error=True) for name in ("user32", "kernel32"))


class StartupInfo(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("lpReserved", wintypes.LPWSTR),
        ("lpDesktop", wintypes.LPWSTR),
        ("lpTitle", wintypes.LPWSTR),
        ("sizes_and_flags", wintypes.DWORD * 8),
        ("show_and_reserved", wintypes.WORD * 2),
        ("lpReserved2", ctypes.c_void_p),
        ("handles", wintypes.HANDLE * 3),
    ]


class ProcessInfo(ctypes.Structure):
    _fields_ = [("process", wintypes.HANDLE), ("thread", wintypes.HANDLE), ("pid", wintypes.DWORD), ("tid", wintypes.DWORD)]


class JobLimits(ctypes.Structure):  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    _fields_ = [
        ("times", ctypes.c_int64 * 2),
        ("flags", wintypes.DWORD),
        ("working_set", ctypes.c_size_t * 2),
        ("active_processes", wintypes.DWORD),
        ("affinity", ctypes.c_size_t),
        ("classes", wintypes.DWORD * 2),
        ("io", ctypes.c_uint64 * 6),
        ("memory", ctypes.c_size_t * 4),
    ]


EnumProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
u32.CreateDesktopW.argtypes = [wintypes.LPCWSTR, ctypes.c_void_p, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p]
u32.CreateDesktopW.restype = wintypes.HANDLE
u32.SetThreadDesktop.argtypes = u32.CloseDesktop.argtypes = [wintypes.HANDLE]
u32.EnumDesktopWindows.argtypes = [wintypes.HANDLE, EnumProc, wintypes.LPARAM]
u32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
k32.CreateProcessW.argtypes = [
    wintypes.LPCWSTR, wintypes.LPWSTR, ctypes.c_void_p, ctypes.c_void_p, wintypes.BOOL, wintypes.DWORD,
    ctypes.c_void_p, wintypes.LPCWSTR, ctypes.POINTER(StartupInfo), ctypes.POINTER(ProcessInfo),
]  # fmt: skip
k32.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
k32.CreateJobObjectW.restype = wintypes.HANDLE
k32.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
k32.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
k32.ResumeThread.argtypes = k32.CloseHandle.argtypes = [wintypes.HANDLE]


def must(result):
    if not result:
        raise ctypes.WinError(ctypes.get_last_error())
    return result


@contextmanager
def hidden_process(command, env, cwd):
    """보이지 않는 바탕 화면에서 띄운다. 끝나면, 시험이 중간에 죽어도, 자식까지 모두 끝난다."""
    desktop = must(u32.CreateDesktopW(NAME, None, None, 0, 0x10000000, None))
    job = must(k32.CreateJobObjectW(None, None))
    limits = JobLimits(flags=0x2000)  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    must(k32.SetInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits)))
    done = threading.Event()

    def close_dialogs():  # 새 설정이면 omp 관리를 묻는 대화 상자가 뜰 수 있다. 답하지 않고 닫는다
        must(u32.SetThreadDesktop(desktop))

        @EnumProc
        def visit(window, _):
            kind = ctypes.create_unicode_buffer(64)
            u32.GetClassNameW(window, kind, 64)
            if kind.value == "#32770" and u32.IsWindowVisible(window):
                u32.PostMessageW(window, 0x10, 0, 0)  # WM_CLOSE
            return True

        while not done.wait(0.5):
            u32.EnumDesktopWindows(desktop, visit, 0)

    dialogs = threading.Thread(target=close_dialogs, daemon=True)
    dialogs.start()
    process = ProcessInfo()
    try:
        startup = StartupInfo(cb=ctypes.sizeof(StartupInfo), lpDesktop=NAME)
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline(map(str, command)))
        block = ctypes.create_unicode_buffer("".join(f"{k}={v}\0" for k, v in sorted(env.items(), key=lambda p: p[0].upper())) + "\0")
        flags = 0x400 | 0x4  # CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED
        must(k32.CreateProcessW(None, line, None, None, False, flags, ctypes.cast(block, ctypes.c_void_p), str(cwd), startup, process))
        must(k32.AssignProcessToJobObject(job, process.process))
        k32.ResumeThread(process.thread)
        yield
    finally:
        k32.CloseHandle(job)
        k32.CloseHandle(process.thread)
        k32.CloseHandle(process.process)
        done.set()
        dialogs.join()
        u32.CloseDesktop(desktop)


# --- 가짜 모델에 연결한 omp ---


class FakeModel(ThreadingHTTPServer):
    """받은 요청을 모으고 늘 짧게 답한다. 진짜 모델에는 접속하지 않는다."""

    def __init__(self):
        self.requests = []  # 요청마다 그 대화의 질문 전부. 첫 질문으로 어느 omp가 보냈는지 가린다
        self.may_answer = threading.Event()  # 지우면 답을 미뤄 omp가 계속 일하게 한다
        self.may_answer.set()
        super().__init__(("127.0.0.1", 0), FakeModelHandler)
        self.name = f"Demo model {self.server_port}"  # 사용자의 omp에는 없는 이름

    @property
    def prompts(self):
        return [texts[-1] for texts in self.requests]


class FakeModelHandler(BaseHTTPRequestHandler):
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        contents = [message["content"] for message in request["messages"] if message["role"] == "user"]
        texts = [content if isinstance(content, str) else "".join(part.get("text", "") for part in content) for content in contents]
        self.server.requests.append(texts)
        self.server.may_answer.wait()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        for delta, reason in (({"role": "assistant", "content": "ok"}, None), ({}, "stop")):
            chunk = {"id": "x", "object": "chat.completion.chunk", "created": 0, "model": "m", "choices": [{"index": 0, "delta": delta, "finish_reason": reason}]}
            self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")

    def log_message(self, *_):
        pass


def write_omp_settings(model_port, model_name):
    agent = HOME / "agent"
    agent.mkdir(parents=True, exist_ok=True)
    # 업데이트를 끄지 않으면 시험용 omp가 진짜 omp를 업데이트할 수 있다
    (agent / "config.yml").write_text(
        'setupVersion: 3\nmemory:\n  backend: "off"\nstartup:\n  checkUpdate: false\nupdate:\n  auto: false\n', "utf-8"
    )
    (agent / "models.yml").write_text(
        f"providers:\n  scripted:\n    baseUrl: http://127.0.0.1:{model_port}/v1\n    auth: none\n    api: openai-completions\n"
        f"    models:\n      - id: m\n        name: {model_name}\n",
        "utf-8",
    )
    # Tern은 셸에 환경 변수를 새로 만들어 준다. 여기서 폴더를 정하지 않으면 omp가 사용자의 설정과 계정을 쓴다.
    # 작업 폴더도 여기서 정한다. 새 칸이 어느 폴더에서 열려도 시험 폴더에서만 돈다.
    sessions = HOME / "sessions"
    (HOME / "omp.cmd").write_text(
        f'@cd /d "{HOME / "work"}" || exit /b 1\n@set "PI_CODING_AGENT_DIR={agent}"\n'
        f'@omp.exe --session-dir "{sessions}" --resume "{sessions}\\%1.jsonl" --model scripted/m'
        " --no-tools --no-extensions --no-skills --no-rules --no-context-files --no-title --no-lsp\n",
        "utf-8",
    )


def write_conversation(name, count):
    """질문 count개와 긴 답을 주고받은 omp 대화 파일을 만든다. 질문은 "<name> 1"부터 "<name> <count>"까지다."""
    stamp = "2026-12-24T00:00:00.000Z"
    lines = [{"type": "session", "version": 3, "id": name, "timestamp": stamp, "cwd": str(HOME / "work")}]
    zero = {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0}
    for turn in range(1, count + 1):
        user = {"role": "user", "attribution": "user", "content": [{"type": "text", "text": f"{name} {turn}"}]}
        answer = "\n\n".join(f"{turn}번 답의 {line}번째 줄" for line in range(1, 16))
        assistant = {
            "role": "assistant", "content": [{"type": "text", "text": answer}], "stopReason": "stop",
            "api": "openai-completions", "provider": "scripted", "model": "m",
            "usage": zero | {"totalTokens": 0, "cost": zero | {"total": 0}},
        }  # fmt: skip
        for message in (user, assistant):
            entry = {"type": "message", "id": f"{len(lines):08x}", "parentId": lines[-1]["id"] if len(lines) > 1 else None}
            lines.append(entry | {"timestamp": stamp, "message": message | {"timestamp": 1798070400000}})
    path = HOME / "sessions" / f"{name}.jsonl"
    path.write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in lines), "utf-8")
    return path


# --- 시험용 Tern ---


class Tern:
    """숨은 바탕 화면에 떠 있는 Tern 창 하나."""

    def __init__(self, model, size):
        self.model = model
        self.size = size

    def ctl(self, line):
        """Tern의 창 명령 하나를 보내고 답을 준다. 시험용 포트로만 보낸다."""
        with socket.create_connection(("127.0.0.1", PORT), timeout=60) as link:
            link.sendall(line.encode() + b"\n")
            reply = json.loads(link.makefile("rb").readline())
        assert reply["ok"], f"{line}: {reply}"
        return reply

    def run(self, *actions):
        """단축키를 누른 것처럼 Tern 명령을 차례로 실행한다."""
        for action in actions:
            self.ctl(f"plugins run {action}")

    def state(self, key):
        return self.ctl("state")[key]

    def focused(self):
        pane = self.state("focused")
        return pane and pane["id"]

    def elements(self, selector):
        """그려진 요소의 자리. [x, y, 너비, 높이]의 목록이다."""
        return [element["rect"] for element in self.ctl(f"dump {selector}")["elements"]]

    def text(self, selector):
        return "\n".join(node.get("text", "") for node in self.ctl(f"tree {selector}")["nodes"])

    def draw(self, start, strokes, step=60, release="up"):
        """start에서 누른 채 strokes(예: "DR")의 방향으로 step px씩 긋고 놓는다. release가 "cancel"이면 그만두고, None이면 누르고 있는다."""
        time.sleep(0.5)  # 사람이 이어 긋는 간격. 플러그인은 앞의 메시지 이동이 끝나기 전에 그은 ↑와 ↓를 무시한다
        self.feed(*self.stroke(start, strokes, step), *([release] if release else []))

    def stroke(self, start, strokes, step=60):
        """start에서 누른 채 긋는 동안 보조 프로그램이 보내는 줄. 창 크기는 시험이 정한 처음 크기다."""
        x, y = start
        lines = [f"size {self.size[0]} {self.size[1]}", f"down {x} {y}"]
        for stroke in strokes:
            dx, dy = {"L": (-1, 0), "R": (1, 0), "U": (0, -1), "D": (0, 1)}[stroke]
            for _ in range(0, step, 20):
                x, y = x + 20 * dx, y + 20 * dy
                lines.append(f"move {x} {y}")
        return lines

    def feed(self, *lines):
        """보조 프로그램이 보낸 것처럼 플러그인에 줄을 보낸다."""
        with open(DATA / "feed.lines", "a", newline="\n") as feed:
            feed.write("".join(line + "\n" for line in lines))

    def open_omp(self, name, count):
        """지금 칸의 셸에서 질문 count개짜리 omp 대화를 연다."""
        write_conversation(name, count)
        wait_until(lambda: self.state("focused")["prompt"], "셸이 뜨는 것")
        wrapper = str(HOME / "omp.cmd").replace("\\", "\\\\")  # PATH나 지금 폴더에 있는 다른 omp가 켜지지 않게 절대 경로로 부른다
        self.ctl(f'type "\\"{wrapper}\\" {name}"')
        self.ctl("key Enter")
        # 가짜 모델에 연결되지 않았으면 여기서 멈춘다. 그대로 두면 시험 문장이 진짜 모델로 갈 수 있다.
        wait_until(lambda: self.model.name in self.text(".tn-pane.on:not(.off) .sf-dock"), "omp가 가짜 모델에 연결되는 것")
        section = self.ctl("dump .tn-stage>.tn-pane.on:not(.off)")["elements"][0]["nth"].split(">")[-1]
        conversation = Conversation(self, name, count, f".tn-stage>{section}")
        wait_until(lambda: count in conversation.questions() and conversation.is_at_bottom(), "대화의 맨 아래가 보이는 것")
        return conversation


class Conversation:
    """화면에 열린 omp 대화. 질문은 "<name> 1"부터 "<name> <count>"까지다."""

    def __init__(self, tern, name, count, pane):
        self.tern = tern
        self.name = name
        self.count = count
        self.pane = pane  # 이 대화가 있는 칸의 CSS 선택자

    def questions(self):
        """질문 번호마다 대화 칸의 맨 위에서 떨어진 거리. 먼 질문은 Tern이 그리지 않아서 없다."""
        found = {}
        for node in self.tern.ctl(f"tree {self.pane} .sf-main>.sf-card")["nodes"]:
            match = re.search(rf"{self.name} (\d+)$", node.get("text", ""))
            if match:
                found[int(match[1])] = node["rect"][1] - self.tern.elements(f"{self.pane} .tv-grid")[0][1]
        return found

    def received(self):
        """이 대화의 omp가 모델에 보낸 새 문장. 요청마다 앞의 질문이 모두 들어 있어 마지막 요청만 본다."""
        requests = [texts for texts in self.tern.model.requests if texts[0].endswith(f"{self.name} 1")]
        return [text.splitlines()[-1] for text in requests[-1][self.count :]] if requests else []

    def current(self):
        """제스처로 옮겨 가 맨 위에 놓인 질문의 번호. 플러그인은 질문 위에 38px을 남긴다."""
        return next((number for number, y in self.questions().items() if abs(y - 38) < 2), None)

    def is_at_top(self):
        return self.tern.elements(f"{self.pane} .sf-main")[0][1] >= self.tern.elements(f"{self.pane} .tv-grid")[0][1]

    def is_at_bottom(self):
        main, dock = (self.tern.elements(f"{self.pane} {part}")[0] for part in (".sf-main", ".sf-dock"))
        return main[1] + main[3] <= dock[1]


def install_plugin():
    target = HOME / "cfg/plugins/gestures"
    shutil.copytree(REPO, target, ignore=shutil.ignore_patterns(".*", "tests", "*.gif", "gesture.exe", "gesture", "gesture.rs"))
    subprocess.run([CSC, "/nologo", "/codepage:65001", "/target:winexe", f"/out:{target / 'gesture.exe'}", REPO / "tests/acceptance/feed.cs"], check=True)


@contextmanager
def running_tern(size=(1200, 700), saved=None, **settings):
    """시험용 Tern을 띄운다. saved는 플러그인이 전에 저장해 둔 값(kv.json), settings는 Tern 설정이다."""
    env = test_env()
    assert_isolated(env)
    clean_up()
    for folder in ("cfg", "logs", "work", "sessions"):
        (HOME / folder).mkdir(parents=True)
    DATA.mkdir(parents=True)
    # 오늘 확인했다고 적어 두어 GitHub에 새 버전을 묻지 않게 한다
    (DATA / "kv.json").write_text(json.dumps({"checked_at": int(time.time())} | (saved or {})), "utf-8")
    defaults = {"language": "en", "auto_update": False, "update_tools": False, "theme": "Dark", "material": "Solid", "shell": "cmd.exe"}
    (HOME / "cfg/settings.json").write_text(json.dumps(defaults | settings), "utf-8")
    # auto_update를 꺼도 새 버전을 시험 폴더에 내려받아 알림을 띄운다. 폴더 자리에 파일을 두어 내려받지 못하게 한다
    updates = LOCAL / "Tern/updates"
    if updates.is_dir():
        shutil.rmtree(updates)
    updates.parent.mkdir(parents=True, exist_ok=True)
    updates.touch()
    install_plugin()
    model = FakeModel()
    threading.Thread(target=model.serve_forever, daemon=True).start()
    write_omp_settings(model.server_port, model.name)
    try:
        with hidden_process([TERN, "--control", PORT, HOME / "work"], env, HOME / "work"):
            tern = Tern(model, size)
            wait_until(lambda: has_shell(tern), "Tern 창과 첫 셸이 뜨는 것")
            tern.ctl(f"resize {size[0]} {size[1]}")
            wait_until((DATA / "feed.lines").exists, "보조 프로그램이 켜지는 것")
            yield tern
    finally:
        model.may_answer.set()
        model.shutdown()
        model.server_close()
        wait_until(lambda: not is_running(), "시험용 Tern이 끝나는 것")
        clean_up()


def has_shell(tern):
    try:
        focused = tern.state("focused")
    except OSError:  # 아직 포트를 열지 않았다
        return False
    return focused and focused["prompt"]
