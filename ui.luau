--!strict
type Model = {
	viewBox: string,
	color: string,
	trail: string,
	label: string, -- 지금까지 그은 방향과 그 동작. 16px을 긋기 전에는 비어 있다
	continuations: { { strokes: string, action: string } }, -- 이어서 그을 수 있는 방향과 그 동작
}

local shown_label = ""

-- Tern 설정에서 antialias를 끄면 선 하나로 그린 가장자리가 계단처럼 보인다.
-- 굵기가 조금씩 다른 반투명 선을 겹쳐 가장자리로 갈수록 옅어지게 한다. 눈에 보이는 굵기는 3px이다.
local LAYERS = {
	{ width = 3.75, opacity = 0.25 },
	{ width = 3.25, opacity = 0.33 },
	{ width = 2.75, opacity = 0.5 },
	{ width = 2.25, opacity = 1 },
}

local function add(ui: PaneUI, key: string, parent: string, class: string, text: string)
	ui.el(key, parent, "div")
	ui.classes(key, class)
	ui.text(key, text)
end

local function draw_hint(ui: PaneUI, model: Model)
	ui.remove("hint")
	add(ui, "hint", "", "hint", "")
	if #model.continuations > 0 then
		add(ui, "next", "hint", "next", "")
		add(ui, "strokes", "next", "strokes", "")
		add(ui, "actions", "next", "actions", "")
		for index, item in model.continuations do
			add(ui, `strokes-{index}`, "strokes", "", item.strokes)
			add(ui, `action-{index}`, "actions", "", item.action)
		end
	end
	add(ui, "label", "hint", "label", model.label)
end

-- Tern 1.0.4의 ui.canvas는 경로(path)를 제 위치에 그리지 못해 SVG로 그린다.
-- Tern은 이 화면을 UI 글자 크기에 맞춰 확대한다(13px이 1배). viewBox를 창 크기로 두어야 확대와 상관없이 포인터 자리에 그려진다.
local function draw(ui: PaneUI, model: Model)
	local paths = ""
	for _, layer in LAYERS do
		paths ..= `<path d="{model.trail}" fill="none" stroke="{model.color}" stroke-width="{layer.width}" stroke-opacity="{layer.opacity}" stroke-linecap="round" stroke-linejoin="round"/>`
	end
	ui.svg("trail", `<svg width="100%" height="100%" viewBox="{model.viewBox}" preserveAspectRatio="none">{paths}</svg>`)
	if model.label ~= shown_label then -- 방향이 바뀌지 않으면 이어질 동작도 그대로다
		shown_label = model.label
		draw_hint(ui, model)
	end
end

return {
	mount = function(ui: PaneUI, model: Model)
		ui.el("trail", "", "div")
		ui.classes("trail", "trail")
		ui.el("hint", "", "div")
		shown_label = ""
		draw(ui, model)
	end,
	update = draw,
}
