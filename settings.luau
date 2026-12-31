--!strict
-- 사용자가 고른 제스처와 선 색을 읽고, 명령 팔레트에서 바꾸게 한다.
-- 바꾼 것만 데이터 폴더(tern.kv)에 둔다. 플러그인을 다시 설치하거나 업데이트해도 남는다.

local command_items = require("./commands")
local DEFAULTS = require("./gestures")
local panes = require("./panes")
local send_message = require("./send")
local t = tern.i18n.t

type Action = string | { message: string } -- 실행할 명령의 이름, 또는 omp에 보낼 문장
export type WithPane = (cx: WindowCx, is_message: boolean, act: panes.Act) -> ()
export type Continuation = { strokes: string, action: string } -- 더 그을 방향의 화살표와, 그러면 실행할 동작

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

local function action_for(strokes: string): Action?
	local changed = (tern.kv.get("gestures") or {})[strokes]
	if changed == nil then
		return DEFAULTS[strokes]
	end
	return changed or nil -- 사용자가 비운 제스처는 false로 저장한다
end

--- 문장을 보내는 제스처가 하나라도 있는가.
function settings.has_message(): boolean
	for _, action in tern.kv.get("gestures") or {} do
		if type(action) == "table" then
			return true
		end
	end
	return false
end

-- 명령을 등록한 플러그인이 꺼졌거나 지워졌으면 nil이다.
local function label_of(cx: WindowCx, action: Action?): string?
	if type(action) == "table" then
		return t("send", { message = action.message })
	end
	local ok, command = pcall(function()
		return cx.actions:describe(assert(action))
	end)
	return if ok then command.label else nil
end

function settings.begin_stroke()
	is_new_stroke = os.clock() < drawing_new_until
end

function settings.hint(cx: WindowCx, strokes: string): string
	if is_new_stroke then
		return t("new_gesture")
	end
	return label_of(cx, action_for(strokes)) or t("no_action")
end

local function is_in_view(cx: WindowCx, pane: number): boolean
	local focused = cx.session:focused()
	return focused ~= nil and cx.session:tab_of(pane) == cx.session:tab_of(focused) -- 찾는 사이 닫히거나 탭이 바뀌었을 수 있다
end

--- 명령은 그은 자리의 칸으로 입력 위치를 옮긴 뒤 실행한다. 칸이 아닌 곳에서 그었으면 옮기지 않는다.
--- 문장은 그은 자리의 칸을 알고 그 칸이 아직 보일 때만 그 칸에 보내고, 보낸 뒤에 입력 위치를 옮긴다.
function settings.run(cx: WindowCx, strokes: string, with_pane: WithPane)
	local action = action_for(strokes)
	if not action or not label_of(cx, action) then
		return
	end
	if type(action) == "table" then
		with_pane(cx, true, function(pane, paneCx, is_outside)
			if pane and not is_in_view(paneCx, pane) then
				pane = nil
			end
			if send_message(paneCx, action.message, pane, is_outside) then
				paneCx.layout:focus(assert(pane))
			end
		end)
		return
	end
	with_pane(cx, false, function(pane, paneCx)
		if pane and is_in_view(paneCx, pane) then
			paneCx.layout:focus(pane)
		end
		if string.sub(action, 1, 7) == "plugin." then
			paneCx:action(action)
		else
			paneCx:command(action) -- paneCx:action은 실행 중인 프로그램이 있는 탭도 묻지 않고 닫는다
		end
	end)
end

local function save(cx: WindowCx, strokes: string, action: (Action | boolean)?, result: string)
	local changed = tern.kv.get("gestures") or {}
	changed[strokes] = action
	tern.kv.set("gestures", changed)
	cx:toast("success", `{settings.arrows(strokes)}  {result}`)
end

local function write_message(cx: WindowCx, strokes: string, current: string?)
	cx:prompt({ value = current, placeholder = t("message_example"), action = t("save") }):next(function(typed, _, typedCx)
		local message = string.match(typed or "", "^%s*(.-)%s*$") :: string
		if message ~= "" then
			save(typedCx, strokes, { message = message }, t("send", { message = message }))
		end
	end)
end

local function choose_command(cx: WindowCx, strokes: string)
	local current = action_for(strokes)
	local message = if type(current) == "table" then current.message else nil
	local items = command_items(cx, if type(current) == "string" then current else nil)
	table.insert(items, 1, {
		label = t("write_message"),
		detail = message,
		group = t("group_chat"),
		is_message = true,
		current = message ~= nil,
	})
	if DEFAULTS[strokes] then
		table.insert(items, 1, { label = t("no_action"), command = false, current = current == nil })
	elseif (tern.kv.get("gestures") or {})[strokes] ~= nil then
		table.insert(items, 1, { label = t("delete_gesture") }) -- command가 없어서, 고르면 저장한 값이 지워진다
	end
	cx:pick({ items = items, placeholder = t("choose_command", { strokes = settings.arrows(strokes) }), action = t("save") }):next(function(chosen, _, pickedCx)
		if not chosen then
			return
		end
		if chosen.is_message then
			write_message(pickedCx, strokes, message)
			return
		end
		save(pickedCx, strokes, chosen.command, if chosen.command == nil then t("gesture_deleted") else chosen.label)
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

--- 지금까지 그은 방향에 이어서 그으면 되는 제스처. 짧은 것부터 준다.
function settings.continuations(cx: WindowCx, strokes: string): { Continuation }
	local found: { Continuation } = {}
	if is_new_stroke then
		return found
	end
	for _, longer in all_strokes() do
		if #longer > #strokes and string.sub(longer, 1, #strokes) == strokes then
			local action = label_of(cx, action_for(longer))
			if action then
				table.insert(found, { strokes = settings.arrows(string.sub(longer, #strokes + 1)), action = action })
			end
		end
	end
	return found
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
				detail = label_of(cx, action_for(strokes)) or t("no_action"),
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
