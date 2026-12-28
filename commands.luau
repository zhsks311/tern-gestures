--!strict
-- 제스처에 붙일 명령을 용도별로 묶어 준다.
-- 고르는 창은 입력하기 전에는 앞의 200개만 보여 준다. 그래서 제스처로 쓸 만한 명령을 앞에 두고, 나머지는 이름으로 찾게 한다.

local t = tern.i18n.t

local GROUPS = {
	{
		name = "group_chat",
		commands = {
			"plugin.gestures.previous_message",
			"plugin.gestures.next_message",
			"reply_start",
			"peek_next_waiting",
			"inbox",
		},
	},
	{ name = "group_tabs", commands = { "previous_tab", "next_tab", "new_tab", "close_tab", "reopen_closed_tab", "peek" } },
	{ name = "group_split", commands = { "split_right", "split_down", "zoom", "next_pane", "close_pane" } },
	{ name = "group_scroll", commands = { "scroll_top", "scroll_bottom", "scroll_page_up", "scroll_page_down" } },
	{ name = "group_edit", commands = { "find", "copy", "paste", "files", "open_file" } },
}

return function(cx: WindowCx, current: string?): { PickItem }
	local items: { PickItem } = {}
	local function add(action, group: string)
		table.insert(items, {
			label = action.label,
			detail = action.keys and action.keys[1],
			group = t(group),
			command = action.id,
			current = action.id == current,
		})
	end

	local actions = cx.actions:list()
	local ungrouped = {}
	for _, action in actions do
		ungrouped[action.id] = action
	end
	for _, group in GROUPS do
		for _, id in group.commands do
			local action = ungrouped[id]
			if action then -- Tern 버전에 따라 없는 명령이 있을 수 있다
				ungrouped[id] = nil
				add(action, group.name)
			end
		end
	end
	for _, action in actions do
		if ungrouped[action.id] then
			add(action, "group_other")
		end
	end
	return items
end
