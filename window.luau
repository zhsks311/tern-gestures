--!strict
-- Tern은 터미널 위의 마우스를 플러그인에 알려 주지 않으므로 보조 프로그램이 좌표를 한 줄씩 보낸다.
-- 보조 프로그램의 소스는 gesture.rs 하나다. 실행 파일을 찾고 내려받는 일은 helper.luau가 한다.

local COMMANDS = require("./gestures")
local with_helper = require("./helper")
require("./messages")
local t = tern.i18n.t
local MIN_STROKE_PX = 16
-- 좌표가 정수라서 4px마다 받는 점을 모두 이으면 선이 계단처럼 꺾인다. 이 간격으로 점을 골라 그 사이를 곡선으로 잇는다.
local BEND_SPACING_PX = 12
local ARROWS = { L = "←", R = "→", U = "↑", D = "↓" }

local viewBox = ""
local curve = ""
local bendX, bendY = 0, 0
local strokes = ""
local label = ""
local anchorX, anchorY = 0, 0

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

local function hint(cx: WindowCx): string
	local arrows = string.gsub(strokes, ".", ARROWS)
	local command = COMMANDS[strokes]
	return arrows .. "  " .. (if command then cx.actions:describe(command).label else t("no_action"))
end

local function begin(x: number, y: number)
	curve, strokes, label = `M{x} {y}`, "", ""
	bendX, bendY = x, y
	anchorX, anchorY = x, y
	tern.ui.mount("trail", { slot = "overlay.panel", model = { viewBox = viewBox, trail = curve, label = label } })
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
			label = hint(cx)
		end
	end
	tern.ui.update("trail", { viewBox = viewBox, trail = `{curve}Q{bendX} {bendY} {x} {y}`, label = label })
end

local function finish(cx: WindowCx)
	tern.ui.unmount("trail")
	local command = COMMANDS[strokes]
	if not command then
		return
	end
	if string.sub(command, 1, 7) == "plugin." then
		cx:action(command)
	else
		cx:command(command) -- cx:action은 실행 중인 프로그램이 있는 탭도 묻지 않고 닫는다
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
			elseif line == "up" then
				finish(cx)
			elseif line == "cancel" then
				tern.ui.unmount("trail")
			else
				local kind, x, y = string.match(line, "^(%a+) (%-?%d+) (%-?%d+)$")
				if kind == "size" then
					viewBox = `0 0 {x} {y}`
				elseif kind == "down" then
					begin(tonumber(x) :: number, tonumber(y) :: number)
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
