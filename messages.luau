--!strict
-- 내가 보낸 메시지 사이를 오가는 명령 두 개를 등록한다.
-- 플러그인 함수에는 화면의 위치와 스크롤이 없다. 그 둘만 Tern의 창 명령(tern ctl)으로 읽고 움직인다.

local t = tern.i18n.t

local GAP_PX = 38 -- 멈췄을 때 메시지 위로 남길 여백. 앞 답변의 끝이 보인다
local MAX_SCROLLS = 8
local RAIL_INSET_PX = 2 -- Tern이 스크롤바 안쪽 위아래로 띄우는 만큼
local BUSY_SECONDS = 5
local PANE = ".tn-pane.on:not(.off)"

type Rect = { number } -- x, y, 너비, 높이
type Layout = { view: Rect, main: Rect, dock: Rect, rail: Rect, message: Rect? }
type Place = { pane: number, id: string, y: number }

local place: Place? = nil -- 마지막으로 옮겨 간 메시지와 그때의 위치. 위치가 같으면 아직 거기 있는 것이다
local busy_until = 0

-- 창 명령은 데몬의 소켓을 알아야 전해진다. 플러그인이 띄운 프로세스에는 이 값이 비어 있어 직접 넣는다.
local daemon_socket = tern.getenv("TERN_DAEMON_SOCKET")
	or if tern.runtime.os == "windows"
		then `\\\\.\\pipe\\tern-{tern.getenv("USERNAME")}`
		else string.gsub(tern.plugin.data, "/[^/]+/[^/]+$", "/daemon.sock") -- 설정 폴더. 소켓 경로는 104자를 넘을 수 없어 `..`를 쓰지 않는다

local function ctl(words: { string }, done: (reply: any?, cx: WindowCx) -> ())
	local argv = { "tern", "ctl" }
	table.move(words, 1, #words, 3, argv)
	tern.process.run(argv, { env = { TERN_PANE_SOCKET = daemon_socket }, timeout_ms = 2000 }, function(result: ProcessResult, cx: WindowCx?)
		local ok, reply = pcall(tern.json.decode, result.stdout)
		done(if ok and reply.ok then reply else nil, assert(cx))
	end)
end

local function read_layout(id: string, done: (layout: Layout?, cx: WindowCx) -> ())
	ctl({ "dump", `{PANE} .tv-grid, {PANE} .tv-bar, {PANE} .sf-main, {PANE} .sf-dock, {PANE} [data-id='{id}']` }, function(reply, cx)
		local found: { [string]: Rect } = {}
		for _, element in if reply then reply.elements else {} do
			local leaf = assert(string.match(element.path, "[^>]*$"))
			local part = if string.find(leaf, ".tv-bar", 1, true)
				then "rail"
				elseif string.find(leaf, ".tv-grid", 1, true) then "view"
				elseif string.find(leaf, ".sf-main", 1, true) then "main"
				elseif string.find(leaf, ".sf-dock", 1, true) then "dock"
				else "message"
			found[part] = element.rect
		end
		done(if found.view and found.main and found.dock and found.rail then found :: any else nil, cx)
	end)
end

-- 휠은 포인터 아래에 있는 칸과 상자를 움직인다. 글이 없는 왼쪽 여백에서 굴린 것으로 해, 포인터가 코드 상자나 다른 칸 위에 있어도 대화가 움직이게 한다.
-- 실제 포인터는 움직이지 않는다.
local function scroll(view: Rect, px: number, done: () -> ())
	local script = tern.plugin.data .. "/scroll.txt"
	tern.fs.write(script, `move {view[1] - 2} {view[2] + view[4] / 2}\nwheel 0 {px}\n`)
	ctl({ "--file", script }, done)
end

--- 메시지의 번호를 보낸 순서대로. omp 대화가 아니면 nil.
local function sent_messages(cx: WindowCx, pane: number): { string }?
	local tree: any = cx.session:surface(pane, { depth = 1, nodes = 5000 })
	if not (tree and tree.main) then
		return nil
	end
	local ids = {}
	for _, node in tree.main.c or {} do
		if node.p and node.p.role == "omp.user" then
			table.insert(ids, node.id)
		end
	end
	return if #ids > 0 then ids else nil
end

--- 화면에 그려지지 않은 먼 메시지까지의 거리를 스크롤바의 표시로 어림한다. 오래된 표시는 빠질 수 있어 끝에서부터 센다.
--- 그리지 않은 답변의 높이는 Tern도 어림하므로 표시가 메시지 한두 개만큼 틀릴 수 있다. 그 자리에 없으면 한 화면씩 아래위로 넓혀 찾는다.
local function guess_distance(layout: Layout, from_end: number, tries: number, done: (px: number?, cx: WindowCx) -> ())
	ctl({ "state" }, function(state, cx)
		local marks = state and state.focused and state.focused.rail and state.focused.rail.marks
		if not marks or #marks == 0 then
			return done(nil, cx)
		end
		local mark = marks[math.max(1, #marks - from_end)]
		local view, main, rail = layout.view, layout.main, layout.rail
		local offset = (mark - rail[2] - RAIL_INSET_PX) / (rail[4] - 2 * RAIL_INSET_PX) * main[4]
		local pages = if tries % 2 == 1 then (tries + 1) / 2 else -tries / 2 -- 0, 1, -1, 2, -2, …
		done(main[2] + offset - view[2] - GAP_PX + pages * view[4], cx)
	end)
end

--- 대화의 맨 위와 맨 아래를 넘지 않는 거리. 넘기면 화면이 튕기고, 튕기는 동안의 위치를 도착한 위치로 잘못 읽는다.
local function within_ends(layout: Layout, px: number): number
	local main = layout.main
	local to_top = main[2] - layout.view[2]
	local to_bottom = main[2] + main[4] - layout.dock[2]
	return math.clamp(px, to_top, math.max(to_top, to_bottom))
end

--- `has_moved`는 화면이 실제로 움직였는지다. 창 명령이 답하지 않거나 그사이 다른 칸으로 옮겼으면 nil.
local function go_to(pane: number, sent: { string }, index: number, done: (has_moved: boolean?, cx: WindowCx) -> ())
	local id = sent[index]
	local first_y: number? = nil

	local function step(left: number, last_y: number?)
		read_layout(id, function(layout, cx)
			if not layout or cx.session:focused() ~= pane then
				return done(nil, cx)
			end
			local message = layout.message
			local function scroll_by(px: number?, nowCx: WindowCx)
				if not px or left == 0 then
					return done(nil, nowCx)
				end
				scroll(layout.view, within_ends(layout, px), function()
					step(left - 1, message and message[2])
				end)
			end
			if not message then
				first_y = first_y or math.huge
				return guess_distance(layout, #sent - index, MAX_SCROLLS - left, scroll_by)
			end
			local y = message[2]
			first_y = first_y or y
			local px = within_ends(layout, y - layout.view[2] - GAP_PX)
			if math.abs(px) < 1 or y == last_y or left == 0 then
				place = { pane = pane, id = id, y = y }
				return done(math.abs(y - first_y :: number) >= 1, cx)
			end
			scroll_by(px, cx)
		end)
	end
	step(MAX_SCROLLS, nil)
end

--- 옮겨 간 메시지에 그대로 있으면 그 순서. 직접 스크롤해 옮겼으면 nil.
local function find_current(cx: WindowCx, pane: number, sent: { string }, done: (index: number?, cx: WindowCx) -> ())
	local at = place
	local index = if at and at.pane == pane then table.find(sent, at.id) else nil
	if not (at and index) then
		return done(nil, cx)
	end
	read_layout(at.id, function(layout, nowCx)
		local message = layout and layout.message
		done(if message and math.abs(message[2] - at.y) < 1 then index else nil, nowCx)
	end)
end

local function register(id: string, in_shell: string, without_ctl: string, choose: (current: number?, count: number) -> number)
	tern.command({
		id = id,
		title = t(id),
		icon = "agent",
		run = function(cx: WindowCx)
			local pane = cx.session:focused()
			if not pane or os.clock() < busy_until then
				return
			end
			local sent = sent_messages(cx, pane)
			if not sent then
				cx:command(in_shell)
				return
			end
			busy_until = os.clock() + BUSY_SECONDS
			find_current(cx, pane, sent, function(current, nowCx)
				if nowCx.session:focused() ~= pane then -- 위치를 읽는 사이 다른 칸으로 옮겼다. 명령은 지금 칸에 실행되므로 그만둔다
					busy_until = 0
					return
				end
				local index = choose(current, #sent)
				if index < 1 or index > #sent then
					busy_until = 0
					if index > #sent then
						place = nil
						nowCx:command("scroll_bottom")
					end
					return
				end
				local function finish(has_moved: boolean?, doneCx: WindowCx)
					if has_moved == false and not current and index > 1 then -- 이미 마지막 메시지에 있었다
						current, index = index, index - 1
						return go_to(pane, sent, index, finish)
					end
					busy_until = 0
					if has_moved == nil and doneCx.session:focused() == pane then
						doneCx:command(without_ctl)
					end
				end
				go_to(pane, sent, index, finish)
			end)
		end,
	})
end

register("previous_message", "previous_prompt", "reply_start", function(current, count)
	return if current then current - 1 else count
end)

register("next_message", "next_prompt", "scroll_bottom", function(current, count)
	return if current then current + 1 else count + 1
end)

return nil
