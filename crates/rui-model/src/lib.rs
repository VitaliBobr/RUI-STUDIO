//! G0 model for the single-column subset of Form 0.1. No UI dependencies.
pub const LANGUAGE: &str = "0.1";
pub const MAX_NODES: usize = 256;
pub const MAX_SOURCE: usize = 256 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Label,
    TextBox,
    PasswordBox,
    ComboBox,
    RadioButton,
    Image,
    Button,
    Checkbox,
    Slider,
    ProgressBar,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Label => "Label",
            Self::PasswordBox => "PasswordBox",
            Self::TextBox => "TextBox",
            Self::Checkbox => "Checkbox",
            Self::Slider => "Slider",
            Self::ProgressBar => "ProgressBar",
            Self::ComboBox => "ComboBox",
            Self::RadioButton => "RadioButton",
            Self::Image => "Image",
            Self::Button => "Button",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventKind {
    Click,
    Change,
    Submit,
}
impl EventKind {
    pub fn rust_type(self) -> &'static str {
        match self {
            Self::Click => "ClickEvent",
            Self::Change => "ChangeEvent",
            Self::Submit => "SubmitEvent",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventBinding {
    pub handler: String,
    pub typed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind,
    pub name: Option<String>,
    pub text: String,
    pub placeholder: String,
    pub value: u8,
    pub fill: bool,
    pub enabled: bool,
    pub visible: bool,
    pub font_size: Option<u8>,
    pub canvas: bool,
    pub x: i16,
    pub y: i16,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub color: Option<u32>,
    pub background: Option<u32>,
    pub radius: Option<u8>,
    pub handler: Option<String>,
    pub typed: bool,
    pub on_change: Option<EventBinding>,
    pub on_submit: Option<EventBinding>,
}

impl Node {
    pub fn event(&self, kind: EventKind) -> Option<(&str, bool)> {
        match kind {
            EventKind::Click => Some((self.handler.as_deref()?, self.typed)),
            EventKind::Change => self
                .on_change
                .as_ref()
                .map(|b| (b.handler.as_str(), b.typed)),
            EventKind::Submit => self
                .on_submit
                .as_ref()
                .map(|b| (b.handler.as_str(), b.typed)),
        }
    }

    pub fn events(&self) -> impl Iterator<Item = (EventKind, &str, bool)> {
        [EventKind::Click, EventKind::Change, EventKind::Submit]
            .into_iter()
            .filter_map(|kind| self.event(kind).map(|(name, typed)| (kind, name, typed)))
    }

    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            name: None,
            text: String::new(),
            placeholder: String::new(),
            value: 0,
            fill: false,
            enabled: true,
            visible: true,
            font_size: None,
            canvas: false,
            x: 0,
            y: 0,
            width: None,
            height: None,
            color: None,
            background: None,
            radius: None,
            handler: None,
            typed: false,
            on_change: None,
            on_submit: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Instance(std::sync::Arc<()>);
// Structural equality of plans deliberately excludes the live instance.
impl PartialEq for Instance {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Instance {}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormPlan {
    pub instance: Instance,
    pub name: String,
    pub title: String,
    pub size: Option<(u16, u16)>,
    pub padding: u8,
    pub gap: u8,
    pub children: Vec<Node>,
    pub layout: Vec<Layout>,
    pub menu_titles: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeclKey {
    owner: Owner,
    pub form: String,
    pub local: String,
}

#[derive(Clone, Debug)]
struct Owner(std::sync::Arc<()>);
impl Owner {
    fn address(&self) -> usize {
        std::sync::Arc::as_ptr(&self.0) as usize
    }
}
impl PartialEq for Owner {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
    }
}
impl Eq for Owner {}
impl PartialOrd for Owner {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Owner {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.address().cmp(&other.address())
    }
}
impl std::hash::Hash for Owner {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.address().hash(state)
    }
}
impl FormPlan {
    pub fn key(&self, index: usize) -> Option<DeclKey> {
        let n = self.children.get(index)?;
        Some(DeclKey {
            owner: Owner(self.instance.0.clone()),
            form: self.name.clone(),
            local: n
                .name
                .clone()
                .unwrap_or_else(|| format!("Column/{index}/{}", n.kind.name())),
        })
    }
}

/// A slot consumes one control in document order. Grouping never changes field names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Slot,
    Group {
        kind: Container,
        gap: u8,
        padding: u8,
        items: Vec<Layout>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    MenuBar,
    Menu(u16),
    ToolBar,
    Row,
    Column,
    RowAligned(u8, u8),
    ColumnAligned(u8, u8),
    Grid(u8),
    Canvas(u16, u16),
    ScrollArea(u16),
    Divider(bool, u16),
    Center(u8, u8),
    Panel,
    DockPanel(u8),
    Split,
    SplitRatio(u8),
    View(u8),
    Tabs(u8),
}
impl Container {
    pub fn tag(self) -> &'static str {
        match self {
            Self::MenuBar => "MenuBar",
            Self::Menu(_) => "Menu",
            Self::ToolBar => "ToolBar",
            Self::RowAligned(..) => "Row",
            Self::ColumnAligned(..) => "Column",
            Self::Divider(..) => "Divider",
            Self::Center(..) => "Center",
            Self::Panel | Self::DockPanel(_) => "Panel",
            Self::Split | Self::SplitRatio(_) => "Split",
            Self::View(_) => "View",
            Self::Tabs(_) => "Tabs",
            Self::Canvas(..) => "Canvas",
            Self::Row => "Row",
            Self::Column => "Column",
            Self::Grid(_) => "Grid",
            Self::ScrollArea(_) => "ScrollArea",
        }
    }
    pub fn header(self) -> String {
        match self {
            Self::DockPanel(side) => format!(
                "Panel dock={}",
                match side {
                    1 => "left",
                    2 => "right",
                    3 => "top",
                    4 => "bottom",
                    _ => "none",
                }
            ),

            Self::Menu(_) => "Menu title=\"Меню\"".into(),
            Self::SplitRatio(ratio) => format!("Split ratio={ratio}"),
            Self::Divider(vertical, length) => format!(
                "Divider orientation={} length={length}",
                if vertical { "vertical" } else { "horizontal" }
            ),
            Self::RowAligned(a, j) | Self::ColumnAligned(a, j) => {
                let align = match a {
                    0 => "start",
                    1 => "center",
                    2 => "end",
                    _ => "stretch",
                };
                let justify = match j {
                    0 => "start",
                    1 => "center",
                    2 => "end",
                    _ => "space_between",
                };
                format!("{} align={align} justify={justify}", self.tag())
            }
            Self::Center(x, y) => {
                let position = |n| match n {
                    0 => "start",
                    2 => "end",
                    _ => "center",
                };
                format!("Center x={} y={}", position(x), position(y))
            }
            Self::Canvas(w, h) => {
                let length = |n: u16| if n == 0 { "fill".into() } else { n.to_string() };
                format!("Canvas width={} height={}", length(w), length(h))
            }
            Self::Grid(n) => format!("Grid columns={n}"),
            Self::ScrollArea(h) => format!("Scroll height={h}"),
            Self::View(n) => format!("View active={n}"),
            Self::Tabs(n) => format!("Tabs active={n}"),
            _ => self.tag().into(),
        }
    }
}
impl Layout {
    pub fn count(&self) -> usize {
        match self {
            Self::Slot => 1,
            Self::Group { items, .. } => items.iter().map(Self::count).sum(),
        }
    }
    pub fn edit_slot(items: &mut Vec<Self>, mut index: usize, insert: bool) {
        for pos in 0..items.len() {
            let Some(item) = items.get_mut(pos) else {
                return;
            };
            let size = item.count();
            if index < size {
                match item {
                    Self::Slot => {
                        if insert {
                            items.insert(pos, Self::Slot);
                        } else {
                            items.remove(pos);
                        }
                    }
                    Self::Group { items, .. } => Self::edit_slot(items, index, insert),
                }
                return;
            }
            index -= size;
        }
        if insert {
            items.push(Self::Slot);
        }
    }
}

impl FormPlan {
    /// Select a direct child of a View or Tabs by its layout path.
    pub fn select_page(&mut self, path: &[usize], page: u8) -> bool {
        let mut items = &mut self.layout;
        for (depth, index) in path.iter().enumerate() {
            let Some(Layout::Group {
                kind,
                items: children,
                ..
            }) = items.get_mut(*index)
            else {
                return false;
            };
            if depth + 1 == path.len() {
                if usize::from(page) >= children.len() {
                    return false;
                }
                return match kind {
                    Container::View(active) | Container::Tabs(active) => {
                        *active = page;
                        true
                    }
                    _ => false,
                };
            }
            items = children;
        }
        false
    }
}
