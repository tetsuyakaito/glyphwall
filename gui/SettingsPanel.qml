pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: panel
    color: "#1a1e24"
    readonly property var config: picker.settings
    function focusFirst() {
        // The drawer may take focus before its first layout. Start at the top
        // instead of trying to reveal the first control with stale geometry.
        scroll.contentY = 0
        transitionControl.forceActiveFocus(Qt.TabFocusReason)
    }
    function reveal(item) {
        if (scroll.height <= 0 || item.height <= 0)
            return
        const y = item.mapToItem(scroll.contentItem, 0, 0).y
        const limit = Math.max(0, scroll.contentHeight - scroll.height)
        if (y < scroll.contentY)
            scroll.contentY = Math.min(limit, Math.max(0, y - 6))
        else if (y + item.height > scroll.contentY + scroll.height)
            scroll.contentY = Math.min(limit, Math.max(0, y + item.height - scroll.height + 6))
    }

    component Choice: ComboBox {
        id: choice
        required property string label
        required property string hint
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.preferredHeight: 31
        Accessible.name: label
        Accessible.description: hint
        ToolTip.text: hint
        ToolTip.visible: hovered && !down
        ToolTip.delay: 500
        onActiveFocusChanged: if (activeFocus) panel.reveal(this)
        background: Rectangle {
            radius: 5
            color: choice.hovered ? "#303640" : "#262c35"
            border.color: choice.visualFocus ? panel.palette.highlight : "#3b434f"
        }
    }
    component Step: Rectangle {
        required property string sign
        implicitWidth: 26
        implicitHeight: 31
        height: parent.height
        radius: 5
        color: panel.palette.button
        Label { text: parent.sign; anchors.centerIn: parent; font.pixelSize: 16 }
    }
    component NumberField: SpinBox {
        id: field
        required property string setting
        required property string label
        required property string hint
        objectName: setting
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.preferredHeight: 31
        padding: 0
        editable: true
        // A typed value normally sits in the editor until Enter or focus loss.
        // Wait for a valid whole number before updating the settings model.
        Connections {
            target: field.contentItem
            function onTextEdited() {
                const text = field.contentItem.text
                const n = Number(text)
                if (/^[0-9]+$/.test(text) && n >= field.from && n <= field.to)
                    picker.edit(field.setting, n)
            }
        }
        from: 8
        to: 1024
        value: panel.config[setting]
        locale: Qt.locale("C")
        textFromValue: value => String(value)
        valueFromText: text => Number(text)
        down.indicator: Step { sign: "−" }
        up.indicator: Step { sign: "+"; x: parent.width - width }
        onValueModified: picker.edit(setting, value)
        onActiveFocusChanged: if (activeFocus) panel.reveal(this)
        opacity: enabled ? 1 : 0.5
        Accessible.name: label
        Accessible.description: hint
        ToolTip.text: hint
        ToolTip.visible: hovered
        ToolTip.delay: 500
    }
    component Toggle: CheckBox {
        id: toggleControl
        padding: 0
        Layout.preferredHeight: 24
        onActiveFocusChanged: if (activeFocus) panel.reveal(this)
        indicator: Rectangle {
            width: 18
            height: 18
            implicitWidth: 18
            implicitHeight: 18
            y: (parent.height - height) / 2
            radius: 4
            color: toggleControl.checked ? "#503627" : panel.palette.base
            border.color: toggleControl.visualFocus || toggleControl.checked ? panel.palette.highlight : "#606978"
            border.width: toggleControl.visualFocus ? 2 : 1
            Image {
                anchors.centerIn: parent
                visible: toggleControl.checked
                source: "icons/apply.svg"
                sourceSize: Qt.size(14, 14)
            }
        }
    }

    Caption {
        id: liveIndicator
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: 12
        text: picker.liveStatus
        color: picker.online ? panel.palette.highlight : "#abb4c3"
    }
    Flickable {
        id: scroll
        objectName: "settingsViewport"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.top: liveIndicator.bottom
        anchors.margins: 12
        contentWidth: width
        contentHeight: grid.implicitHeight + 6
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: ScrollBar { }
        GridLayout {
            id: grid
            columns: 2
            columnSpacing: 8
            rowSpacing: 5
            width: scroll.width - 8
            Label { id: transitionLabel; text: "Transition" }
            Choice {
                id: transitionControl
                objectName: "transition"
                label: transitionLabel.text
                hint: "Animation used to introduce this wallpaper."
                model: ["Fall", "Wipe", "None"]
                currentIndex: ["fall", "wipe", "none"].indexOf(panel.config.transition)
                onActivated: picker.edit("transition", currentText.toLowerCase())
            }
            Label { id: directionLabel; text: "Direction"; visible: direction.visible }
            Choice {
                id: direction
                objectName: "direction"
                visible: panel.config.transition === "wipe"
                label: directionLabel.text
                hint: "Which edge starts the wipe."
                model: ["Left to right", "Right to left"]
                currentIndex: panel.config.direction === "left-to-right" ? 0 : 1
                onActivated: picker.edit("direction", currentIndex ? "right-to-left" : "left-to-right")
            }
            Label { id: durationLabel; text: "Duration (ms)"; opacity: duration.enabled ? 1 : 0.5 }
            NumberField {
                id: duration
                setting: "duration-ms"
                objectName: "duration"
                label: durationLabel.text
                hint: "Total milliseconds (0–60000). Zero skips the transition."
                from: 0
                to: 60000
                enabled: panel.config.transition !== "none"
            }
            Label { text: "Detail" }
            Toggle {
                id: autoDetail
                objectName: "autoDetail"
                text: picker.autoCols ? "Auto  ·  " + picker.autoCols + " cols" : "Auto"
                checked: panel.config.cols === 0
                onClicked: picker.edit("cols", checked ? 0 : (picker.autoCols || 80))
                ToolTip.visible: hovered
                ToolTip.text: "Based on output width. More columns make smaller, denser text."
            }
            Label { id: maxColumnsLabel; text: "Max columns"; visible: autoDetail.checked }
            NumberField {
                visible: autoDetail.checked
                objectName: "maxCols"
                setting: "max-cols"
                label: maxColumnsLabel.text
                hint: "Upper limit for Auto (8–1024). Smaller displays may use fewer columns."
            }
            Label { id: columnsLabel; text: "Columns"; visible: !autoDetail.checked }
            NumberField {
                visible: !autoDetail.checked
                objectName: "detail"
                setting: "cols"
                label: columnsLabel.text
                hint: "Final columns (8–1024). Higher values make smaller, denser text."
            }
            Label { id: fpsLabel; text: "FPS cap" }
            NumberField {
                setting: "fps"
                label: fpsLabel.text
                hint: "Frame rate limit (1–240). Source playback speed stays the same."
                from: 1
                to: 240
            }
            Label { id: fitLabel; text: "Fit" }
            Choice {
                objectName: "fit"
                label: fitLabel.text
                hint: "Cover crops the edges. Contain shows the whole image."
                model: ["Cover", "Contain"]
                currentIndex: panel.config.fit === "cover" ? 0 : 1
                onActivated: picker.edit("fit", currentText.toLowerCase())
            }
            Label { id: inkLabel; text: "Ink" }
            Choice {
                objectName: "mono"
                label: inkLabel.text
                hint: "Use the original colors or a single ink color."
                model: ["Source color", "Monochrome"]
                currentIndex: panel.config.mono ? 1 : 0
                onActivated: picker.edit("mono", !!currentIndex)
            }
            Label { text: "Mouse Ripple" }
            Toggle {
                objectName: "mouseRipple"
                text: "Scatter nearby glyphs with the cursor"
                checked: panel.config["mouse-ripple"]
                onClicked: picker.edit("mouse-ripple", checked)
                ToolTip.visible: hovered
                ToolTip.text: "Cursor movement creates a short-lived radial shockwave."
            }
            Label {
                text: "Ripple radius · " + Number(panel.config["ripple-radius"]).toFixed(2)
                opacity: radiusSlider.enabled ? 1 : 0.5
            }
            Slider {
                id: radiusSlider
                objectName: "rippleRadius"
                Layout.fillWidth: true
                from: 0.04
                to: 0.45
                stepSize: 0.01
                value: panel.config["ripple-radius"]
                enabled: panel.config["mouse-ripple"]
                onMoved: picker.edit("ripple-radius", Number(value.toFixed(2)))
                onActiveFocusChanged: if (activeFocus) panel.reveal(this)
                Accessible.name: "Mouse Ripple radius"
            }
            Label {
                text: "Ripple strength · " + Number(panel.config["ripple-strength"]).toFixed(3)
                opacity: strengthSlider.enabled ? 1 : 0.5
            }
            Slider {
                id: strengthSlider
                objectName: "rippleStrength"
                Layout.fillWidth: true
                from: 0.005
                to: 0.12
                stepSize: 0.005
                value: panel.config["ripple-strength"]
                enabled: panel.config["mouse-ripple"]
                onMoved: picker.edit("ripple-strength", Number(value.toFixed(3)))
                onActiveFocusChanged: if (activeFocus) panel.reveal(this)
                Accessible.name: "Mouse Ripple strength"
            }
            ActionButton {
                id: advanced
                objectName: "advanced"
                text: "Advanced"
                symbol: checked ? "down" : "right"
                quiet: true
                checkable: true
                Layout.columnSpan: 2
                onActiveFocusChanged: if (activeFocus) panel.reveal(this)
            }
            Label { id: outputLabel; text: "Output"; visible: advanced.checked }
            Label {
                visible: advanced.checked && Qt.platform.os === "windows"
                text: "Primary display"
            }
            Choice {
                objectName: "target"
                visible: advanced.checked && Qt.platform.os !== "windows"
                label: outputLabel.text
                hint: "Apply to one output or adapt independently to all outputs."
                property var outputs: []
                function updateOutputs() {
                    const next = ["All outputs", ...picker.outputs]
                    if (JSON.stringify(next) !== JSON.stringify(outputs))
                        outputs = next
                }
                Component.onCompleted: updateOutputs()
                Connections {
                    target: picker
                    function onChanged() { output.updateOutputs() }
                }
                id: output
                model: outputs
                currentIndex: picker.target ? picker.outputs.indexOf(picker.target) + 1 : 0
                displayText: picker.target || "All outputs"
                onActivated: picker.setTarget(currentIndex ? currentText : "")
            }
            Label { id: startColsLabel; text: "Start cols"; visible: advanced.checked }
            NumberField {
                visible: advanced.checked
                setting: "start-cols"
                objectName: "startCols"
                label: startColsLabel.text
                hint: "Initial transition columns (8–1024)."
            }
            Label { id: seedLabel; text: "Seed"; visible: advanced.checked }
            NumberField {
                visible: advanced.checked
                setting: "seed"
                label: seedLabel.text
                from: 0
                to: 2147483647
                hint: "Repeatable transition seed (0–2147483647)."
            }
            Label { text: "Spaces"; visible: advanced.checked }
            Toggle {
                visible: advanced.checked
                objectName: "spaces"
                text: "Blank glyphs"
                checked: panel.config.spaces
                onClicked: picker.edit("spaces", checked)
                ToolTip.visible: hovered
                ToolTip.text: "Spaces deliberately renders blank glyphs."
            }
            ActionButton {
                objectName: "saveDefaults"
                Layout.columnSpan: 2
                Layout.fillWidth: true
                text: "Save defaults"
                hint: "Save common rendering settings for future starts. Excludes file and output."
                onClicked: picker.saveDefaults()
                onActiveFocusChanged: if (activeFocus) panel.reveal(this)
            }
            Toggle {
                Layout.columnSpan: 2
                visible: typeof lifecycle !== "undefined"
                text: "Start at Windows sign-in"
                checked: typeof lifecycle !== "undefined" && lifecycle.startup
                onClicked: lifecycle.startup = checked
            }
            Label {
                Layout.columnSpan: 2
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                color: "#ffa86b"
                wrapMode: Text.Wrap
                visible: text.length > 0
                text: typeof lifecycle !== "undefined" ? lifecycle.error : ""
            }
            Loader {
                Layout.columnSpan: 2
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                active: typeof performanceModel !== "undefined"
                visible: active
                source: "Performance.qml"
                onLoaded: item.reveal.connect(panel.reveal)
            }
        }
    }
}
