--!strict
-- 시험이 ctl.luau 자리에 넣는다. 진짜 창 명령(real_ctl.luau)을 그대로 쓰되, 시험이 정한 단계에서 놓아 줄 때까지 붙잡는다.
-- 단계의 이름은 `명령-순번-ask`(부르기 전)나 `명령-순번-answer`(답을 넘기기 전)이고, 순번은 `hold/round`가 바뀔 때마다 1부터 센다.
-- `명령-순번-nobody`에 포트를 적어 두면 Tern 대신 그 포트에 묻는다. 거기서 답하지 않으면 real_ctl.luau의 제한 시간이 지나야 끝난다.

local real = require("./real_ctl")
local round = ""
local counts: { [string]: number } = {}

local function path(name: string): string
	return `{tern.plugin.data}/hold/{name}`
end

local function pass(step: string, cx: WindowCx?, go: (cx: WindowCx?) -> ())
	if not tern.fs.exists(path(step)) then
		return go(cx)
	end
	tern.fs.write(path(step .. ".held"), "")
	local function poll(nowCx: WindowCx?)
		if tern.fs.exists(path(step)) then
			tern.timer(10, poll)
		else
			go(nowCx)
		end
	end
	tern.timer(10, poll)
end

return function(words: { string }, done: (reply: any?, cx: WindowCx) -> ())
	local now = if tern.fs.exists(path("round")) then tern.fs.read(path("round")) else ""
	if now ~= round then
		round, counts = now, {}
	end
	local name = words[1]
	counts[name] = (counts[name] or 0) + 1
	local step = `{name}-{counts[name]}`
	if tern.fs.exists(path(step .. "-nobody")) then
		words = { "--control", tern.fs.read(path(step .. "-nobody")), table.unpack(words) }
	end
	pass(step .. "-ask", nil, function()
		real(words, function(reply, cx)
			pass(step .. "-answer", cx, function(nowCx)
				done(reply, assert(nowCx))
			end)
		end)
	end)
end
