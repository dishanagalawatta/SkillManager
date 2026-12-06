import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import App 1.0

ComboBox {
    id: control
    property bool keyboardNavigated: false
    
    Keys.onPressed: (event) => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            popup.opened ? popup.close() : popup.open()
            event.accepted = true
            return
        } else if (event.key === Qt.Key_Escape && popup.opened) {
            popup.close()
            event.accepted = true
            return
        }
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            popup.opened ? popup.close() : popup.open()
            event.accepted = true
            return
        } else if (event.key === Qt.Key_Escape && popup.opened) {
            popup.close()
            event.accepted = true
            return
        }
        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
            keyboardNavigated = true
        }
        event.accepted = false
    }

    signal collectionSelected(string name)
    signal editCollectionClicked(string name)

    function getFilteredCollections() {
        return AppController.customCollections || []
    }

    model: ["All Collections"].concat(getFilteredCollections())

    Connections {
        target: AppController
        function onCustomCollectionsChanged() {
            control.model = ["All Collections"].concat(control.getFilteredCollections())
        }
    }

    delegate: ItemDelegate {
        width: dropdownList.width
        height: 32 // FIX: Fixed height prevents list implicitHeight jitter which causes Flickable out-of-bounds jump
        padding: 0 // FIX: Remove default Qt padding which clips contentItem in fixed-height delegates
        hoverEnabled: true

        HoverHandler {
            onHoveredChanged: {
                if (hovered) {
                    control.keyboardNavigated = false
                }
            }
        }

        contentItem: RowLayout {
            spacing: 8
            Text {
                leftPadding: 10
                text: modelData !== undefined ? modelData : ""
                color: Theme.label
                font.family: Theme.fontFamily
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
                Layout.fillWidth: true
            }

            // Edit Button
            IconButton {
                id: editBtn
                buttonSize: 24
                iconSize: 10
                iconSource: AppController.ui_controller.getAssetUri("ui/edit-icon.svg")
                role: "ghost"
                tooltipText: "Edit Collection"
                visible: index > 0 // Only for custom collections
                Layout.rightMargin: 10

                onClicked: {
                    control.popup.close()
                    control.editCollectionClicked(modelData !== undefined ? modelData : "")
                }
            }
        }
        background: Rectangle {
            radius: 6
            color: (hovered || (control.keyboardNavigated && control.highlightedIndex === index)) ? Theme.glassHover : "transparent"
        }
    }

    // The asset is white-filled; recolour it or it disappears on the
    // light-mode white pill (see GlassDropdown.qml).
    indicator: Item {
        x: control.width - width - control.rightPadding - 2
        y: control.topPadding + ((control.height - control.topPadding - control.bottomPadding) - height) / 2
        width: 16
        height: 16
        visible: !control.iconOnlyMode

        Image {
            id: dropdownArrow
            anchors.fill: parent
            source: AppController.ui_controller.getAssetUri("ui/dropdown-arrow-icon.svg")
            sourceSize.width: 32
            fillMode: Image.PreserveAspectFit
            smooth: true
            visible: false
        }

        ColorOverlay {
            anchors.fill: parent
            source: dropdownArrow
            color: Theme.iconLabel
        }
    }

    property bool iconOnlyMode: false

    contentItem: RowLayout {
        spacing: 6
        Item {
            width: 14
            Layout.leftMargin: control.iconOnlyMode ? (control.width - 14) / 2 : 12
            Layout.fillHeight: true
            Image {
                id: iconImage
                source: AppController.ui_controller.getAssetUri("ui/notes-minimalistic-bold-duotone.svg")
                width: 14
                height: 14
                sourceSize.width: 14
                sourceSize.height: 14
                anchors.verticalCenter: parent.verticalCenter
                fillMode: Image.PreserveAspectFit
                opacity: 0.8
                visible: false
            }
            ColorOverlay {
                anchors.fill: iconImage
                source: iconImage
                color: Theme.accent
                opacity: 0.8
            }
        }
        Text {
            visible: !control.iconOnlyMode
            Layout.fillWidth: true
            Layout.rightMargin: control.indicator.width + control.spacing
            text: control.displayText
            font.family: Theme.fontFamily
            font.pixelSize: 13
            color: Theme.label
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
    }

    background: Rectangle {
        implicitWidth: control.iconOnlyMode ? 36 : 160
        implicitHeight: 36
        radius: Theme.radiusPill
        color: control.hovered ? Theme.glassHover : Theme.glassPill
        border.color: control.visualFocus ? Theme.accent : Theme.glassBorder
        border.width: control.visualFocus ? 2 : 1

        Behavior on color { ColorAnimation { duration: 200 } }
        Behavior on border.color { ColorAnimation { duration: 200 } }
    }

    popup: Popup {
        x: (control.width - width) / 2
        y: control.height + 4
        width: Math.max(control.width, 180)
        padding: 6
        implicitHeight: Math.min(dropdownList.implicitHeight + topPadding + bottomPadding, 250)

        contentItem: SmoothListView {
            id: dropdownList
            clip: true
            implicitHeight: contentHeight
            model: control.delegateModel
            boundsBehavior: Flickable.StopAtBounds
            highlightRangeMode: ListView.NoHighlightRange
            highlightFollowsCurrentItem: false
            ScrollBar.vertical: AppScrollBar { }

            onContentYChanged: {
                if (typeof AppController !== "undefined" && AppController) AppController.logDiagnosticEvent("DEBUG", "status_message", "GlassCollectionDropdown contentY: " + contentY + " (height=" + height + ", contentHeight=" + contentHeight + ")")
            }
            onContentHeightChanged: {
                if (typeof AppController !== "undefined" && AppController) AppController.logDiagnosticEvent("DEBUG", "status_message", "GlassCollectionDropdown contentHeight changed: " + contentHeight)
            }

            Keys.onPressed: (event) => {
                if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
                    control.keyboardNavigated = true
                }
                event.accepted = false
            }

            Connections {
                target: control
                function onHighlightedIndexChanged() {
                    if (control.popup.opened && control.keyboardNavigated) {
                        dropdownList.positionViewAtIndex(control.highlightedIndex, ListView.Contain)
                    }
                }
            }
        }

        background: Rectangle {
            radius: Theme.radiusCard
            color: Theme.glassPill
            border.color: Theme.glassBorder
            border.width: 1
            opacity: 0.95
        }
    }

    onActivated: (index) => {
        if (index >= 0) {
            collectionSelected(currentText)
        }
    }

    activeFocusOnTab: true
    Accessible.role: Accessible.ComboBox
    Accessible.name: control.displayText
}
