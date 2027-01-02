--!strict
-- 보조 프로그램의 경로를 넘겨준다. 없으면 배포판에서 한 번 내려받아 플러그인의 데이터 폴더에 둔다.
-- 윈도우는 실행 중인 파일이 든 폴더를 잠근다. 플러그인 폴더에 두면 업데이트와 삭제가 실패한다.

local t = tern.i18n.t

-- gesture.rs를 고쳐 새 배포판을 냈을 때만 해시와 함께 바꾼다.
local RELEASE = "v0.1.0"
local BUILDS: { [string]: { name: string, sha256: string } } = {
	windows = { name = "gesture.exe", sha256 = "d293b987461b96502b4a7ea415c6fd1bc1512347711448f2a978b6eb4432c614" },
	macos = { name = "gesture", sha256 = "7ef1562ac7252c2c71b89f68ac74e226a73eeb2f9f4dc7383be390d5bb1b4f8c" },
}

return function(run: (path: string) -> ())
	local build = BUILDS[tern.runtime.os]
	if not build then
		error(t("unsupported"), 0) -- 0을 빼면 앞에 파일 경로가 붙어 알림에서 문구가 잘린다
	end

	-- build.cmd나 build.sh로 직접 만든 파일이 있으면 그것을 쓴다.
	if tern.fs.exists(build.name) then
		run(tern.plugin.dir .. "/" .. build.name)
		return
	end

	local path = `{tern.plugin.data}/{RELEASE}-{build.name}`
	local function launch()
		if tern.runtime.os == "windows" then
			run(path)
			return
		end
		tern.process.run({ "chmod", "+x", path }, function()
			run(path)
		end)
	end
	local function is_downloaded(): boolean
		return tern.fs.exists(path) and tern.sha256(tern.fs.read(path)) == build.sha256
	end

	if is_downloaded() then
		launch()
		return
	end
	local function fail(problem: string, cx: WindowCx?)
		assert(cx):toast("error", t("download_failed"), t("download_retry", { error = problem }))
	end
	tern.fetch(`https://github.com/zhsks311/tern-gestures/releases/download/{RELEASE}/{build.name}`, function(result: FetchResult, cx: WindowCx?)
		local problem = result.error
		if not problem and result.status ~= 200 then
			problem = `HTTP {result.status}`
		elseif not problem and tern.sha256(result.body) ~= build.sha256 then
			problem = t("hash_mismatch")
		end
		if problem then
			fail(problem, cx)
			return
		end
		-- 다른 창이 먼저 받아 실행하고 있을 수 있다
		local writing = if is_downloaded() then nil else tern.fs.write(path, result.body)
		if not writing then -- Tern 1.0.7까지는 다 쓴 뒤에 nil을 돌려준다
			launch()
			return
		end
		-- 1.0.8부터는 쓰는 도중에 돌아온다. 윈도우는 쓰고 있는 파일을 실행하지 못한다
		writing:next(function(_, write_problem: string?, writeCx: WindowCx?)
			if write_problem then
				fail(write_problem, writeCx)
			else
				launch()
			end
		end)
	end)
end
