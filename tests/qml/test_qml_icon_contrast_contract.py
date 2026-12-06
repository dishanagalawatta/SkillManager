"""Contrast contract for the dropdown chevron.

``assets/ui/dropdown-arrow-icon.svg`` is white-filled. Drawing it raw made
every dropdown arrow invisible on the light-mode white pill, which is the
default theme. Each indicator must feed the image through a ``ColorOverlay``
tinted with ``Theme.iconLabel`` (black in light mode, off-white in dark mode)
so the chevron is visible in both themes.
"""

from pathlib import Path

import pytest

QML_DIR = (
    Path(__file__).resolve().parent.parent.parent
    / "src"
    / "skill_manager"
    / "SkillManagerComponents"
)

# Every QML file that renders the shared dropdown chevron.
CHEVRON_FILES = [
    "GlassDropdown.qml",
    "GlassCollectionDropdown.qml",
    "GlassMultiSelect.qml",
    "dialogs/PackageEditDialog.qml",
]


@pytest.mark.parametrize("relative_path", CHEVRON_FILES)
def test_dropdown_chevron_is_recoloured(relative_path: str):
    source = QML_DIR.joinpath(relative_path).read_text(encoding="utf-8")
    marker = "dropdown-arrow-icon.svg"
    assert marker in source, f"{relative_path} must draw the dropdown chevron"

    # Only inspect the code that follows the chevron image: these files also
    # colour a leading icon with Theme.accent, which must not satisfy this.
    tail = source[source.index(marker) :]
    overlay = tail.index("ColorOverlay {")
    assert "visible: false" in tail[:overlay], (
        f"{relative_path}: hide the white source image so only the recoloured overlay is drawn"
    )
    assert "color: Theme.iconLabel" in tail[overlay : overlay + 400], (
        f"{relative_path}: tint the chevron with Theme.iconLabel; the raw "
        "white asset is invisible on the light-mode pill"
    )
