import QtQuick
import QtQuick.Layouts
import QtQml
import App 1.0

Window {
    id: window
    property bool _isInitialized: false
    property bool isClosing: false

    x: AppController.ui_controller.windowX
    y: AppController.ui_controller.windowY
    width: AppController.ui_controller.windowWidth
    height: AppController.ui_controller.windowHeight

    // Delay tracking until after initial window map/show events settle
    Timer {
        id: _enableTrackingTimer
        interval: 500
        repeat: false
        onTriggered: {
            window._isInitialized = true
            AppController.logDiagnostic("INFO", "window_state",
                "Geometry tracking enabled at (" + window.x + ", " + window.y + "), size=" + window.width + "x" + window.height)
        }
    }

    Component.onCompleted: {
        _enableTrackingTimer.start()
        viewLoader.show(window.currentView)
        AppController.logDiagnostic("INFO", "window_state",
            "Component.onCompleted: window configured at (" + window.x + ", " + window.y + "), size=" + window.width + "x" + window.height)
    }

    onWidthChanged: if (_isInitialized && window.visibility === Window.Windowed && !_isHidingForSnap) AppController.ui_controller.windowWidth = width
    onHeightChanged: if (_isInitialized && window.visibility === Window.Windowed && !_isHidingForSnap) AppController.ui_controller.windowHeight = height
    // Wayland compositors own window placement: Qt ignores setX/setY and every
    // window reports (0, 0), so persisting x/y there would erase a position
    // saved during an X11/Windows session. Size and maximized still apply.
    onXChanged: if (_isInitialized && window.visibility === Window.Windowed && !_isHidingForSnap && AppController.ui_controller.honorsWindowPosition) AppController.ui_controller.windowX = x
    onYChanged: if (_isInitialized && window.visibility === Window.Windowed && !_isHidingForSnap && AppController.ui_controller.honorsWindowPosition) AppController.ui_controller.windowY = y

    onClosing: (close) => {
        isClosing = true
        if (typeof AppController !== "undefined" && AppController && AppController.ui_controller) {
            AppController.ui_controller.saveUiState()
        }
        // Clean up the active view to ensure models are detached BEFORE context tear down
        if (viewLoader && viewLoader.item && typeof viewLoader.item.cleanup === "function") {
            viewLoader.item.cleanup()
        }
        
        // Drop every cached view upon application shutdown and quit Qt loop.
        // Delay context destruction to next event loop tick so incubators cleanly abort.
        Qt.callLater(() => {
            if (viewLoader) {
                viewLoader.reset()
            }
            Qt.quit()
        })
    }
    minimumWidth: 400
    minimumHeight: 520

    Binding { target: Theme; property: "darkMode"; value: AppController.ui_controller.darkMode }
    visible: false
    title: "SkillManager"
    flags: Qt.Window | Qt.FramelessWindowHint | Qt.WindowSystemMenuHint | Qt.WindowMinimizeButtonHint | Qt.WindowMaximizeButtonHint
    color: "transparent" // Let Mica/Acrylic show through

    // --- Window Resizing Handles (Frameless Support) ---
    // Only enabled when not maximized
    Item {
        id: resizers
        anchors.fill: parent
        visible: window.visibility !== Window.Maximized
        z: 1000 // Ensure handles are on top

        // Edges
        MouseArea {
            // Pointer-only edge handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            height: 6; anchors { top: parent.top; left: parent.left; right: parent.right }
            cursorShape: Qt.SizeVerCursor
            onPressed: (mouse) => window.startSystemResize(Qt.TopEdge)
        }
        MouseArea {
            // Pointer-only edge handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            height: 6; anchors { bottom: parent.bottom; left: parent.left; right: parent.right }
            cursorShape: Qt.SizeVerCursor
            onPressed: (mouse) => window.startSystemResize(Qt.BottomEdge)
        }
        MouseArea {
            // Pointer-only edge handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            width: 6; anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
            cursorShape: Qt.SizeHorCursor
            onPressed: (mouse) => window.startSystemResize(Qt.LeftEdge)
        }
        MouseArea {
            // Pointer-only edge handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            width: 6; anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
            cursorShape: Qt.SizeHorCursor
            onPressed: (mouse) => window.startSystemResize(Qt.RightEdge)
        }

        // Corners
        MouseArea {
            // Pointer-only corner handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            width: 12; height: 12; anchors.top: parent.top; anchors.left: parent.left
            cursorShape: Qt.SizeFDiagCursor
            onPressed: (mouse) => window.startSystemResize(Qt.TopEdge | Qt.LeftEdge)
        }
        MouseArea {
            // Pointer-only corner handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            width: 12; height: 12; anchors.top: parent.top; anchors.right: parent.right
            cursorShape: Qt.SizeBDiagCursor
            onPressed: (mouse) => window.startSystemResize(Qt.TopEdge | Qt.RightEdge)
        }
        MouseArea {
            // Pointer-only corner handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            width: 12; height: 12; anchors.bottom: parent.bottom; anchors.left: parent.left
            cursorShape: Qt.SizeBDiagCursor
            onPressed: (mouse) => window.startSystemResize(Qt.BottomEdge | Qt.LeftEdge)
        }
        MouseArea {
            // Pointer-only corner handle: ignored by AT; keyboard resize via OS window keys.
            Accessible.ignored: true
            width: 12; height: 12; anchors.bottom: parent.bottom; anchors.right: parent.right
            cursorShape: Qt.SizeFDiagCursor
            onPressed: (mouse) => window.startSystemResize(Qt.BottomEdge | Qt.RightEdge)
        }
    }

    property string currentView: AppController.ui_controller.currentView
    onCurrentViewChanged: {
        AppController.ui_controller.currentView = currentView
        // Cached views: first visit creates the view, every later visit is a
        // visibility flip (~instant) instead of a rebuild.
        if (viewLoader) viewLoader.show(currentView)
    }

    // Window state for auto-minimize on snap
    property bool wasMaximized: false
    property real savedX: 0
    property real savedY: 0
    property real savedWidth: 0
    property real savedHeight: 0
    property bool pendingSnap: false
    property bool _isHidingForSnap: false
    // True while the capture overlay is waiting for the app to become active
    // again (see captureActivationTimer + onShowOverlay below).
    property bool captureAwaitingActivation: false

    function saveWindowState() {
        wasMaximized = (window.visibility === Window.Maximized)
        savedX = window.x
        savedY = window.y
        savedWidth = window.width
        savedHeight = window.height
    }

    function minimizeWindowInstantly() {
        _isHidingForSnap = true
        window.hide()
    }

    function restoreWindowState() {
        _isHidingForSnap = false
        if (wasMaximized) {
            window.showMaximized()
        } else {
            window.x = savedX
            window.y = savedY
            window.width = savedWidth
            window.height = savedHeight
            window.showNormal()
        }
        window.raise()
        window.requestActivate()
    }

    onVisibilityChanged: (visibility) => {
        AppController.logDiagnostic("INFO", "window_state",
            "Visibility changed: " + visibility + " at (" + window.x + ", " + window.y + "), opacity=" + window.opacity)
        // Remember maximize/unmaximize so the next launch reopens the same way.
        // Hidden (snap auto-minimize) and transitional states are ignored.
        if (_isInitialized && !_isHidingForSnap && (visibility === Window.Windowed || visibility === Window.Maximized)) {
            AppController.ui_controller.windowMaximized = (visibility === Window.Maximized)
        }
    }

    // Registry keys are the persisted view names ("QuickCopy"), but callers
    // sometimes pass the display label ("Quick Copy"). Normalise here so a
    // stray space can never turn navigation into a silent no-op.
    function viewKey(view) {
        return String(view || "").replace(/\s+/g, "")
    }

    function navigateTo(view) {
        var key = viewKey(view)
        if (viewLoader.isShowing(key)) return
        if (viewLoader.item && typeof viewLoader.item.cleanup === "function") {
            viewLoader.item.cleanup()
        }
        viewTransitionTimer.pendingView = key
        viewTransitionTimer.start()
    }

    function focusCurrentSearch() {
        if (typeof topBar !== "undefined" && topBar && typeof topBar.focusSearch === "function") {
            topBar.focusSearch()
            return
        }
        if (viewLoader.item && viewLoader.item.focusSearch) {
            viewLoader.item.focusSearch()
        }
    }

    // --- Find & Select ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutSearchEnabled; sequence: AppController.config_controller.shortcutSearch; onActivated: window.focusCurrentSearch() }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutSelectAllEnabled; sequence: AppController.config_controller.shortcutSelectAll; onActivated: AppController.ui_controller.selectAllVisibleSkills() }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutClearSelectionEnabled && !(snapOverlay && snapOverlay.visible) && !window.captureAwaitingActivation; sequence: AppController.config_controller.shortcutClearSelection; onActivated: AppController.ui_controller.clearVisibleSelection() }

    // --- Clipboard ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutCopyEnabled; sequence: AppController.config_controller.shortcutCopy; onActivated: AppController.ops_controller.copyCurrentSelectionOrFocusedSkill() }

    // --- Skill Ops ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutRefreshEnabled; sequence: AppController.config_controller.shortcutRefresh; onActivated: AppController.refreshSkills("keyboard-shortcut", true) }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutArchiveEnabled; sequence: AppController.config_controller.shortcutArchive; onActivated: AppController.ops_controller.archiveSelectedSkills() }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutDeleteEnabled; sequence: AppController.config_controller.shortcutDelete; onActivated: AppController.ops_controller.deleteSelectedSkills() }

    // --- Tree View ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutExpandAllEnabled; sequence: AppController.config_controller.shortcutExpandAll; onActivated: AppController.skillModel.expandAll() }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutCollapseAllEnabled; sequence: AppController.config_controller.shortcutCollapseAll; onActivated: AppController.skillModel.collapseAll() }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutTopOfListEnabled; sequence: AppController.config_controller.shortcutTopOfList; onActivated: { if (viewLoader.item && viewLoader.item.scrollToTop) viewLoader.item.scrollToTop() } }

    // --- Navigate ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutQuickCopyViewEnabled; sequence: AppController.config_controller.shortcutQuickCopyView; onActivated: window.navigateTo("QuickCopy") }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutLibraryViewEnabled; sequence: AppController.config_controller.shortcutLibraryView; onActivated: window.navigateTo("Library") }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutUpdatesViewEnabled; sequence: AppController.config_controller.shortcutUpdatesView; onActivated: window.navigateTo("Updates") }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutSettingsViewEnabled; sequence: AppController.config_controller.shortcutSettingsView; onActivated: window.navigateTo("Settings") }

    // --- Tools ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutThemeToggleEnabled; sequence: AppController.config_controller.shortcutThemeToggle; onActivated: AppController.ui_controller.darkMode = !AppController.ui_controller.darkMode }
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && AppController.config_controller.shortcutSnapEnabled && !(snapOverlay && snapOverlay.visible) && !AppController.global_hotkey_controller.portalBackendActive; sequence: AppController.config_controller.shortcutSnap; onActivated: AppController.snap_controller.takeSnap() }

    // --- Task panel (Quick Copy) ---
    Shortcut { enabled: !AppController.config_controller.isRecordingShortcut && window.currentView === "QuickCopy"; sequence: "Ctrl+Shift+L"; onActivated: AppController.ui_controller.setTasksPanelOpen(!AppController.ui_controller.tasksPanelOpen) }

    Instantiator {
        model: AppController.customCollections || []
        delegate: Shortcut {
            enabled: !AppController.config_controller.isRecordingShortcut
                  && AppController.config_controller.getCollectionShortcutEnabled(modelData)
                  && AppController.config_controller.getCollectionShortcut(modelData) !== ""
            sequence: AppController.config_controller.getCollectionShortcut(modelData)
            onActivated: AppController.copyCollectionToClipboard(modelData)
        }
    }

    SnapOverlay {
        id: snapOverlay
    }

    Timer {
        id: viewTransitionTimer
        interval: 50
        repeat: false
        property string pendingView: ""
        onTriggered: {
            if (pendingView === "") return
            var view = pendingView
            pendingView = ""
            // Write the controller, not window.currentView: assigning the
            // window property would destroy its binding to the controller and
            // block navigation from the command channel and snap controller.
            AppController.ui_controller.currentView = view
            viewLoader.show(view)
        }
    }

    Timer {
        id: snapDelayTimer
        interval: 150
        onTriggered: {
            AppController.snap_controller.captureScreen()
        }
    }

    Connections {
        target: AppController.snap_controller
        function onMinimizeRequested() {
            if (window.visible && !_isHidingForSnap && window.visibility !== Window.Minimized) {
                window.saveWindowState()
                window.pendingSnap = true
                window.minimizeWindowInstantly()
            }
            snapDelayTimer.start()
        }
        // GNOME Wayland stacks windows of the ACTIVE app above all others
        // (focus-stealing prevention).  A global hotkey carries no
        // xdg-activation token, so an overlay shown while the app is
        // minimized/inactive maps BELOW the active window — the crosshair
        // cursor never appears.  Restore the window, invite the user to
        // activate the app (notification), and only show the overlay once
        // the app is active again.
        function onShowOverlay() {
            snapOverlay.showOverlay()
            console.log("SNAP-OVERLAY: mapped overlay directly for background/minimized snap capture")
        }
    }

    // Lets the user cancel a pending capture activation (before the overlay
    // is shown).  The default clear_selection shortcut is also "Esc" but it
    // is disabled while captureAwaitingActivation is true (see above), so
    // these two do not conflict.
    Shortcut {
        enabled: window.captureAwaitingActivation
        sequence: "Esc"
        onActivated: AppController.snap_controller.cancelCapture()
    }

    Connections {
        target: AppController.snap_controller
        function onCaptureFinished() {
            window.captureAwaitingActivation = false
            if (window.pendingSnap) {
                window.pendingSnap = false
                window.restoreWindowState()
            }
        }
        function onCaptureCancelled() {
            if (window.captureAwaitingActivation) {
                window.captureAwaitingActivation = false
                AppController.snap_controller.notifyCaptureActivation()
            }
            if (window.pendingSnap) {
                window.pendingSnap = false
                window.restoreWindowState()
            }
        }
    }

    Connections {
        target: AppController.ops_controller
        function onMinimizeAppRequested() {
            window.showMinimized()
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.appBackground
        radius: window.visibility === Window.Maximized ? 0 : Theme.radiusCard
        clip: true
        border.width: window.visibility === Window.Maximized ? 0 : 1
        border.color: Theme.glassBorder
        
        // Ensure child components are clipped to the radius
        layer.enabled: window.visibility !== Window.Maximized && !AppController.isTesting
        
        Loader {
            active: !AppController.isTesting
            anchors.fill: parent
            source: "FrostOverlay.qml"
            onLoaded: if (item) item.radius = window.visibility === Window.Maximized ? 0 : Theme.radiusCard
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            Loader {
                active: !AppController.isTesting
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                source: "CustomTitleBar.qml"
            }

            TopBar {
                id: topBar
                currentView: window.currentView
                onNavigationChanged: (view) => {
                    if (!view.startsWith("Category:")) {
                        window.navigateTo(view)
                    } else if (window.currentView !== "QuickCopy" && window.currentView !== "Library") {
                        // A category click from Hub/Settings lands on Workbench.
                        window.navigateTo("QuickCopy")
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                // Views are created on first visit and then kept alive: building
                // QuickCopyView costs ~0.5 s of frame work, and that rebuild was
                // the lag felt when flipping between Workbench and Library.
                // Leaving a view still runs its cleanup() (models are detached);
                // re-entering re-attaches them through activate().
                Item {
                    id: viewLoader
                    objectName: "viewLoader"
                    anchors.fill: parent
                    anchors.margins: 16

                    readonly property var views: ({
                        "QuickCopy": workbenchView,
                        "Library": libraryView,
                        "Updates": hubView,
                        "Settings": settingsView
                    })

                    readonly property var currentLoader: viewLoader.views[window.currentView] || null
                    readonly property Item item: (viewLoader.currentLoader && viewLoader.currentLoader.status === Loader.Ready)
                        ? viewLoader.currentLoader.item : null

                    function isShowing(view) {
                        var loader = viewLoader.views[view]
                        return !!loader && loader.visible && loader.status === Loader.Ready
                    }

                    function show(view) {
                        var target = viewLoader.views[view]
                        if (!target) {
                            AppController.logDiagnostic("WARN", "view_nav",
                                "no cached view for " + view)
                            return
                        }
                        for (var name in viewLoader.views) {
                            var loader = viewLoader.views[name]
                            if (!loader) continue
                            if (loader === target) {
                                if (loader.status === Loader.Null) {
                                    loader.source = "views/" + name + "View.qml"
                                } else if (loader.item && typeof loader.item.activate === "function") {
                                    loader.item.activate()
                                }
                                loader.visible = true
                            } else {
                                loader.visible = false
                            }
                        }
                    }

                    function reset() {
                        for (var name in viewLoader.views) {
                            var loader = viewLoader.views[name]
                            if (!loader) continue
                            if (loader.item && typeof loader.item.cleanup === "function") {
                                loader.item.cleanup()
                            }
                            loader.source = ""
                        }
                    }

                    Loader {
                        id: workbenchView
                        objectName: "workbenchViewLoader"
                        anchors.fill: parent
                        visible: false
                    }

                    Loader {
                        id: libraryView
                        objectName: "libraryViewLoader"
                        anchors.fill: parent
                        visible: false
                    }

                    Loader {
                        id: hubView
                        objectName: "hubViewLoader"
                        anchors.fill: parent
                        visible: false
                    }

                    Loader {
                        id: settingsView
                        objectName: "settingsViewLoader"
                        anchors.fill: parent
                        visible: false
                    }
                }
            }
        }

        Rectangle {
            id: statusToast
            objectName: "topStatusPill"
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: 16
            width: Math.min(window.width - 32, statusTextRow.implicitWidth + 32)
            height: 34
            radius: Theme.radiusPill
            color: Theme.alpha(Theme.glassPill, 0.95)
            border.color: Theme.glassBorder
            border.width: 1
            opacity: AppController.statusMessage !== "" ? 1 : 0
            z: 100

            Behavior on opacity { NumberAnimation { duration: 300 } }
            Behavior on color { ColorAnimation { duration: 150 } }

            RowLayout {
                id: statusTextRow
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                Rectangle {
                    width: 7
                    height: 7
                    radius: 4
                    color: AppController.isLoading ? Theme.selectedRowBorder : Theme.secondaryLabel
                    opacity: AppController.isLoading ? 1 : 0.75
                    Layout.alignment: Qt.AlignVCenter
                }

                Text {
                    id: statusText
                    objectName: "topStatusText"
                    text: AppController.statusMessage
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.sizeMetadata
                    color: Theme.label
                    horizontalAlignment: Text.AlignLeft
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }

            Connections {
                target: AppController
                function onStatusMessageChanged() {
                    statusToast.opacity = 1
                    statusTimer.restart()
                }
            }

            Timer {
                id: statusTimer
                interval: 5000
                onTriggered: statusToast.opacity = 0
            }
        }

        // Transient bottom-right notification for skill package auto-update:
        // update-available action toast (Auto Update off) and background
        // auto-update finished toast (Auto Update on).  Driven imperatively
        // from UpdateController signals; stacked above the status pill.
        UpdateToast {
            id: updateToast
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.rightMargin: 16
            anchors.bottomMargin: 58
        }

        Connections {
            target: AppController.update_controller
            function onUpdatesAvailable(count) {
                updateToast.show(
                    "Skill updates available",
                    count + (count === 1 ? " package update is ready." : " package updates are ready."),
                    true,
                    "packages"
                )
            }
            function onAutoUpdateFinished(updated, failed) {
                updateToast.show(
                    "Auto update finished",
                    failed > 0
                        ? (updated + " updated, " + failed + " failed.")
                        : (updated + " package(s) updated."),
                    false
                )
            }
        }

        // Automatic app-release check (AppUpdateController): announce a newer
        // SkillManager version without making the user open Settings.
        Connections {
            target: AppController.app_update_controller
            function onAppUpdateAvailable(version) {
                updateToast.show(
                    "App update available",
                    "SkillManager v" + version + " is available.",
                    true,
                    "release"
                )
            }
        }

        // Shown while the capture overlay is waiting for the app to become
        // active again (captureAwaitingActivation).  The user must click the
        // desktop notification (or the taskbar entry) so the overlay can map
        // on top of the ACTIVE window on GNOME Wayland.
        Rectangle {
            id: captureAwaitingPill
            objectName: "captureAwaitingPill"
            visible: window.captureAwaitingActivation
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 24
            width: captureAwaitingPillText.implicitWidth + 40
            height: 36
            radius: Theme.radiusPill
            color: Theme.alpha(Theme.glassPill, 0.95)
            border.color: Theme.glassBorder
            border.width: 1
            z: 100

            RowLayout {
                id: captureAwaitingPillRow
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 8

                Text {
                    id: captureAwaitingPillText
                    objectName: "captureAwaitingPillText"
                    text: "Click the notification to start the capture (Esc to cancel)"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.sizeMetadata
                    color: Theme.label
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideMiddle
                }
            }
        }
    }
}
