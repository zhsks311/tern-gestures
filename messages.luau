--!strict
-- 내가 보낸 메시지 사이를 오가는 명령 두 개를 등록한다.
-- Tern은 omp 대화에서 위로 가는 명령(reply_start)만 주고, 지금 스크롤 위치는 알려 주지 않는다.
-- 그래서 맨 아래에서 몇 번 올라왔는지 세어 두고, 아래로 갈 때는 맨 아래에서 한 번 덜 올라간다.

local t = tern.i18n.t

local SETTLE_MS = 300 -- 스크롤이 멈추기 전에 다음 명령을 보내면 앞 명령이 무시된다
local LINES_ABOVE_REPLY = 8 -- reply_start는 답변의 첫 줄에 멈춘다. 그 위에 있는 내 메시지가 보이도록 더 올린다

type Place = { pane: number, sent: number, steps: number, top: string }
local place: Place? = nil
local moving_until = 0

local function sent_count(cx: WindowCx, pane: number): number?
	local ok, transcript = pcall(function()
		return cx.agents:transcript(pane, { last = 1000 })
	end)
	if not ok or not transcript then
		return nil
	end
	local count = 0
	for _, message in transcript do
		if message.role == "user" then
			count += 1
		end
	end
	return count
end

-- 화면에 올라와 있는 대화의 첫 글. 사용자가 직접 스크롤해 멀리 옮기면 바뀐다.
local function top_text(cx: WindowCx, pane: number): string
	local found: { string } = {}
	local function visit(node: ViewNode)
		if #found < 3 and node.role == "Label" and node.value then
			table.insert(found, node.value)
		end
		for _, child in node.children or {} do
			if #found < 3 then
				visit(child)
			end
		end
	end
	local view = cx.session:view(pane, { nodes = 5000 })
	if type(view) == "table" then
		visit(view)
	end
	return table.concat(found, "\n")
end

local function run_in_order(cx: WindowCx, pane: number, commands: { { string } }, done: (cx: WindowCx) -> ())
	moving_until = os.clock() + (#commands + 1) * SETTLE_MS / 1000
	local function step(index: number, stepCx: WindowCx)
		if stepCx.session:focused() ~= pane then
			return
		end
		if index > #commands then
			done(stepCx)
			return
		end
		for _, command in commands[index] do
			stepCx:command(command)
		end
		tern.timer(SETTLE_MS, function(nextCx: WindowCx?)
			step(index + 1, assert(nextCx))
		end)
	end
	step(1, cx)
end

local function go_to(cx: WindowCx, pane: number, sent: number, steps: number, is_from_bottom: boolean)
	local commands: { { string } } = {}
	if is_from_bottom then
		table.insert(commands, { "scroll_bottom" })
	end
	for _ = 1, if is_from_bottom then steps else 1 do
		table.insert(commands, { "reply_start" })
	end
	table.insert(commands, table.create(LINES_ABOVE_REPLY, "scroll_line_up"))
	run_in_order(cx, pane, commands, function(doneCx)
		place = { pane = pane, sent = sent, steps = steps, top = top_text(doneCx, pane) }
	end)
end

-- 몇 번 올라온 자리에 그대로 있는지. 새 메시지를 보냈거나 직접 스크롤해 옮겼으면 0이다.
local function steps_here(cx: WindowCx, pane: number, sent: number): number
	if place and place.pane == pane and place.sent == sent and place.top == top_text(cx, pane) then
		return place.steps
	end
	return 0
end

local function register(id: string, in_shell: string, in_chat: (cx: WindowCx, pane: number, sent: number, steps: number) -> ())
	tern.command({
		id = id,
		title = t(id),
		icon = "agent",
		run = function(cx: WindowCx)
			local pane = cx.session:focused()
			if not pane or os.clock() < moving_until then
				return
			end
			local sent = sent_count(cx, pane)
			if sent then
				in_chat(cx, pane, sent, steps_here(cx, pane, sent))
			else
				cx:command(in_shell)
			end
		end,
	})
end

register("previous_message", "previous_prompt", function(cx, pane, sent, steps)
	if steps == 0 then
		go_to(cx, pane, sent, 1, true)
	elseif steps < sent then
		go_to(cx, pane, sent, steps + 1, false)
	end
end)

register("next_message", "next_prompt", function(cx, pane, sent, steps)
	if steps > 1 then
		go_to(cx, pane, sent, steps - 1, true)
	else
		place = nil
		cx:command("scroll_bottom")
	end
end)

return nil
