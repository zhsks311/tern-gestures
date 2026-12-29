--!strict
-- 플러그인 함수에 없는 화면의 위치와 스크롤을 Tern의 창 명령(tern ctl)으로 읽고 움직인다. 답을 읽지 못하면 nil을 준다.

-- 창 명령은 데몬의 소켓을 알아야 전해진다. 플러그인이 띄운 프로세스에는 이 값이 비어 있어 직접 넣는다.
local daemon_socket = tern.getenv("TERN_DAEMON_SOCKET")
	or if tern.runtime.os == "windows"
		then `\\\\.\\pipe\\tern-{tern.getenv("USERNAME")}`
		else string.gsub(tern.plugin.data, "/[^/]+/[^/]+$", "/daemon.sock") -- 설정 폴더. 소켓 경로는 104자를 넘을 수 없어 `..`를 쓰지 않는다

return function(words: { string }, done: (reply: any?, cx: WindowCx) -> ())
	local argv = { "tern", "ctl" }
	table.move(words, 1, #words, 3, argv)
	tern.process.run(argv, { env = { TERN_PANE_SOCKET = daemon_socket }, timeout_ms = 2000 }, function(result: ProcessResult, cx: WindowCx?)
		local ok, reply = pcall(tern.json.decode, result.stdout)
		done(if ok and reply.ok then reply else nil, assert(cx))
	end)
end
