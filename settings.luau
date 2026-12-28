--!strict
-- 사용자가 고른 제스처와 선 색을 읽고, 명령 팔레트에서 바꾸게 한다.
-- 바꾼 것만 데이터 폴더(tern.kv)에 둔다. 플러그인을 다시 설치하거나 업데이트해도 남는다.

local command_items = require("./commands")
local DEFAULTS = require("./gestures")
local t = tern.i18n.t

local ARROWS = { L = "←", R = "→", U = "↑", D = "↓" }
local THEME_COLOR = "currentColor"
local COLORS = {
	{ name = "red", value = "#ef4444" },
	{ name = "orange", value = "#f97316" },
	{ name = "yellow", value = "#eab308" },
	{ name = "green", value = "#22c55e" },
	{ name = "blue", value = "#3b82f6" },
	{ name = "purple", value = "#a855f7" },
	{ name = "pink", value = "#ec4899" },
}
local DRAW_WITHIN_SECONDS = 15

local drawing_new_until = 0
local is_new_stroke = false -- 긋기 시작할 때 정한다. 놓을 때 정하면, 긋는 도중 시간이 지난 획이 원래 명령을 실행한다

local settings = {}

function settings.arrows(strokes: string): string
	return (string.gsub(strokes, ".", ARROWS))
end

function settings.color(): string
	return tern.kv.get("color") or THEME_COLOR
end

function settings.command_for(strokes: string): string?
	local changed = (tern.kv.get("gestures") or {})[strokes]
	if changed == nil then
		return DEFAULTS[strokes]
	end
	return changed or nil -- 사용자가 비운 제스처는 false로 저장한다
end

-- 명령을 등록한 플러그인이 꺼졌거나 지워졌으면 nil이다.
local function label_of(cx: WindowCx, command: string?): string?
	local ok, action = pcall(function()
		return cx.actions:describe(assert(command))
	end)
	return if ok then action.label else nil
end

function settings.begin_stroke()
	is_new_stroke = os.clock() < drawing_new_until
end

function settings.hint(cx: WindowCx, strokes: string): string
	if is_new_stroke then
		return t("new_gesture")
	end
	return label_of(cx, settings.command_for(strokes)) or t("no_action")
end

function settings.run(cx: WindowCx, strokes: string)
	local command = settings.command_for(strokes)
	if not command or not label_of(cx, command) then
		return
	end
	if string.sub(command, 1, 7) == "plugin." then
		cx:action(command)
	else
		cx:command(command) -- cx:action은 실행 중인 프로그램이 있는 탭도 묻지 않고 닫는다
	end
end

local function choose_command(cx: WindowCx, strokes: string)
	local current = settings.command_for(strokes)
	local items = command_items(cx, current)
	if DEFAULTS[strokes] then
		table.insert(items, 1, { label = t("no_action"), command = false, current = current == nil })
	elseif (tern.kv.get("gestures") or {})[strokes] ~= nil then
		table.insert(items, 1, { label = t("delete_gesture") }) -- command가 없어서, 고르면 저장한 값이 지워진다
	end
	cx:pick({ items = items, placeholder = t("choose_command", { strokes = settings.arrows(strokes) }), action = t("save") }):next(function(chosen, _, pickedCx)
		if not chosen then
			return
		end
		local changed = tern.kv.get("gestures") or {}
		changed[strokes] = chosen.command
		tern.kv.set("gestures", changed)
		local result = if chosen.command == nil then t("gesture_deleted") else chosen.label
		pickedCx:toast("success", `{settings.arrows(strokes)}  {result}`)
	end)
end

local function ask_to_draw(cx: WindowCx, level: ToastLevel, text: string)
	drawing_new_until = os.clock() + DRAW_WITHIN_SECONDS
	cx:toast(level, text, t("draw_how"))
end

-- 새 제스처를 그어 달라고 한 뒤 처음 그은 획이면, 실행하지 않고 연결할 명령을 묻는다.
function settings.take_new(cx: WindowCx, strokes: string): boolean
	if not is_new_stroke then
		return false
	end
	if strokes == "" then -- 대각선은 방향으로 읽지 않는다
		ask_to_draw(cx, "warning", t("draw_again"))
		return true
	end
	drawing_new_until = 0
	choose_command(cx, strokes)
	return true
end

local function save_color(cx: WindowCx, color: string?)
	tern.kv.set("color", color)
	cx:toast("success", t("color_saved"))
end

local function choose_color(cx: WindowCx)
	local current = settings.color()
	local items: { PickItem } = { { label = t("theme_color"), current = current == THEME_COLOR } }
	for _, color in COLORS do
		table.insert(items, { label = t(color.name), detail = color.value, value = color.value, current = color.value == current })
	end
	table.insert(items, { label = t("custom_color"), is_custom = true })
	cx:pick({ items = items, placeholder = t("line_color"), action = t("save") }):next(function(chosen, _, pickedCx)
		if not chosen then
			return
		end
		if not chosen.is_custom then
			save_color(pickedCx, chosen.value)
			return
		end
		pickedCx:prompt({ placeholder = "#ff8800", action = t("save") }):next(function(typed, _, typedCx)
			if not typed then
				return
			end
			local color = string.match(typed, "^%s*(#%x%x%x%x%x%x)%s*$")
			if color then
				save_color(typedCx, color)
			else
				typedCx:toast("error", t("bad_color"), t("bad_color_how"))
			end
		end)
	end)
end

local function all_strokes(): { string }
	local found: { [string]: boolean } = {}
	for strokes in DEFAULTS do
		found[strokes] = true
	end
	for strokes in tern.kv.get("gestures") or {} do
		found[strokes] = true
	end
	local sorted: { string } = {}
	for strokes in found do
		table.insert(sorted, strokes)
	end
	table.sort(sorted, function(a, b)
		return if #a == #b then a < b else #a < #b
	end)
	return sorted
end

tern.command({
	id = "edit",
	title = t("edit_title"),
	icon = "pencil",
	run = function(cx: WindowCx)
		local items: { PickItem } = {
			{
				label = t("add_gesture"),
				choose = function(pickedCx: WindowCx)
					ask_to_draw(pickedCx, "info", t("draw_now"))
				end,
			},
		}
		for _, strokes in all_strokes() do
			table.insert(items, {
				label = settings.arrows(strokes),
				detail = label_of(cx, settings.command_for(strokes)) or t("no_action"),
				group = t("gestures"),
				choose = function(pickedCx: WindowCx)
					choose_command(pickedCx, strokes)
				end,
			})
		end
		table.insert(items, { label = t("line_color"), group = t("more"), choose = choose_color })
		table.insert(items, {
			label = t("reset"),
			group = t("more"),
			choose = function(pickedCx: WindowCx)
				tern.kv.set("gestures", nil)
				tern.kv.set("color", nil)
				pickedCx:toast("success", t("reset_done"))
			end,
		})
		cx:pick({ items = items, placeholder = t("edit_title"), action = t("change") }):next(function(chosen, _, pickedCx)
			if chosen then
				chosen.choose(pickedCx)
			end
		end)
	end,
})

return settings
