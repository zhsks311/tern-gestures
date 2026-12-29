--!strict
-- 기본 제스처. 사용자가 바꾼 것은 settings.luau가 따로 저장하므로 이 파일을 고치지 않는다.
-- 그은 방향 → Tern 명령. 방향은 L(왼쪽) R(오른쪽) U(위) D(아래)를 그은 순서대로 붙여 쓴다.
-- 명령 이름은 `tern docs reference/actions`의 Commands 표에 있다.
-- plugin.으로 시작하는 것은 플러그인이 등록한 명령이다.
return {
	L = "previous_tab",
	R = "next_tab",
	U = "plugin.gestures.previous_message",
	D = "plugin.gestures.next_message",
	DR = "close_tab",
	RU = "new_tab",
	LU = "reopen_closed_tab",
	UDU = "scroll_top",
	DUD = "scroll_bottom",
} :: { [string]: string }
