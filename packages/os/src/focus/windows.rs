use super::Editable;
use uiautomation::types::ControlType;
use uiautomation::UIAutomation;

struct Probe {
    // Drop the COM interface before balancing its apartment.
    automation: UIAutomation,
    _apartment: crate::com::Apartment,
}

thread_local! {
    static PROBE: Option<Probe> = (|| {
        let apartment = crate::com::Apartment::new()?;
        let automation = UIAutomation::new_direct().ok()?;
        Some(Probe { automation, _apartment: apartment })
    })();
}

pub fn editable() -> Editable {
    PROBE.with(|probe| {
        probe
            .as_ref()
            .map_or(Editable::Unknown, |probe| inspect(&probe.automation))
    })
}

fn inspect(automation: &UIAutomation) -> Editable {
    let Ok(element) = automation.get_focused_element() else {
        return Editable::Unknown;
    };
    let class = element.get_classname().unwrap_or_default();
    if matches!(
        class.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    ) {
        return Editable::No;
    }
    match element.get_control_type() {
        Ok(ControlType::Edit | ControlType::Document | ControlType::ComboBox) => Editable::Yes,
        Ok(
            ControlType::Button
            | ControlType::CheckBox
            | ControlType::RadioButton
            | ControlType::Hyperlink
            | ControlType::Menu
            | ControlType::MenuBar
            | ControlType::MenuItem
            | ControlType::ProgressBar
            | ControlType::ScrollBar
            | ControlType::Slider
            | ControlType::StatusBar
            | ControlType::Tab
            | ControlType::TabItem
            | ControlType::TitleBar
            | ControlType::ToolBar,
        ) => Editable::No,
        // Panes, groups and custom controls are how terminals, games and
        // many web views present themselves; they may well accept text.
        _ => Editable::Unknown,
    }
}
