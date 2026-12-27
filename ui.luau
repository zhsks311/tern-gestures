--!strict
type Model = { viewBox: string, trail: string, label: string }

-- Tern 1.0.4의 ui.canvas는 경로(path)를 제 위치에 그리지 못해 SVG로 그린다.
-- Tern은 이 화면을 UI 글자 크기에 맞춰 확대한다(13px이 1배). viewBox를 창 크기로 두어야 확대와 상관없이 포인터 자리에 그려진다.
local function draw(ui: PaneUI, model: Model)
	ui.svg("trail", `<svg width="100%" height="100%" viewBox="{model.viewBox}" preserveAspectRatio="none"><path d="{model.trail}" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg>`)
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
