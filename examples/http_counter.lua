-- HTTP example. Asks http://127.0.0.1:8080/counter once a second and shows the reply.
-- HTTP is off by default in the simulator: tick "Allow HTTP to localhost" (or pass --allow-http)
-- and run any local server, e.g. `python3 -m http.server 8080` (then use "/" as the path).
-- With HTTP off, or with no server, the reply is "connect(): Connection refused" like in-game.
path = "/counter"
reply = "WAITING"
t = 0

function onTick()
	t = t + 1
	if t % 60 == 1 then
		async.httpGet(8080, path)
	end
end

function httpReply(port, request, response)
	reply = response
	debug.log("reply from " .. port .. request .. ": " .. response)
end

function onDraw()
	screen.setColor(0, 0, 30)
	screen.drawClear()
	screen.setColor(255, 255, 255)
	screen.drawTextBox(2, 2, screen.getWidth() - 4, screen.getHeight() - 4, reply, -1, -1)
end
