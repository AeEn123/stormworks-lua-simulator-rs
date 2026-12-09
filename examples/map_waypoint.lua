-- Map with a touch waypoint.
-- Inputs: monitor touch composite (numbers 1-6, on/off 1-2) plus GPS X / GPS Y / compass
-- (turns, 0-1) on number channels 7, 8 and 9. In the simulator, tick "Touch" above the monitor. Tap the map to drop a waypoint; number output 1
-- is the distance to it in metres.
-- Properties:
--   "Zoom"               number  (km across the screen, 0.1 - 50)
--   "Show Waypoint Line" on/off
--   "Title"              text
zoom = property.getNumber("Zoom")
if zoom <= 0 then zoom = 2 end
showLine = property.getBool("Show Waypoint Line")
title = property.getText("Title")

gx, gy, heading = 0, 0, 0
w, h = 96, 64

function onTick()
	w, h = input.getNumber(1), input.getNumber(2)
	gx, gy, heading = input.getNumber(7), input.getNumber(8), input.getNumber(9)
	if input.getBool(1) and w > 0 then
		wx, wy = map.screenToMap(gx, gy, zoom, w, h, input.getNumber(3), input.getNumber(4))
	end
	if wx then
		output.setNumber(1, math.sqrt((wx - gx) ^ 2 + (wy - gy) ^ 2))
	end
end

function onDraw()
	local sw, sh = screen.getWidth(), screen.getHeight()
	local cx, cy = sw / 2, sh / 2
	screen.drawMap(gx, gy, zoom)

	if wx then
		local px, py = map.mapToScreen(gx, gy, zoom, sw, sh, wx, wy)
		screen.setColor(255, 60, 60)
		if showLine then screen.drawLine(cx, cy, px, py) end
		screen.drawCircle(px, py, 3)
		screen.setColor(0, 0, 0, 170)
		screen.drawRectF(0, sh - 7, sw, 7)
		screen.setColor(255, 255, 255)
		screen.drawText(1, sh - 6, string.format("WP %.0fM", math.sqrt((wx - gx) ^ 2 + (wy - gy) ^ 2)))
	end

	-- vehicle arrow, pointing along the compass heading
	local a = heading * math.pi * 2
	local function p(r, off) return cx + math.sin(a + off) * r, cy - math.cos(a + off) * r end
	local x1, y1 = p(5, 0)
	local x2, y2 = p(4, 2.5)
	local x3, y3 = p(4, -2.5)
	screen.setColor(255, 255, 255)
	screen.drawTriangleF(x1, y1, x2, y2, x3, y3)

	screen.setColor(0, 0, 0, 170)
	screen.drawRectF(0, 0, sw, 7)
	screen.setColor(255, 255, 255)
	screen.drawText(1, 1, title)
end
