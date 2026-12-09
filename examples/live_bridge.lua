-- Live debugging bridge for stormworks-lua-simulator-rs.
-- Paste this into a Lua block in the game instead of your own script. Wire everything your
-- script reads into this block's composite input and use its composite output as if it were
-- your script's. In the simulator, open the Live tab and tick "Run live server" (same port).
-- Your script then runs in the simulator on live game data and its outputs come back here,
-- a few ticks late. Wire a monitor's composite into the input to use in-game touch.
PORT = 52700

t, seq, lag, sentAt, retryAt, waiting, fresh = 0, 0, 0, 0, 0, false, false
outN, outB = {}, ""

function onTick()
	t = t + 1
	if fresh then lag, fresh = t - sentAt, false end -- ticks until new outputs are written
	if waiting and t - sentAt > 300 then waiting = false end -- reply lost, ask again
	if not waiting and t >= retryAt then
		local n, b = {}, ""
		for i = 1, 32 do
			local v = input.getNumber(i)
			n[i] = v == 0 and "" or string.gsub(string.format("%.9g", v), "e%+", "e")
			b = b .. (input.getBool(i) and "1" or "0")
		end
		seq = seq + 1
		waiting, sentAt = true, t
		-- only one request in flight: the next one goes out after this reply arrives
		async.httpGet(PORT, "/sw?s=" .. seq .. "&l=" .. lag
			.. "&b=" .. string.gsub(b, "0*$", "")
			.. "&n=" .. string.gsub(table.concat(n, ","), ",*$", ""))
	end
	for i = 1, 32 do
		output.setNumber(i, outN[i] or 0)
		output.setBool(i, string.sub(outB, i, i) == "1")
	end
end

function httpReply(port, request, response)
	waiting, fresh = false, true
	local s, mode, b, n = string.match(response, "^(%d+);(%a);([01]*);(.*)$")
	outN, outB = {}, ""
	if not s then
		retryAt = t + 60 -- simulator not running: outputs off, try again in a second
	elseif mode == "L" then
		outB = b
		local i = 1
		for f in string.gmatch(n .. ",", "([^,]*),") do
			outN[i] = tonumber(f)
			i = i + 1
		end
	end
end
