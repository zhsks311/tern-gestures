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

--- `pane`의 omp에 보내고, 보냈으면 true를 준다. 보내지 않았으면 이유를 알린다. `pane`과 `is_outside`는 panes.luau가 찾은 결과다.
return function(cx: WindowCx, message: string, pane: number?, is_outside: boolean): boolean
	if pane and draft_in(cx, pane) == "" then -- Tern은 문장을 보내면서 쓰던 글을 지운다
		local status = cx.agents:try_ask(pane, message).status
		if status == "accepted" or status == "queued" then
			return true
		end
	end
	local why = if is_outside then "not_sent_outside" elseif pane then "not_sent_why" else "not_sent_unknown"
	cx:toast("warning", t("not_sent"), t(why))
	return false
end
