--!strict
-- Tern은 터미널 위의 마우스를 플러그인에 알려 주지 않으므로 보조 프로그램이 좌표를 한 줄씩 보낸다.
-- 보조 프로그램의 소스는 gesture.rs 하나다. 실행 파일을 찾고 내려받는 일은 helper.luau가 한다.

local with_helper = require("./helper")
require("./messages")
local find_pane = require("./panes")
local settings = require("./settings")
require("./update")
local t = tern.i18n.t
local MIN_STROKE_PX = 16
-- 좌표가 정수라서 4px마다 받는 점을 모두 이으면 선이 계단처럼 꺾인다. 이 간격으로 점을 골라 그 사이를 곡선으로 잇는다.
local BEND_SPACING_PX = 12

local viewBox = ""
local width, height = 0, 0 -- 긋기 시작할 때의 창 크기
local curve = ""
local color = ""
local bendX, bendY = 0, 0
local strokes = ""
local label = ""
local continuations: { settings.Continuation } = {}
local anchorX, anchorY = 0, 0
local with_pane: settings.WithPane -- 긋기 시작한 자리의 칸. 옆 칸까지 그어도 바뀌지 않는다

local function direction(dx: number, dy: number): string?
	local ax, ay = math.abs(dx), math.abs(dy)
	local isDiagonal = math.min(ax, ay) > math.max(ax, ay) * 0.6
	if isDiagonal then
		return nil
	end
	if ax > ay then
		return if dx > 0 then "R" else "L"
	end
	return if dy > 0 then "D" else "U"
end

local function model(trail: string)
	return { viewBox = viewBox, color = color, trail = trail, label = label, continuations = continuations }
end

local function begin(x: number, y: number, cx: WindowCx)
	with_pane = find_pane(cx, { x = x, y = y, width = width, height = height }, settings.has_message())
	curve, strokes, label, continuations = `M{x} {y}`, "", "", {}
	bendX, bendY = x, y
	anchorX, anchorY = x, y
	color = settings.color()
	settings.begin_stroke()
	tern.ui.mount("trail", { slot = "overlay.panel", model = model(curve) })
end

local function extend(x: number, y: number, cx: WindowCx)
	if math.max(math.abs(x - bendX), math.abs(y - bendY)) >= BEND_SPACING_PX then
		curve ..= `Q{bendX} {bendY} {(bendX + x) / 2} {(bendY + y) / 2}`
		bendX, bendY = x, y
	end
	local dx, dy = x - anchorX, y - anchorY
	if math.max(math.abs(dx), math.abs(dy)) >= MIN_STROKE_PX then
		anchorX, anchorY = x, y
		local dir = direction(dx, dy)
		if dir and string.sub(strokes, -1) ~= dir then
			strokes ..= dir
			label = settings.arrows(strokes) .. "  " .. settings.hint(cx, strokes)
			continuations = settings.continuations(cx, strokes)
		end
	end
	tern.ui.update("trail", model(`{curve}Q{bendX} {bendY} {x} {y}`))
end

local function finish(cx: WindowCx)
	tern.ui.unmount("trail")
	if not settings.take_new(cx, strokes) then
		settings.run(cx, strokes, with_pane)
	end
end

-- Tern은 플러그인에 창 핸들을 알려 주지 않는다. 보조 프로그램이 자기 창을 찾을 때까지만 창 제목을 표식으로 바꾼다.
local marker: string? = nil
tern.chrome.window_title(function()
	return marker
end)

with_helper(function(path: string)
	local helper = tern.process.spawn({ path, tostring(MIN_STROKE_PX) }, {
		cwd = tern.plugin.data, -- 정하지 않으면 플러그인 폴더에서 돌아서, 윈도우가 그 폴더를 잠가 업데이트가 실패한다
		stdout = function(line: string, maybeCx: WindowCx?)
			local cx = assert(maybeCx)
			if line == "ready" then
				marker = nil
				tern.chrome.refresh()
				if tern.kv.get("hint_pending") then
					tern.kv.set("hint_pending", nil)
					local palette_key = if tern.runtime.os == "macos" then "⌘K" else "Ctrl+Shift+P"
					cx:toast("success", t("installed"), t("installed_how", { key = palette_key }))
				end
			elseif line == "up" then
				finish(cx)
			elseif line == "cancel" then
				tern.ui.unmount("trail")
			elseif line == "wheel up" then
				cx:command("previous_tab")
			elseif line == "wheel down" then
				cx:command("next_tab")
			else
				local kind, x, y = string.match(line, "^(%a+) (%-?%d+) (%-?%d+)$")
				if kind == "size" then
					viewBox = `0 0 {x} {y}`
					width, height = tonumber(x) :: number, tonumber(y) :: number
				elseif kind == "down" then
					begin(tonumber(x) :: number, tonumber(y) :: number, cx)
				elseif kind == "move" then
					extend(tonumber(x) :: number, tonumber(y) :: number, cx)
				else
					error("unknown line from the helper: " .. line)
				end
			end
		end,
		exit = function(result: SpawnExit, cx: WindowCx?)
			assert(cx):toast("error", t("stopped"), t("restart", { error = result.stderr }))
		end,
	})
	marker = `tern-gestures-{helper.pid}`
	tern.chrome.refresh()
end)
