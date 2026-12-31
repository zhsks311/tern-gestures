--!strict
-- 화면의 한 점에 어느 칸이 있는지 찾는다.
-- 플러그인 함수는 칸의 번호와 나뉜 모양만, 창 명령은 칸이 그려진 자리만 알려 준다. 둘을 잇는 값이 없어 나뉜 순서로 맞춘다.

local ctl = require("./ctl")

type Rect = { number } -- x, y, 너비, 높이
type Drawn = { classes: string, rect: Rect, nth: string } -- 화면에 그려진 칸. nth는 화면에 놓인 순번이다
type Screen = { width: number, height: number, stage: Rect, tiles: { Drawn }, floats: { Drawn } } -- 창 명령 한 번으로 읽은 화면
export type Place = { x: number, y: number, width: number, height: number } -- 긋기 시작한 자리와 그때의 창 크기
--- `is_outside`는 칸이 아닌 곳이었다는 뜻이다. `pane`이 nil이고 `is_outside`도 아니면 어느 칸인지 알 수 없다.
export type Act = (pane: number?, cx: WindowCx, is_outside: boolean) -> ()
type Found = { pane: number?, is_outside: boolean }
type Turn = { act: Act, is_message: boolean, found: Found? } -- 놓았지만 아직 실행하지 않은 획. 칸을 찾는 중이면 found가 nil이다

-- 떠 있는 칸은 가만히 있을 때 조금 줄어든 크기로 그려진다. 나란히 펼친 칸 사이의 거리보다는 훨씬 작다.
local FLOAT_SHRINK_PX = 32
-- 자리를 이보다 늦게 읽었으면, 긋기 시작한 순간 그 자리에 있던 것이 그사이 닫혔을 수 있다(예: 명령 팔레트). 보통 0.1초쯤 걸린다.
local READ_WITHIN_SECONDS = 0.5
-- 칸을 찾기 시작해 이만큼 지나도 끝나지 않으면 답이 오지 않는 것으로 본다.
-- ponytail: 고정값. 2초 제한(ctl.luau)의 창 명령을 차례로 두 번 묻는 4초보다 길어야 한다. 그 제한이나 차례가 늘면 함께 늘린다.
local GIVE_UP_SECONDS = 5
-- Tern은 omp가 앞 문장의 일을 시작할 때까지 같은 omp에 문장을 더 받지 않는다("busy"). 보통 0.01~0.04초 걸린다.
-- ponytail: 고정값. omp가 이보다 늦게 시작하면 뒤 문장은 보내지 않았다고 알린다. 자주 그러면 "busy"일 때 다시 보낸다.
local AFTER_MESSAGE_MS = 300
-- 나눈 선에 이보다 가까우면 어느 쪽 칸에서 그었는지 모르는 것으로 본다.
-- ponytail: 고정값. 비율로 계산한 선은 여백 6~20px, 글자 크기 13과 24에서 그려진 경계와 0.1px도 어긋나지 않았다. 여백의 절반(최대 10px)보다 넓게 둔다.
local DIVIDER_PX = 12
local DRAWN = ".tn-stage, .tn-stage>.tn-pane:not(.off)"

--- 창 명령이 알려 준 요소가 칸이거나 칸 안에 있으면 그 칸의 클래스와 순서.
local function pane_section(element: any): (string?, string?)
	local classes = string.match(element.path, "%.tn%-stage[^>]*>section(%.tn%-pane[^>]*)")
	return classes and classes .. ".", string.match(element.nth, "section:nth%-of%-type%(%d+%)")
end

local function has(classes: string, class: string): boolean
	return string.find(classes, `.{class}.`, 1, true) ~= nil
end

--- 두 사각형에서 가장 많이 어긋난 변의 거리.
local function gap(a: Rect, b: Rect): number
	return math.max(
		math.abs(a[1] - b[1]),
		math.abs(a[2] - b[2]),
		math.abs(a[1] + a[3] - b[1] - b[3]),
		math.abs(a[2] + a[4] - b[2] - b[4])
	)
end

local function contains(rect: Rect, place: Place): boolean
	return place.x >= rect[1] and place.x <= rect[1] + rect[3] and place.y >= rect[2] and place.y <= rect[2] + rect[4]
end

--- `DRAWN`으로 읽은 답을 화면으로 바꾼다.
local function screen_from(reply: any): Screen?
	local stage: Rect? = nil
	local tiles: { Drawn }, floats: { Drawn } = {}, {}
	for _, element in reply.elements do
		local classes, nth = pane_section(element)
		if string.find(element.path, "%.tn%-stage[^>]*$") then
			stage = element.rect
		elseif classes and nth and string.find(element.path, "%.tn%-stage[^>]*>section[^>]*$") then
			table.insert(if has(classes, "pip") then floats else tiles, { classes = classes, rect = element.rect, nth = nth })
		end
	end
	local viewport = reply.header.viewport
	return if stage then { width = viewport.width, height = viewport.height, stage = stage, tiles = tiles, floats = floats } else nil
end

local function find_drawn(screen: Screen, nth: string?): Drawn?
	for _, panes in { screen.tiles, screen.floats } do
		for _, pane in panes do
			if pane.nth == nth then
				return pane
			end
		end
	end
	return nil
end

local function count_tiles(node: TabTree): number
	return if node.pane then 1 else count_tiles(node[1]) + count_tiles(node[2])
end

--- `tiles`는 `node` 아래의 칸이 그려진 자리 전부이고, `hit`은 그중 하나다.
--- 나눈 선의 앞쪽 칸은 모두 뒤쪽 칸보다 앞에 있으므로 순서만으로 가른다. 비율로 계산하면 칸의 최소 크기와 여백 때문에 어긋난다.
--- 칸이 움직이는 중이라 나눈 선의 앞뒤로 갈리지 않으면 nil이다.
local function tile_at(node: TabTree, tiles: { Drawn }, hit: Drawn): number?
	if node.pane then
		return node.pane
	end
	local axis = if node.split == "right" then 1 else 2
	table.sort(tiles, function(a, b)
		return a.rect[axis] < b.rect[axis]
	end)
	local first = count_tiles(node[1])
	local divider = tiles[first + 1].rect[axis]
	for index = 1, first do
		if tiles[index].rect[axis] + tiles[index].rect[axis + 2] > divider + 1 then
			return nil
		end
	end
	if assert(table.find(tiles, hit)) <= first then
		return tile_at(node[1], table.move(tiles, 1, first, 1, {}), hit)
	end
	return tile_at(node[2], table.move(tiles, first + 1, #tiles, 1, {}), hit)
end

--- `rect`를 `node`의 비율대로 나눴을 때 `place`에 있는 칸. 그려진 자리와 달리 긋기 시작할 때(`layout`)의 것이다. 나눈 선에 가까우면 nil이다.
local function pane_by_ratio(node: TabTree, rect: Rect, place: Place): number?
	if node.pane then
		return node.pane
	end
	local axis = if node.split == "right" then 1 else 2
	local first_size = rect[axis + 2] * node.ratio
	local past = (if axis == 1 then place.x else place.y) - rect[axis] - first_size
	if math.abs(past) < DIVIDER_PX then
		return nil
	end
	local part = { table.unpack(rect) }
	part[axis] = if past < 0 then rect[axis] else rect[axis] + first_size
	part[axis + 2] = if past < 0 then first_size else rect[axis + 2] - first_size
	return pane_by_ratio(if past < 0 then node[1] else node[2], part, place)
end

--- 한 칸을 크게 보면 그 칸만 그려진다. 입력 위치가 떠 있는 칸에 있으면, 크게 본 칸은 그 칸이 떠 있는 바탕이다.
local function zoomed_tile(layout: TabLayout): number
	for _, float in layout.floats do
		if float.pane == layout.focus then
			return float.over
		end
	end
	return layout.focus
end

--- 떠 있는 칸은 Tern이 알려 준 자리(`pips`)와 그려진 자리를 맞춰 찾는다. `pips`의 자리는 `stage`에서 떨어진 거리다.
--- 펼치거나 접는 중이면 자리가 서로 어긋난다. 다른 칸으로 잘못 알지 않게, 그려진 칸이 모두 하나씩 맞을 때만 믿는다.
--- `pips`와 그려진 자리는 따로 읽는다. 그사이 칸이 모서리를 옮겼다 돌아왔을 수 있어, 긋기 시작할 때(`layout`)와 같은 칸이 같은 모서리에 있을 때만 믿는다.
--- 같은 모서리 안의 순서는 `layout.floats`에 나오지 않는다. `pips`를 읽는 동안만 순서가 바뀌어 있었던 것은 알아차리지 못한다.
local function float_at(layout: TabLayout, pips: { any }, floats: { Drawn }, hit: Drawn, stage: Rect): number?
	local corners: { [number]: string } = {}
	for _, float in layout.floats do
		corners[float.pane] = float.corner
	end
	for _, pip in pips do
		if corners[pip.id] ~= pip.corner then
			return nil
		end
	end
	if #pips ~= #layout.floats then
		return nil
	end
	local found = nil
	local used: { [number]: boolean } = {}
	for _, float in floats do
		if has(float.classes, "pip-peek") then -- 겹쳐 쌓여 끝만 보이는 칸. 앞의 칸과 자리가 같아 가를 수 없다
			continue
		end
		local pane = nil
		for _, pip in pips do
			if pip.deck == "whole" and type(pip.rect) == "table" then
				local x, y, width, height = table.unpack(pip.rect)
				if gap({ stage[1] + x, stage[2] + y, width, height }, float.rect) <= FLOAT_SHRINK_PX then
					if pane or used[pip.id] then
						return nil
					end
					pane = pip.id
				end
			end
		end
		if not pane then
			return nil
		end
		used[pane] = true
		if float == hit then
			found = pane
		end
	end
	return found
end

--- 떠 있는 칸이 긋기 시작할 때(`layout`)의 모서리에 그려져 있는가. 옆으로 치운 칸은 그려지지 않으므로 모자란 것은 괜찮다.
local function is_floats_in_place(layout: TabLayout, floats: { Drawn }): boolean
	local extra: { [string]: number } = {}
	for _, float in floats do
		local corner = (if has(float.classes, "pip-b") then "b" else "t") .. (if has(float.classes, "pip-r") then "r" else "l")
		extra[corner] = (extra[corner] or 0) + 1
	end
	for _, float in layout.floats do
		extra[float.corner] = (extra[float.corner] or 0) - 1
	end
	for _, count in extra do
		if count > 0 then
			return false
		end
	end
	return true
end

-- 보이는 탭에서 입력 위치가 있는 칸. `focus` 이벤트는 보이는 탭의 것만 알려 주어, 다른 탭의 칸이 불려 나오거나 내려갈 때는 오지 않는다.
local shown_focus: number? = nil
tern.on("focus", function(event)
	shown_focus = event.pane
end)

--- 입력 위치가 다른 탭에서 불려 나온 칸에 있으면 그 칸. 플러그인이 다시 켜진 뒤 입력 위치가 한 번도 바뀌지 않았으면 알 수 없어 nil이다.
local function summoned_pane(cx: WindowCx): number?
	local focused = cx.session:focused()
	local shown_tab = shown_focus and cx.session:tab_of(shown_focus)
	return if focused and shown_tab and shown_tab ~= cx.session:tab_of(focused) then focused else nil
end

--- 명령을 실행할 칸. 모르면 입력 위치가 있는 칸에서 실행하면 되므로, 늦어지지 않게 확인을 더 하지 않는다.
--- 창 명령마다 읽은 순간이 다르다. 짚은 칸의 `.on`은 그때의 입력 위치라서, 답을 받을 때의 입력 위치와 견주지 않는다.
local function identify(layout: TabLayout, summoned: number?, place: Place, picked: any, reply: any, cx: WindowCx, done: Act)
	if not picked or not reply then -- 창 명령이 답하지 않았다
		return done(nil, cx, false)
	end
	local classes, nth = pane_section(picked)
	if not classes or has(classes, "glimpse") then -- glimpse는 탭 위에 잠깐 띄운 편집기다
		return done(nil, cx, true)
	end
	if summoned or has(classes, "summoned") then -- 긋기 시작할 때 떠 있던 칸만 믿는다
		return done(if has(classes, "summoned") and has(classes, "on") then summoned else nil, cx, false)
	end
	local screen = screen_from(reply)
	local hit = screen and find_drawn(screen, nth)
	if not screen or not hit then
		return done(nil, cx, false)
	end
	if not has(hit.classes, "pip") then
		if layout.zoomed then
			return done(zoomed_tile(layout), cx, false)
		end
		local is_whole = #screen.tiles == count_tiles(layout.root) -- 그사이 칸이 열리거나 닫혔으면 다르다
		return done(if is_whole then tile_at(layout.root, screen.tiles, hit) else nil, cx, false)
	end
	local x, y, width, height = table.unpack(hit.rect)
	local around = { x - FLOAT_SHRINK_PX, y - FLOAT_SHRINK_PX, width + 2 * FLOAT_SHRINK_PX, height + 2 * FLOAT_SHRINK_PX }
	if not contains(around, place) then -- 짚은 뒤 다른 모서리로 갔다
		return done(nil, cx, false)
	end
	ctl({ "state" }, function(state, stateCx)
		done(if state then float_at(layout, state.pips, screen.floats, hit, screen.stage) else nil, stateCx, false)
	end)
end

local function current_layout(cx: WindowCx): TabLayout?
	local focused = cx.session:focused()
	local tab = focused and cx.session:tab_of(focused)
	return if tab then cx.session:layout(tab) else nil
end

--- 어느 자리에 어느 칸이 있는지를 정하는 값만 모은 것. 앞 획이 입력 위치만 옮겼으면 달라지지 않는다.
local function arrangement(layout: TabLayout?): string?
	return layout and tern.json.encode({ layout.tab, layout.root, layout.floats, if layout.zoomed then layout.focus else false })
end

--- 창 크기와 칸이 그려진 자리가 `before`와 같은가. 떠 있는 칸은 포인터를 따라 조금씩 기울어서 그만큼은 봐준다.
local function is_same_screen(before: Screen, now: Screen, place: Place): boolean
	if math.abs(now.width - place.width) > 1 or math.abs(now.height - place.height) > 1 or gap(before.stage, now.stage) > 1 then
		return false
	end
	if #before.tiles ~= #now.tiles or #before.floats ~= #now.floats then
		return false
	end
	for _, panes in { now.tiles, now.floats } do
		for _, pane in panes do
			local old = find_drawn(before, pane.nth)
			if not old or gap(old.rect, pane.rect) > (if panes == now.floats then FLOAT_SHRINK_PX else 1) then
				return false
			end
		end
	end
	return true
end

--- 떠 있는 칸마다 놓인 자리와 쌓인 순서. 쌓인 순서는 `layout`에 나오지 않는다.
local function order_of(pips: { any }): string
	local order = {}
	for index, pip in pips do
		order[index] = { pip.id, pip.owner, pip.corner, pip.slot or false, pip.deck or false, pip.rect or false }
	end
	return tern.json.encode(order)
end

--- `ask`의 창 명령을 함께 묻고, 답이 모두 오면 이름마다 모아 `done`에 한 번 넘긴다. 답하지 않은 것은 false다.
local function ask_all(ask: { [string]: { string } }, done: (replies: { [string]: any }, cx: WindowCx) -> ())
	local replies: { [string]: any } = {}
	for name, words in ask do
		ctl(words, function(reply, cx)
			replies[name] = reply or false
			for other in ask do
				if replies[other] == nil then
					return
				end
			end
			done(replies, cx)
		end)
	end
end

--- 문장을 보낼 칸. 틀리면 다른 omp에 보내므로, 긋기 시작한 순간 그 자리에 있던 칸이라고 확인하지 못하면 nil이다.
--- 칸은 긋기 시작한 순간에 바로 읽은 `layout`과 `summoned`가 정한다. 창 명령의 답은 화면이 그 배치대로 그려져 있었는지 확인하는 데만 쓴다.
--- 창 명령의 답끼리만 맞는 것은 근거가 아니다. 모두 화면이 잠깐 바뀐 동안 읽었을 수 있다.
--- 창 명령은 하나씩 따로 답해서 그 사이에 화면이 바뀔 수 있다. 그래서 칸이 그려진 자리(와 떠 있는 칸의 번호)를 한 번 더 읽어
--- 처음에 읽은 것(`first`)과 같을 때만 믿는다. 답을 받을 때마다 탭과 칸의 배치가 그대로인지도 본다.
local function prove(layout: TabLayout, summoned: number?, place: Place, first: { [string]: any }, cx: WindowCx, done: Act)
	local picked = first.pick
	local arranged = arrangement(layout)
	local function is_unchanged(nowCx: WindowCx): boolean
		return arrangement(current_layout(nowCx)) == arranged
	end
	local before = first.dump and screen_from(first.dump)
	if not picked or not before or not is_unchanged(cx) then
		return done(nil, cx, false)
	end
	local classes, nth = pane_section(picked)
	if not classes or has(classes, "glimpse") then
		return done(nil, cx, true)
	end
	local is_float = has(classes, "pip")

	local function pane_in(now: Screen, elements: { any }, state: any, focused: number?): number?
		local hit = find_drawn(now, nth)
		if not hit or has(hit.classes, "pip") ~= is_float or not contains(hit.rect, place) then
			return nil
		end
		if summoned or has(hit.classes, "summoned") then
			local is_front = has(hit.classes, "summoned") and has(hit.classes, "on") and focused == layout.focus
			-- 입력 위치와 불려 나온 칸을 `state`의 한 답에서 함께 읽는다
			local is_drawn = state and state.focused and state.focused.id == layout.focus and table.find(state.inbox.summoned, layout.focus)
			return if summoned == layout.focus and is_front and is_drawn then summoned else nil
		end
		if not is_floats_in_place(layout, now.floats) then
			return nil
		end
		for _, panes in { now.tiles, now.floats } do
			for _, other in panes do
				if other == hit or (is_float and panes == now.tiles) or not contains(other.rect, place) then
					continue
				end
				-- 떠 있는 칸끼리 겹친 자리다. 짚은 요소가 그대로 있어야 그 칸이 아직 앞에 있는 것이다
				local is_still_there = false
				for _, element in elements do
					is_still_there = is_still_there or (is_float and element.nth == picked.nth and gap(element.rect, picked.rect) <= FLOAT_SHRINK_PX)
				end
				if not is_still_there then
					return nil
				end
			end
		end
		if is_float then
			local is_still = first.state and state and order_of(first.state.pips) == order_of(state.pips)
			return if is_still then float_at(layout, state.pips, now.floats, hit, now.stage) else nil
		end
		if layout.zoomed then
			return if #now.tiles == 1 then zoomed_tile(layout) else nil
		end
		local pane = if #now.tiles == count_tiles(layout.root) then tile_at(layout.root, now.tiles, hit) else nil
		-- 두 번 다 나눈 선이 옮겨진 동안 읽었으면 두 화면은 서로 같다. 긋기 시작할 때의 비율로도 같은 칸이어야 한다
		return if pane == pane_by_ratio(layout.root, now.stage, place) then pane else nil
	end

	ask_all({
		dump = { "dump", `{DRAWN}, {picked.nth}` },
		state = if is_float or has(classes, "summoned") then { "state" } else nil :: any,
	}, function(last, nowCx)
		local now = last.dump and screen_from(last.dump)
		local pane = nil
		if now and is_same_screen(before, now, place) and is_unchanged(nowCx) then
			pane = pane_in(now, last.dump.elements, last.state, nowCx.session:focused())
		end
		done(if pane and nowCx.session:tab_of(pane) == layout.tab then pane else nil, nowCx, false)
	end)
end

local turns: { Turn } = {} -- 먼저 놓은 획이 앞이다
local message_ran_at_ms = -math.huge -- 마지막으로 문장을 실행한 때

--- 맨 앞 획의 칸을 찾았으면 그 동작을 실행한다. 뒤 획은 저마다 새 콜백에서 실행해, 앞 동작이 바꾼 화면을 보고 앞 동작의 오류에 멈추지 않는다.
--- 뒤 획의 칸을 언제 찾았든, 앞 문장을 실행하고 `AFTER_MESSAGE_MS`가 지나야 실행한다.
local function run_first(cx: WindowCx)
	local turn = turns[1]
	local found = turn and turn.found
	if not found then
		return
	end
	local function run_after(ms: number)
		tern.timer(ms, function(nextCx)
			run_first(assert(nextCx))
		end)
	end
	local left_ms = message_ran_at_ms + AFTER_MESSAGE_MS - os.clock() * 1000
	if left_ms > 0 then
		return run_after(left_ms)
	end
	table.remove(turns, 1)
	if turns[1] and turns[1].found then
		run_after(0)
	end
	if turn.is_message then
		message_ran_at_ms = os.clock() * 1000
	end
	turn.act(found.pane, cx, found.is_outside)
end

--- 칸을 끝내 찾지 못한 획과 그 뒤에서 기다리던 획을 버린다. 한참 뒤에 실행하면 안 되므로 명령은 그만두고, 문장은 보내지 않았다고 알린다.
local function give_up(turn: Turn, cx: WindowCx)
	local index = table.find(turns, turn)
	if not index or turn.found then
		return
	end
	for _ = index, #turns do
		local dropped = assert(table.remove(turns, index))
		if dropped.is_message then
			dropped.act(nil, cx, false)
		end
	end
end

--- `place`에 있는 칸을 찾기 시작한다. 창 명령이 0.1초쯤 걸리고 그사이 화면이 바뀔 수 있으므로 긋기 시작할 때 부른다.
--- 돌려준 함수에 할 일을 넘기면, 칸을 찾고 앞서 놓은 획의 할 일도 끝난 뒤에 한 번 부른다. 문장을 보낼 칸이면 `is_message`를 준다.
--- `may_send`는 이 획이 문장을 보내는 제스처가 될 수 있는가다. 아니면 문장을 보낼 칸은 찾지 않는다.
--- 칸이 하나뿐이면 입력 위치를 옮길 곳이 없다. 명령은 묻지 않고 바로 nil을 주어 동작이 늦어지지 않게 한다.
return function(cx: WindowCx, place: Place, may_send: boolean): (cx: WindowCx, is_message: boolean, act: Act) -> ()
	local layout = current_layout(cx)
	local summoned = summoned_pane(cx)
	local is_alone = not layout or (layout.root.pane ~= nil and #layout.floats == 0)
	local asked = os.clock()
	local found: { [boolean]: Found } = {} -- is_message마다 찾은 칸
	local waiting: { [boolean]: Turn } = {}

	local function finish(is_message: boolean): Act
		return function(pane, doneCx, is_outside)
			found[is_message] = { pane = pane, is_outside = is_outside }
			local turn = waiting[is_message]
			if turn then
				turn.found = found[is_message]
				if turns[1] == turn then
					run_first(doneCx)
				end
			end
		end
	end

	local is_looking = layout ~= nil and (may_send or not is_alone)
	if layout and is_looking then
		local first: { [string]: any }? = nil
		local state: any = nil
		local function prove_when_ready(nowCx: WindowCx)
			if not first or state == nil then
				return
			end
			first.state = state
			if os.clock() - asked > READ_WITHIN_SECONDS then
				return finish(true)(nil, nowCx, false)
			end
			prove(layout, summoned, place, first, nowCx, finish(true))
		end
		if may_send and #layout.floats > 0 then
			ctl({ "state" }, function(reply, nowCx)
				state = reply or false
				prove_when_ready(nowCx)
			end)
		elseif may_send then
			state = false
		end
		ask_all({
			pick = { "pick", tostring(place.x), tostring(place.y) },
			dump = { "dump", DRAWN },
		}, function(replies, nowCx)
			first = replies
			if not is_alone then
				identify(layout, summoned, place, replies.pick, replies.dump, nowCx, function(pane, doneCx, is_outside)
					if arrangement(current_layout(doneCx)) ~= arrangement(layout) then -- 찾는 사이 탭이나 칸이 바뀌었다
						pane, is_outside = nil, false
					end
					finish(false)(pane, doneCx, is_outside)
				end)
			end
			prove_when_ready(nowCx)
		end)
	end
	return function(nowCx, is_message, act)
		local turn: Turn = { act = act, is_message = is_message, found = found[is_message] }
		if not is_looking or (is_message and not may_send) or (is_alone and not is_message) then
			turn.found = { is_outside = false }
		end
		table.insert(turns, turn)
		if not turn.found then
			waiting[is_message] = turn
			tern.timer((asked + GIVE_UP_SECONDS - os.clock()) * 1000, function(lateCx)
				give_up(turn, assert(lateCx))
			end)
		elseif turns[1] == turn then
			run_first(nowCx)
		end
	end
end
