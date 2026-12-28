--!strict
-- 하루에 한 번 GitHub의 main과 버전을 비교해 새 버전을 알린다. 설치는 사용자가 명령 팔레트에서 실행할 때만 한다.

local t = tern.i18n.t

local REPOSITORY = "github.com/zhsks311/tern-gestures"
local LATEST_MANIFEST = "https://raw.githubusercontent.com/zhsks311/tern-gestures/main/plugin.toml"
local DAY_SECONDS = 24 * 60 * 60
local HOUR_MS = 60 * 60 * 1000

-- 처음 설치하면 바꾸는 방법을 한 번 알려 준다. 보조 프로그램을 받지 못하면 제스처가 켜지지 않으므로, 켜져서 window.luau가 알려 줄 때까지 남겨 둔다.
if tern.kv.get("checked_at") == nil then
	tern.kv.set("hint_pending", true)
end

local function version_of(manifest: string): (string?, number)
	local major, minor, patch = string.match(manifest, 'version = "(%d+)%.(%d+)%.(%d+)"')
	if not major then
		return nil, 0
	end
	local order = (tonumber(major) :: number) * 1e6 + (tonumber(minor) :: number) * 1e3 + (tonumber(patch) :: number)
	return `{major}.{minor}.{patch}`, order
end

local installed, installed_order = version_of(tern.fs.read("plugin.toml"))

local function fetch_latest(done: (latest: string?, is_newer: boolean, cx: WindowCx) -> ())
	tern.fetch(LATEST_MANIFEST, function(result: FetchResult, cx: WindowCx?)
		local latest, order = version_of(if result.status == 200 then result.body else "")
		done(latest, order > installed_order, assert(cx))
	end)
end

local function check_daily()
	tern.timer(HOUR_MS, check_daily)
	if os.time() - (tern.kv.get("checked_at") or 0) < DAY_SECONDS then
		return
	end
	tern.kv.set("checked_at", os.time())
	fetch_latest(function(latest, is_newer, cx)
		if is_newer then
			cx:toast("info", t("update_available", { version = latest }), t("update_how"))
		end
	end)
end

-- 설치하면 Tern이 플러그인을 다시 불러오므로, 끝났다는 알림은 새로 뜬 쪽이 띄운다.
local function install(latest: string, cx: WindowCx)
	-- 직접 만든 보조 프로그램은 플러그인 폴더 안에서 돈다. 윈도우는 도는 프로그램을 지우지 못하게 해서, Tern이 옛 폴더를 지우다 실패로 끝나고 폴더가 남는다.
	if tern.runtime.os == "windows" and tern.fs.exists("gesture.exe") then
		cx:toast("error", t("update_own_build"), t("update_own_build_how"))
		return
	end
	tern.kv.set("updating", true)
	cx:toast("info", t("updating", { version = latest }))
	tern.process.run({ "tern", "plugin", "install", REPOSITORY, "--force" }, { cwd = tern.plugin.data }, function(result, runCx)
		if result.status ~= 0 then
			tern.kv.set("updating", nil)
			assert(runCx):toast("error", t("update_failed"), result.stderr)
		end
	end)
end

if tern.kv.get("updating") then
	tern.kv.set("updating", nil)
	tern.timer(0, function(cx: WindowCx?)
		assert(cx):toast("success", t("updated", { version = installed }))
	end)
end

tern.command({
	id = "update",
	title = t("update_title"),
	icon = "download",
	run = function(cx: WindowCx)
		fetch_latest(function(latest, is_newer, fetchCx)
			if not latest then
				fetchCx:toast("error", t("update_check_failed"))
			elseif is_newer then
				install(latest, fetchCx)
			else
				fetchCx:toast("success", t("up_to_date", { version = installed }))
			end
		end)
	end,
})

check_daily()

return nil
