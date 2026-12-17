//! Bundled pictures: the interface icons (Lucide and Simple Icons, white, for tinting) and the
//! footer's logos. See `assets/ui-icons/README.md` and `assets/social/README.md`.

use egui::ImageSource;

/// An interface icon by its Lucide name.
pub fn glyph(name: &str) -> Option<ImageSource<'static>> {
    Some(match name {
        "arrow-right" => egui::include_image!("../../../assets/ui-icons/arrow-right.svg"),
        "arrow-up" => egui::include_image!("../../../assets/ui-icons/arrow-up.svg"),
        "arrow-up-right" => egui::include_image!("../../../assets/ui-icons/arrow-up-right.svg"),
        "bell" => egui::include_image!("../../../assets/ui-icons/bell.svg"),
        "check" => egui::include_image!("../../../assets/ui-icons/check.svg"),
        "chevron-down" => egui::include_image!("../../../assets/ui-icons/chevron-down.svg"),
        "download" => egui::include_image!("../../../assets/ui-icons/download.svg"),
        "ellipsis" => egui::include_image!("../../../assets/ui-icons/ellipsis.svg"),
        "grid-3x3" => egui::include_image!("../../../assets/ui-icons/grid-3x3.svg"),
        "layout-grid" => egui::include_image!("../../../assets/ui-icons/layout-grid.svg"),
        "list" => egui::include_image!("../../../assets/ui-icons/list.svg"),
        "minus" => egui::include_image!("../../../assets/ui-icons/minus.svg"),
        "plus" => egui::include_image!("../../../assets/ui-icons/plus.svg"),
        "refresh-cw" => egui::include_image!("../../../assets/ui-icons/refresh-cw.svg"),
        "search" => egui::include_image!("../../../assets/ui-icons/search.svg"),
        "settings" => egui::include_image!("../../../assets/ui-icons/settings.svg"),
        "sliders-horizontal" => egui::include_image!("../../../assets/ui-icons/sliders-horizontal.svg"),
        "square" => egui::include_image!("../../../assets/ui-icons/square.svg"),
        "table" => egui::include_image!("../../../assets/ui-icons/table.svg"),
        "star" => egui::include_image!("../../../assets/ui-icons/star.svg"),
        "star-filled" => egui::include_image!("../../../assets/ui-icons/star-filled.svg"),
        "x" => egui::include_image!("../../../assets/ui-icons/x.svg"),
        _ => return None,
    })
}

/// A platform's logo, for an app's details.
pub fn platform(name: &str) -> Option<ImageSource<'static>> {
    Some(match name {
        "macOS" => egui::include_image!("../../../assets/ui-icons/apple.svg"),
        "Windows" => egui::include_image!("../../../assets/ui-icons/windows.svg"),
        "Linux" => egui::include_image!("../../../assets/ui-icons/linux.svg"),
        _ => return None,
    })
}

/// A footer logo by service name.
pub fn social(service: &str) -> Option<ImageSource<'static>> {
    Some(match service {
        "GitHub" => egui::include_image!("../../../assets/social/github.svg"),
        "Website" => egui::include_image!("../../../assets/social/globe.svg"),
        _ => return None,
    })
}
