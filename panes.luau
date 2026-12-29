--!strict
-- 화면의 한 점에 어느 칸이 있는지 찾는다.
-- 플러그인 함수는 칸의 번호와 나뉜 모양만, 창 명령은 칸이 그려진 자리만 알려 준다. 둘을 잇는 값이 없어 나뉜 순서로 맞춘다.

local ctl = require("./ctl")

type Rect = { number } -- x, y, 너비, 높이
type Act = (pane: number?, cx: WindowCx) -> ()

local function contains(rect: Rect, x: number, y: number): boolean
	return x >= rect[1] and x < rect[1] + rect[3] and y >= rect[2] and y < rect[2] + rect[4]
end

local function count_tiles(node: TabTree): number
	return if node.pane then 1 else count_tiles(node[1]) + count_tiles(node[2])
end

--- `rects`는 `node` 아래의 칸이 그려진 자리 전부이고, `hit`은 그중 하나다.
--- 나눈 선의 앞쪽 칸은 모두 뒤쪽 칸보다 앞에 있으므로 순서만으로 가른다. 비율로 계산하면 칸의 최소 크기와 여백 때문에 어긋난다.
local function tile_at(node: TabTree, rects: { Rect }, hit: Rect): number
	if node.pane then
		return node.pane
	end
	local axis = if node.split == "right" then 1 else 2
	table.sort(rects, function(a, b)
		return a[axis] < b[axis]
	end)
	local first = count_tiles(node[1])
	if assert(table.find(rects, hit)) <= first then
		return tile_at(node[1], table.move(rects, 1, first, 1, {}), hit)
	end
	return tile_at(node[2], table.move(rects, first + 1, #rects, 1, {}), hit)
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

--- `pips`는 `floats`와 순서가 같다. 숨었거나 옆으로 치운 칸에는 자리(rect)가 없다.
--- 겹치면 입력 위치가 있는 칸이 맨 앞이고, 나머지는 slot이 작은 칸이 앞이다.
local function float_at(floats: { Float }, pips: { any }, x: number, y: number): number?
	local front, front_slot = nil, math.huge
	for index, pip in pips do
		if type(pip.rect) == "table" and contains(pip.rect, x, y) then
			local slot = if pip.mode == "glance" then pip.slot else -1
			if slot < front_slot then
				front, front_slot = floats[index].pane, slot
			end
		end
	end
	return front
end

local function find(cx: WindowCx, x: number, y: number, done: Act)
	local focused = cx.session:focused()
	local tab = focused and cx.session:tab_of(focused)
	local layout = tab and cx.session:layout(tab)
	if not layout or (layout.root.pane and #layout.floats == 0) then -- 칸이 하나뿐이면 옮길 곳이 없다. 묻느라 동작이 늦어지지 않게 한다
		return done(nil, cx)
	end
	ctl({ "dump", ".tn-stage, .tn-stage>.tn-pane:not(.pip):not(.off)" }, function(reply, dumpCx)
		local stage: Rect? = nil
		local rects: { Rect } = {}
		local hit: Rect? = nil
		for _, element in if reply then reply.elements else {} do
			local rect = element.rect
			if not string.find(element.path, ".tn-pane", 1, true) then
				stage = rect
			else
				table.insert(rects, rect)
				if contains(rect, x, y) then
					hit = rect
				end
			end
		end
		local tile = nil
		if hit and layout.zoomed then
			tile = zoomed_tile(layout)
		elseif hit and #rects == count_tiles(layout.root) then -- 그사이 칸이 열리거나 닫혔으면 다르다
			tile = tile_at(layout.root, rects, hit)
		end
		if #layout.floats == 0 or not stage then
			return done(tile, dumpCx)
		end
		ctl({ "state" }, function(state, stateCx)
			if not state or #state.pips ~= #layout.floats then
				return done(nil, stateCx)
			end
			done(float_at(layout.floats, state.pips, x - stage[1], y - stage[2]) or tile, stateCx)
		end)
	end)
end

--- (x, y)에 있는 칸을 찾기 시작한다. 창 명령이 0.1초쯤 걸리므로 긋기 시작할 때 부른다.
--- 돌려준 함수에 할 일을 넘기면 찾은 뒤에 한 번 부른다. 칸이 아닌 곳이거나, 칸이 하나뿐이거나, 알 수 없으면 nil을 준다.
return function(cx: WindowCx, x: number, y: number): (cx: WindowCx, act: Act) -> ()
	local is_done = false
	local found: number? = nil
	local waiting: Act? = nil
	find(cx, x, y, function(pane, doneCx)
		is_done, found = true, pane
		if waiting then
			waiting(pane, doneCx)
		end
	end)
	return function(nowCx, act)
		if is_done then
			act(found, nowCx)
		else
			waiting = act
		end
	end
end
