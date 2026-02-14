package com.insomniacpanda.gbcemu

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View

/**
 * Touch input overlay with D-pad and buttons.
 * Also handles gamepad input via KeyEvents.
 * Supports GBA L/R shoulder buttons when enabled.
 */
class InputHandler @JvmOverloads constructor(
    context: Context,
    attrs: AttributeSet? = null,
    defStyleAttr: Int = 0
) : View(context, attrs, defStyleAttr) {

    var emulatorCore: EmulatorCore? = null
    var onMenuButtonClick: (() -> Unit)? = null

    // Whether to show GBA L/R shoulder buttons
    var showShoulderButtons: Boolean = false
        set(value) {
            if (field != value) {
                field = value
                requestLayout()
                invalidate()
            }
        }

    // Touch zones
    private var dpadRect = RectF()
    private var dpadCenterX = 0f
    private var dpadCenterY = 0f
    private var dpadRadius = 0f

    private var buttonARect = RectF()
    private var buttonBRect = RectF()
    private var buttonStartRect = RectF()
    private var buttonSelectRect = RectF()
    private var menuButtonRect = RectF()

    // GBA shoulder buttons
    private var buttonLRect = RectF()
    private var buttonRRect = RectF()

    // Paint for drawing overlays
    private val overlayPaint = Paint().apply {
        color = Color.argb(80, 255, 255, 255)
        style = Paint.Style.FILL
    }

    private val buttonPressedPaint = Paint().apply {
        color = Color.argb(150, 255, 255, 255)
        style = Paint.Style.FILL
    }

    private val textPaint = Paint().apply {
        color = Color.argb(180, 255, 255, 255)
        textSize = 32f
        textAlign = Paint.Align.CENTER
    }

    // Track pressed buttons
    private val pressedButtons = mutableSetOf<Int>()

    // Track touch pointers for multi-touch
    private val pointerButtons = mutableMapOf<Int, MutableSet<Int>>()

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)

        val padding = 40f
        val buttonSize = minOf(w, h) * 0.12f
        val dpadSize = minOf(w, h) * 0.25f

        // D-pad on the left
        dpadCenterX = padding + dpadSize
        dpadCenterY = h - padding - dpadSize
        dpadRadius = dpadSize

        dpadRect = RectF(
            dpadCenterX - dpadRadius,
            dpadCenterY - dpadRadius,
            dpadCenterX + dpadRadius,
            dpadCenterY + dpadRadius
        )

        // A/B buttons on the right
        val abCenterY = h - padding - buttonSize * 1.5f
        val aX = w - padding - buttonSize
        val bX = w - padding - buttonSize * 2.5f

        buttonARect = RectF(
            aX - buttonSize / 2,
            abCenterY - buttonSize - buttonSize / 4,
            aX + buttonSize / 2,
            abCenterY - buttonSize / 4
        )

        buttonBRect = RectF(
            bX - buttonSize / 2,
            abCenterY - buttonSize / 4,
            bX + buttonSize / 2,
            abCenterY + buttonSize - buttonSize / 4
        )

        // Start/Select at the bottom center
        val ssY = h - padding - buttonSize / 2
        val ssWidth = buttonSize * 1.5f
        val ssHeight = buttonSize * 0.6f
        val ssGap = buttonSize * 0.5f

        buttonSelectRect = RectF(
            w / 2 - ssGap - ssWidth,
            ssY - ssHeight / 2,
            w / 2 - ssGap,
            ssY + ssHeight / 2
        )

        buttonStartRect = RectF(
            w / 2 + ssGap,
            ssY - ssHeight / 2,
            w / 2 + ssGap + ssWidth,
            ssY + ssHeight / 2
        )

        // Menu button in top-right corner
        val menuSize = buttonSize * 1.2f
        val menuPadding = padding * 1.5f
        menuButtonRect = RectF(
            w - menuPadding - menuSize,
            menuPadding,
            w - menuPadding,
            menuPadding + menuSize
        )

        // GBA L/R shoulder buttons at the top
        if (showShoulderButtons) {
            val shoulderWidth = buttonSize * 2f
            val shoulderHeight = buttonSize * 0.8f
            val shoulderY = menuPadding

            buttonLRect = RectF(
                padding,
                shoulderY,
                padding + shoulderWidth,
                shoulderY + shoulderHeight
            )

            buttonRRect = RectF(
                w - menuPadding - menuSize - padding - shoulderWidth,
                shoulderY,
                w - menuPadding - menuSize - padding,
                shoulderY + shoulderHeight
            )
        }
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)

        // Draw D-pad
        canvas.drawCircle(dpadCenterX, dpadCenterY, dpadRadius, overlayPaint)

        // Draw D-pad direction indicators
        val arrowSize = dpadRadius * 0.3f
        if (EmulatorCore.BUTTON_UP in pressedButtons) {
            canvas.drawCircle(dpadCenterX, dpadCenterY - dpadRadius * 0.5f, arrowSize, buttonPressedPaint)
        }
        if (EmulatorCore.BUTTON_DOWN in pressedButtons) {
            canvas.drawCircle(dpadCenterX, dpadCenterY + dpadRadius * 0.5f, arrowSize, buttonPressedPaint)
        }
        if (EmulatorCore.BUTTON_LEFT in pressedButtons) {
            canvas.drawCircle(dpadCenterX - dpadRadius * 0.5f, dpadCenterY, arrowSize, buttonPressedPaint)
        }
        if (EmulatorCore.BUTTON_RIGHT in pressedButtons) {
            canvas.drawCircle(dpadCenterX + dpadRadius * 0.5f, dpadCenterY, arrowSize, buttonPressedPaint)
        }

        // Draw A button
        val paintA = if (EmulatorCore.BUTTON_A in pressedButtons) buttonPressedPaint else overlayPaint
        canvas.drawOval(buttonARect, paintA)
        canvas.drawText("A", buttonARect.centerX(), buttonARect.centerY() + textPaint.textSize / 3, textPaint)

        // Draw B button
        val paintB = if (EmulatorCore.BUTTON_B in pressedButtons) buttonPressedPaint else overlayPaint
        canvas.drawOval(buttonBRect, paintB)
        canvas.drawText("B", buttonBRect.centerX(), buttonBRect.centerY() + textPaint.textSize / 3, textPaint)

        // Draw Start button
        val paintStart = if (EmulatorCore.BUTTON_START in pressedButtons) buttonPressedPaint else overlayPaint
        canvas.drawRoundRect(buttonStartRect, 10f, 10f, paintStart)
        canvas.drawText("START", buttonStartRect.centerX(), buttonStartRect.centerY() + textPaint.textSize / 4, textPaint)

        // Draw Select button
        val paintSelect = if (EmulatorCore.BUTTON_SELECT in pressedButtons) buttonPressedPaint else overlayPaint
        canvas.drawRoundRect(buttonSelectRect, 10f, 10f, paintSelect)
        canvas.drawText("SELECT", buttonSelectRect.centerX(), buttonSelectRect.centerY() + textPaint.textSize / 4, textPaint)

        // Draw Menu button (hamburger icon)
        canvas.drawRoundRect(menuButtonRect, 12f, 12f, overlayPaint)
        val lineSpacing = menuButtonRect.height() / 5
        val lineWidth = menuButtonRect.width() * 0.6f
        val lineHeight = 4f
        val lineLeft = menuButtonRect.centerX() - lineWidth / 2
        val lineRight = menuButtonRect.centerX() + lineWidth / 2
        for (i in 1..3) {
            val lineY = menuButtonRect.top + lineSpacing * i + lineSpacing / 2
            canvas.drawRoundRect(lineLeft, lineY - lineHeight / 2, lineRight, lineY + lineHeight / 2, 2f, 2f, textPaint)
        }

        // Draw L/R shoulder buttons (GBA only)
        if (showShoulderButtons) {
            val paintL = if (EmulatorCore.BUTTON_L in pressedButtons) buttonPressedPaint else overlayPaint
            canvas.drawRoundRect(buttonLRect, 10f, 10f, paintL)
            canvas.drawText("L", buttonLRect.centerX(), buttonLRect.centerY() + textPaint.textSize / 4, textPaint)

            val paintR = if (EmulatorCore.BUTTON_R in pressedButtons) buttonPressedPaint else overlayPaint
            canvas.drawRoundRect(buttonRRect, 10f, 10f, paintR)
            canvas.drawText("R", buttonRRect.centerX(), buttonRRect.centerY() + textPaint.textSize / 4, textPaint)
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val pointerIndex = event.actionIndex
        val pointerId = event.getPointerId(pointerIndex)

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val x = event.getX(pointerIndex)
                val y = event.getY(pointerIndex)
                handleTouchDown(pointerId, x, y)
            }

            MotionEvent.ACTION_MOVE -> {
                // Check all pointers
                for (i in 0 until event.pointerCount) {
                    val id = event.getPointerId(i)
                    val x = event.getX(i)
                    val y = event.getY(i)
                    handleTouchMove(id, x, y)
                }
            }

            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                handleTouchUp(pointerId)
            }

            MotionEvent.ACTION_CANCEL -> {
                // Release all buttons
                for ((_, buttons) in pointerButtons) {
                    for (button in buttons) {
                        releaseButton(button)
                    }
                }
                pointerButtons.clear()
            }
        }

        invalidate()
        return true
    }

    private fun handleTouchDown(pointerId: Int, x: Float, y: Float) {
        // Check menu button first
        if (menuButtonRect.contains(x, y)) {
            onMenuButtonClick?.invoke()
            return
        }

        val buttons = mutableSetOf<Int>()

        // Check D-pad
        if (dpadRect.contains(x, y)) {
            val dx = x - dpadCenterX
            val dy = y - dpadCenterY
            val deadZone = dpadRadius * 0.3f

            if (dy < -deadZone) buttons.add(EmulatorCore.BUTTON_UP)
            if (dy > deadZone) buttons.add(EmulatorCore.BUTTON_DOWN)
            if (dx < -deadZone) buttons.add(EmulatorCore.BUTTON_LEFT)
            if (dx > deadZone) buttons.add(EmulatorCore.BUTTON_RIGHT)
        }

        // Check buttons
        if (buttonARect.contains(x, y)) buttons.add(EmulatorCore.BUTTON_A)
        if (buttonBRect.contains(x, y)) buttons.add(EmulatorCore.BUTTON_B)
        if (buttonStartRect.contains(x, y)) buttons.add(EmulatorCore.BUTTON_START)
        if (buttonSelectRect.contains(x, y)) buttons.add(EmulatorCore.BUTTON_SELECT)

        // Check L/R shoulder buttons (GBA)
        if (showShoulderButtons) {
            if (buttonLRect.contains(x, y)) buttons.add(EmulatorCore.BUTTON_L)
            if (buttonRRect.contains(x, y)) buttons.add(EmulatorCore.BUTTON_R)
        }

        pointerButtons[pointerId] = buttons
        for (button in buttons) {
            pressButton(button)
        }
    }

    private fun handleTouchMove(pointerId: Int, x: Float, y: Float) {
        val oldButtons = pointerButtons[pointerId] ?: return
        val newButtons = mutableSetOf<Int>()

        // Check D-pad
        if (dpadRect.contains(x, y)) {
            val dx = x - dpadCenterX
            val dy = y - dpadCenterY
            val deadZone = dpadRadius * 0.3f

            if (dy < -deadZone) newButtons.add(EmulatorCore.BUTTON_UP)
            if (dy > deadZone) newButtons.add(EmulatorCore.BUTTON_DOWN)
            if (dx < -deadZone) newButtons.add(EmulatorCore.BUTTON_LEFT)
            if (dx > deadZone) newButtons.add(EmulatorCore.BUTTON_RIGHT)
        }

        // Check buttons
        if (buttonARect.contains(x, y)) newButtons.add(EmulatorCore.BUTTON_A)
        if (buttonBRect.contains(x, y)) newButtons.add(EmulatorCore.BUTTON_B)
        if (buttonStartRect.contains(x, y)) newButtons.add(EmulatorCore.BUTTON_START)
        if (buttonSelectRect.contains(x, y)) newButtons.add(EmulatorCore.BUTTON_SELECT)

        // Check L/R shoulder buttons (GBA)
        if (showShoulderButtons) {
            if (buttonLRect.contains(x, y)) newButtons.add(EmulatorCore.BUTTON_L)
            if (buttonRRect.contains(x, y)) newButtons.add(EmulatorCore.BUTTON_R)
        }

        // Release buttons no longer pressed
        for (button in oldButtons - newButtons) {
            releaseButton(button)
        }

        // Press newly pressed buttons
        for (button in newButtons - oldButtons) {
            pressButton(button)
        }

        pointerButtons[pointerId] = newButtons
    }

    private fun handleTouchUp(pointerId: Int) {
        val buttons = pointerButtons.remove(pointerId) ?: return
        for (button in buttons) {
            releaseButton(button)
        }
    }

    private fun pressButton(button: Int) {
        if (button !in pressedButtons) {
            pressedButtons.add(button)
            emulatorCore?.pressButton(button)
        }
    }

    private fun releaseButton(button: Int) {
        if (button in pressedButtons) {
            pressedButtons.remove(button)
            emulatorCore?.releaseButton(button)
        }
    }

    // Handle gamepad input
    fun handleKeyEvent(event: KeyEvent): Boolean {
        val button = when (event.keyCode) {
            KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_DPAD_CENTER -> EmulatorCore.BUTTON_A
            KeyEvent.KEYCODE_BUTTON_B -> EmulatorCore.BUTTON_B
            KeyEvent.KEYCODE_BUTTON_X -> EmulatorCore.BUTTON_B  // Alternative B
            KeyEvent.KEYCODE_BUTTON_Y -> EmulatorCore.BUTTON_A  // Alternative A
            KeyEvent.KEYCODE_BUTTON_START -> EmulatorCore.BUTTON_START
            KeyEvent.KEYCODE_BUTTON_SELECT -> EmulatorCore.BUTTON_SELECT
            KeyEvent.KEYCODE_DPAD_UP -> EmulatorCore.BUTTON_UP
            KeyEvent.KEYCODE_DPAD_DOWN -> EmulatorCore.BUTTON_DOWN
            KeyEvent.KEYCODE_DPAD_LEFT -> EmulatorCore.BUTTON_LEFT
            KeyEvent.KEYCODE_DPAD_RIGHT -> EmulatorCore.BUTTON_RIGHT
            KeyEvent.KEYCODE_BUTTON_L1 -> EmulatorCore.BUTTON_L  // GBA L
            KeyEvent.KEYCODE_BUTTON_R1 -> EmulatorCore.BUTTON_R  // GBA R
            else -> return false
        }

        when (event.action) {
            KeyEvent.ACTION_DOWN -> {
                if (button !in pressedButtons) {
                    pressedButtons.add(button)
                    emulatorCore?.pressButton(button)
                    invalidate()
                }
            }
            KeyEvent.ACTION_UP -> {
                if (button in pressedButtons) {
                    pressedButtons.remove(button)
                    emulatorCore?.releaseButton(button)
                    invalidate()
                }
            }
        }

        return true
    }

    // Handle analog stick as D-pad
    fun handleMotionEvent(event: MotionEvent): Boolean {
        if (event.source and InputDevice.SOURCE_JOYSTICK != InputDevice.SOURCE_JOYSTICK) {
            return false
        }

        val x = event.getAxisValue(MotionEvent.AXIS_X)
        val y = event.getAxisValue(MotionEvent.AXIS_Y)
        val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
        val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)

        val deadZone = 0.5f

        // Use whichever has larger magnitude
        val finalX = if (kotlin.math.abs(hatX) > kotlin.math.abs(x)) hatX else x
        val finalY = if (kotlin.math.abs(hatY) > kotlin.math.abs(y)) hatY else y

        updateDirectionalButton(EmulatorCore.BUTTON_LEFT, finalX < -deadZone)
        updateDirectionalButton(EmulatorCore.BUTTON_RIGHT, finalX > deadZone)
        updateDirectionalButton(EmulatorCore.BUTTON_UP, finalY < -deadZone)
        updateDirectionalButton(EmulatorCore.BUTTON_DOWN, finalY > deadZone)

        invalidate()
        return true
    }

    private fun updateDirectionalButton(button: Int, pressed: Boolean) {
        if (pressed && button !in pressedButtons) {
            pressedButtons.add(button)
            emulatorCore?.pressButton(button)
        } else if (!pressed && button in pressedButtons) {
            pressedButtons.remove(button)
            emulatorCore?.releaseButton(button)
        }
    }
}
