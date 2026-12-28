--!strict
-- omp 대화에 문장을 보낸다.

local t = tern.i18n.t

--- omp 입력창에 쓰던 글. 이 칸에 omp의 입력창이 없으면 nil.
local function draft_in(cx: WindowCx, pane: number): string?
	local dock: any = cx.session:surface(pane, { root = "dock" })
	if not dock or dock.surface.role ~= "omp.session" then
		return nil
	end
	local function find(node: any): string?
		if node.k == "editor" then
			return node.p.text
		end
		for _, child in node.c or {} do
			local text = find(child)
			if text then
				return text
			end
		end
		return nil
	end
	return find(dock.main)
end

return function(cx: WindowCx, message: string)
	local pane = cx.session:focused()
	if pane and draft_in(cx, pane) == "" then -- Tern은 문장을 보내면서 쓰던 글을 지운다
		local status = cx.agents:try_ask(pane, message).status
		if status == "accepted" or status == "queued" then
			return
		end
	end
	cx:toast("warning", t("not_sent"), t("not_sent_why"))
end
