--!strict
-- 그은 방향 → Tern 명령. 방향은 L(왼쪽) R(오른쪽) U(위) D(아래)를 그은 순서대로 붙여 쓴다.
-- 명령 이름은 `tern docs reference/actions`의 Commands 표에 있다. 저장하면 바로 적용된다.
-- plugin.으로 시작하는 것은 플러그인이 등록한 명령이다.
return {
	L = "previous_tab",
	R = "next_tab",
	U = "scroll_top",
	D = "scroll_bottom",
	DR = "close_tab",
	RU = "new_tab",
	LU = "reopen_closed_tab",
	UDU = "plugin.gestures.previous_message",
	DUD = "plugin.gestures.next_message",
} :: { [string]: string }
