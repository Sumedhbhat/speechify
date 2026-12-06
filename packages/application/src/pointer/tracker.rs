#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seen {
    Hidden,
    Unknown,
    Pointer { clickable: bool, on_pill: bool },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    pub pass_through: bool,
    pub hover: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Tracker {
    taking_clicks: Option<bool>,
    hover: Option<bool>,
}

impl Tracker {
    pub fn update(&mut self, seen: Seen) -> Option<Change> {
        let (take, hover) = match seen {
            Seen::Hidden => {
                *self = Self::default();
                return None;
            }
            Seen::Unknown => (true, None),
            Seen::Pointer { clickable, on_pill } => (clickable, Some(on_pill)),
        };
        let hover = hover.filter(|&hover| self.hover != Some(hover));
        if self.taking_clicks == Some(take) && hover.is_none() {
            return None;
        }
        self.taking_clicks = Some(take);
        if hover.is_some() {
            self.hover = hover;
        }
        Some(Change {
            pass_through: !take,
            hover,
        })
    }
}
