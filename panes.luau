--!strict
-- 화면의 한 점에 어느 칸이 있는지 찾는다.
-- 플러그인 함수는 칸의 번호와 나뉜 모양만, 창 명령은 칸이 그려진 자리만 알려 준다. 둘을 잇는 값이 없어 나뉜 순서로 맞춘다.

local ctl = require("./ctl")

type Rect = { number } -- x, y, 너비, 높이
type Drawn = { classes: string, rect: Rect } -- 화면에 그려진 칸
--- `is_outside`는 칸이 아닌 곳이었다는 뜻이다. `pane`이 nil이고 `is_outside`도 아니면 어느 칸인지 알 수 없다.
export type Act = (pane: number?, cx: WindowCx, is_outside: boolean) -> ()

-- 떠 있는 칸은 가만히 있을 때 조금 줄어든 크기로 그려진다. 나란히 펼친 칸 사이의 거리보다는 훨씬 작다.
local FLOAT_SHRINK_PX = 32

--- 창 명령이 알려 준 요소가 칸이거나 칸 안에 있으면 그 칸의 클래스와 순서.
local function pane_section(element: any): (string?, string?)
	local classes = string.match(element.path, "%.tn%-stage[^>]*>section(%.tn%-pane[^>]*)")
	return classes and classes .. ".", string.match(element.nth, "section:nth%-of%-type%(%d+%)")
end

local function has(classes: string, class: string): boolean
	return string.find(classes, `.{class}.`, 1, true) ~= nil
end

local function count_tiles(node: TabTree): number
	return if node.pane then 1 else count_tiles(node[1]) + count_tiles(node[2])
end

--- `tiles`는 `node` 아래의 칸이 그려진 자리 전부이고, `hit`은 그중 하나다.
--- 나눈 선의 앞쪽 칸은 모두 뒤쪽 칸보다 앞에 있으므로 순서만으로 가른다. 비율로 계산하면 칸의 최소 크기와 여백 때문에 어긋난다.
local function tile_at(node: TabTree, tiles: { Drawn }, hit: Drawn): number
	if node.pane then
		return node.pane
	end
	local axis = if node.split == "right" then 1 else 2
	table.sort(tiles, function(a, b)
		return a.rect[axis] < b.rect[axis]
	end)
	local first = count_tiles(node[1])
	if assert(table.find(tiles, hit)) <= first then
		return tile_at(node[1], table.move(tiles, 1, first, 1, {}), hit)
	end
	return tile_at(node[2], table.move(tiles, first + 1, #tiles, 1, {}), hit)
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
local function float_at(pips: { any }, floats: { Drawn }, hit: Drawn, stage: Rect): number?
	local found = nil
	for _, float in floats do
		if has(float.classes, "pip-peek") then -- 겹쳐 쌓여 끝만 보이는 칸. 앞의 칸과 자리가 같아 가를 수 없다
			continue
		end
		local x, y, width, height = table.unpack(float.rect)
		local pane = nil
		for _, pip in pips do
			if pip.deck == "whole" and type(pip.rect) == "table" then
				local left, top = stage[1] + pip.rect[1], stage[2] + pip.rect[2]
				local gap = math.max(
					math.abs(left - x),
					math.abs(top - y),
					math.abs(left + pip.rect[3] - x - width),
					math.abs(top + pip.rect[4] - y - height)
				)
				if gap <= FLOAT_SHRINK_PX then
					if pane then
						return nil
					end
					pane = pip.id
				end
			end
		end
		if not pane then
			return nil
		end
		if float == hit then
			found = pane
		end
	end
	return found
end

local function find(layout: TabLayout, x: number, y: number, done: Act)
	local picked: any = nil -- (x, y)에서 맨 앞에 그려진 요소
	local drawn: { any }? = nil

	local function identify(cx: WindowCx)
		if not picked or not drawn then
			return
		end
		if not picked.path or #drawn == 0 then -- 창 명령이 답하지 않았다
			return done(nil, cx, false)
		end
		local classes, nth = pane_section(picked)
		if not classes or has(classes, "glimpse") then -- glimpse는 탭 위에 잠깐 띄운 편집기다
			return done(nil, cx, true)
		end
		if has(classes, "on") then
			return done(cx.session:focused(), cx, false)
		end
		if has(classes, "summoned") then -- 다른 탭에서 불려 나온 칸이 여럿 겹쳤을 때 뒤의 것
			return done(nil, cx, false)
		end

		local stage: Rect? = nil
		local tiles: { Drawn }, floats: { Drawn } = {}, {}
		local hit: Drawn? = nil
		for _, element in drawn do
			local pane_classes, pane_nth = pane_section(element)
			if not pane_classes then
				stage = element.rect
				continue
			end
			local pane = { classes = pane_classes, rect = element.rect }
			table.insert(if has(pane_classes, "pip") then floats else tiles, pane)
			if pane_nth == nth then
				hit = pane
			end
		end
		if not hit or not stage then
			return done(nil, cx, false)
		end
		if not has(hit.classes, "pip") then
			if layout.zoomed then
				return done(zoomed_tile(layout), cx, false)
			end
			local is_whole = #tiles == count_tiles(layout.root) -- 그사이 칸이 열리거나 닫혔으면 다르다
			return done(if is_whole then tile_at(layout.root, tiles, hit) else nil, cx, false)
		end
		ctl({ "state" }, function(state, stateCx)
			done(if state then float_at(state.pips, floats, hit, stage) else nil, stateCx, false)
		end)
	end

	ctl({ "pick", tostring(x), tostring(y) }, function(reply, cx)
		picked = reply or {}
		identify(cx)
	end)
	ctl({ "dump", ".tn-stage, .tn-stage>.tn-pane:not(.off)" }, function(reply, cx)
		drawn = if reply then reply.elements else {}
		identify(cx)
	end)
end

local function current_layout(cx: WindowCx): TabLayout?
	local focused = cx.session:focused()
	local tab = focused and cx.session:tab_of(focused)
	return if tab then cx.session:layout(tab) else nil
end

--- (x, y)에 있는 칸을 찾기 시작한다. 창 명령이 0.1초쯤 걸리므로 긋기 시작할 때 부른다.
--- 돌려준 함수에 할 일을 넘기면 찾은 뒤에 한 번 부른다.
--- 칸이 하나뿐이면 입력 위치를 옮길 곳이 없다. `must_know`가 아니면 묻지 않고 바로 nil을 주어 동작이 늦어지지 않게 한다.
return function(cx: WindowCx, x: number, y: number): (cx: WindowCx, must_know: boolean, act: Act) -> ()
	local layout = current_layout(cx)
	local before = tern.json.encode(layout)
	local is_alone = not layout or (layout.root.pane ~= nil and #layout.floats == 0)
	local result: { pane: number?, is_outside: boolean }? = nil
	local waiting: Act? = nil

	local function start(at: TabLayout)
		find(at, x, y, function(pane, doneCx, is_outside)
			if tern.json.encode(current_layout(doneCx)) ~= before then -- 찾는 사이 탭이나 칸이 바뀌었다
				pane, is_outside = nil, false
			end
			result = { pane = pane, is_outside = is_outside }
			if waiting then
				waiting(pane, doneCx, is_outside)
			end
		end)
	end

	if layout and not is_alone then
		start(layout)
	end
	return function(nowCx, must_know, act)
		if result then
			act(result.pane, nowCx, result.is_outside)
		elseif not layout or (is_alone and not must_know) then
			act(nil, nowCx, false)
		else
			waiting = act
			if is_alone then
				start(layout)
			end
		end
	end
end
