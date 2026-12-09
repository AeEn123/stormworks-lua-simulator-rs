-- Round gauge.
-- Number input 1 is the value to show. On/off output 1 turns on above the maximum.
-- Properties (add them in the Properties tab, or --prop on the command line):
--   "Gauge Min"   number
--   "Gauge Max"   number
--   "Gauge Label" text
minV = property.getNumber("Gauge Min")
maxV = property.getNumber("Gauge Max")
if maxV <= minV then maxV = minV + 1 end
label = property.getText("Gauge Label")
value = 0

function onTick()
	value = input.getNumber(1)
	output.setBool(1, value > maxV)
end

function onDraw()
	local w, h = screen.getWidth(), screen.getHeight()
	local cx, cy = w / 2, h / 2 + 3
	local r = math.min(w, h) / 2 - 5

	screen.setColor(8, 8, 12)
	screen.drawClear()

	-- 270 degree dial with 11 ticks
	screen.setColor(90, 90, 100)
	screen.drawCircle(cx, cy, r)
	for i = 0, 10 do
		local a = math.rad(225 - 27 * i)
		screen.drawLine(cx + math.cos(a) * (r - 1), cy - math.sin(a) * (r - 1),
			cx + math.cos(a) * (r - 4), cy - math.sin(a) * (r - 4))
	end

	-- needle
	local t = math.max(0, math.min(1, (value - minV) / (maxV - minV)))
	local a = math.rad(225 - 270 * t)
	if value > maxV then screen.setColor(255, 40, 40) else screen.setColor(255, 150, 0) end
	local nx, ny = cx + math.cos(a) * (r - 3), cy - math.sin(a) * (r - 3)
	local px, py = math.cos(a + math.pi / 2) * 1.5, -math.sin(a + math.pi / 2) * 1.5
	screen.drawTriangleF(cx + px, cy + py, cx - px, cy - py, nx, ny)
	screen.drawCircleF(cx, cy, 2)

	screen.setColor(230, 230, 230)
	screen.drawTextBox(0, cy + r * 0.4, w, 6, string.format("%.1f", value), 0, 0)
	screen.drawTextBox(0, 1, w, 6, label, 0, -1)
end
