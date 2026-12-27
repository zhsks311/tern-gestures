--!strict
type Model = { viewBox: string, color: string, trail: string, label: string }

-- Tern 설정에서 antialias를 끄면 선 하나로 그린 가장자리가 계단처럼 보인다.
-- 굵기가 조금씩 다른 반투명 선을 겹쳐 가장자리로 갈수록 옅어지게 한다. 눈에 보이는 굵기는 3px이다.
local LAYERS = {
	{ width = 3.75, opacity = 0.25 },
	{ width = 3.25, opacity = 0.33 },
	{ width = 2.75, opacity = 0.5 },
	{ width = 2.25, opacity = 1 },
}

-- Tern 1.0.4의 ui.canvas는 경로(path)를 제 위치에 그리지 못해 SVG로 그린다.
-- Tern은 이 화면을 UI 글자 크기에 맞춰 확대한다(13px이 1배). viewBox를 창 크기로 두어야 확대와 상관없이 포인터 자리에 그려진다.
local function draw(ui: PaneUI, model: Model)
	local paths = ""
	for _, layer in LAYERS do
		paths ..= `<path d="{model.trail}" fill="none" stroke="{model.color}" stroke-width="{layer.width}" stroke-opacity="{layer.opacity}" stroke-linecap="round" stroke-linejoin="round"/>`
	end
	ui.svg("trail", `<svg width="100%" height="100%" viewBox="{model.viewBox}" preserveAspectRatio="none">{paths}</svg>`)
	ui.text("label", model.label)
end

return {
	mount = function(ui: PaneUI, model: Model)
		ui.el("trail", "", "div")
		ui.classes("trail", "trail")
		ui.el("label", "", "div")
		ui.classes("label", "label")
		draw(ui, model)
	end,
	update = draw,
}
