-- Touch button.
-- Wire the monitor's composite output into this script's composite input. In the simulator,
-- tick "Touch" above the monitor (or start it with --touch-composite). Each press toggles on/off output 1; number output 1
-- counts the presses.

on = false
presses = 0
wasPressed = false
held = false
w, h = 64, 32

function button()
	return 4, h / 2 - 8, w - 8, 16
end

function inRect(x, y, rx, ry, rw, rh)
	return x >= rx and y >= ry and x < rx + rw and y < ry + rh
end

function onTick()
	w, h = input.getNumber(1), input.getNumber(2)
	local pressed = input.getBool(1)
	local bx, by, bw, bh = button()
	held = pressed and inRect(input.getNumber(3), input.getNumber(4), bx, by, bw, bh)
	if held and not wasPressed then
		on = not on
		presses = presses + 1
	end
	wasPressed = pressed
	output.setBool(1, on)
	output.setNumber(1, presses)
end

function onDraw()
	local bx, by, bw, bh = button()
	screen.setColor(0, 0, 0)
	screen.drawClear()

	if on then screen.setColor(0, 140, 60) else screen.setColor(70, 70, 70) end
	if held then screen.setColor(255, 255, 255, 60) end
	screen.drawRectF(bx, by, bw, bh)

	-- drawRect is one pixel larger than drawRectF, so shrink it to line up
	screen.setColor(200, 200, 200)
	screen.drawRect(bx, by, bw - 1, bh - 1)
	screen.setColor(255, 255, 255)
	screen.drawTextBox(bx, by, bw, bh, on and "ON" or "OFF", 0, 0)
	screen.drawText(1, h - 6, "PRESSES " .. presses)
end
