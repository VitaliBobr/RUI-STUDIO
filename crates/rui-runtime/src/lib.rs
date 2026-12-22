//! Runtime shared by generated code and the Studio preview. No windowing dependency.
use rui_model::{DeclKey, FormPlan, Kind};
use std::collections::{BTreeMap, BTreeSet, HashSet};
mod ownership;
pub use ownership::{DynamicId, FormId, RequestId, Runtime, Stale};

macro_rules! text_field {
    ($field:ident) => {
        #[derive(Default, Debug)]
        pub struct $field(String);
        impl $field {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }
            pub fn text(&self) -> &str {
                &self.0
            }
            pub fn set_text(&mut self, value: impl Into<String>) {
                self.0 = value.into();
            }
        }
    };
}
text_field!(Label);
text_field!(TextBox);
text_field!(PasswordBox);
text_field!(Button);
macro_rules! control {
    ($kind:ident,$limit:literal) => {
        #[derive(Default, Debug)]
        pub struct $kind {
            caption: String,
            value: u8,
        }
        impl $kind {
            pub fn new(caption: String, value: u8) -> Self {
                Self {
                    caption,
                    value: value.min($limit),
                }
            }
            pub fn text(&self) -> &str {
                &self.caption
            }
            pub fn set_text(&mut self, text: impl Into<String>) {
                self.caption = text.into();
            }
            pub fn value(&self) -> u8 {
                self.value
            }
            pub fn set_value(&mut self, value: u8) {
                self.value = value.min($limit);
            }
        }
    };
}
text_field!(Image);
macro_rules! choice {
    ($kind:ident) => {
        #[derive(Debug, Default)]
        pub struct $kind {
            items: String,
            index: u8,
        }
        impl $kind {
            pub fn new(items: String, index: u8) -> Self {
                let mut me = Self { items, index: 0 };
                me.set_value(index);
                me
            }
            pub fn value(&self) -> u8 {
                self.index
            }
            pub fn text(&self) -> &str {
                &self.items
            }
            pub fn selected(&self) -> &str {
                self.items
                    .split('|')
                    .nth(usize::from(self.index))
                    .unwrap_or_default()
            }
            pub fn set_value(&mut self, v: u8) {
                self.index = v.min(self.items.split('|').count().saturating_sub(1).min(100) as u8);
            }
            pub fn set_text(&mut self, s: impl Into<String>) {
                self.items = s.into();
                self.set_value(self.index);
            }
        }
    };
}
choice!(ComboBox);
choice!(RadioButton);
control!(Slider, 100);
control!(ProgressBar, 100);
control!(Checkbox, 1);
impl Checkbox {
    pub fn checked(&self) -> bool {
        self.value != 0
    }
    pub fn set_checked(&mut self, b: bool) {
        self.value = u8::from(b);
    }
}

/// Implemented by the generated typed fields or a document-local preview store.
pub trait Fields {
    fn value(&self, _name: &str) -> Option<u8> {
        None
    }
    fn set_value(&mut self, _name: &str, _value: u8) {}

    fn get(&self, name: &str) -> Option<&str>;
    fn set(&mut self, name: &str, value: String) -> bool;
}

#[derive(Default)]
pub struct Preview(BTreeMap<String, String>, BTreeMap<String, u8>);
impl Preview {
    pub fn from_plan(plan: &FormPlan) -> Self {
        Self(
            plan.children
                .iter()
                .filter_map(|n| Some((n.name.clone()?, n.text.clone())))
                .collect(),
            plan.children
                .iter()
                .filter_map(|n| Some((n.name.clone()?, n.value)))
                .collect(),
        )
    }
}
impl Fields for Preview {
    fn value(&self, name: &str) -> Option<u8> {
        self.1.get(name).copied()
    }
    fn set_value(&mut self, name: &str, v: u8) {
        if let Some(x) = self.1.get_mut(name) {
            *x = v;
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }
    fn set(&mut self, name: &str, value: String) -> bool {
        if let Some(t) = self.0.get_mut(name) {
            *t = value;
            true
        } else {
            false
        }
    }
}

/// A generated widget identifier carrying its concrete control type.
pub struct WidgetKey<T> {
    name: &'static str,
    marker: std::marker::PhantomData<fn() -> T>,
}
impl<T> Copy for WidgetKey<T> {}
impl<T> Clone for WidgetKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> WidgetKey<T> {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            marker: std::marker::PhantomData,
        }
    }
    pub fn name(self) -> &'static str {
        self.name
    }
}

/// Controls whose caption or text can be assigned.
pub trait TextWidget {}
/// Controls with a numeric value.
pub trait ValueWidget {}
macro_rules! text_widgets {
    ($($kind:ty),* $(,)?) => { $(impl TextWidget for $kind {})* };
}
text_widgets!(
    Label,
    TextBox,
    PasswordBox,
    Button,
    Image,
    Checkbox,
    Slider,
    ProgressBar,
    ComboBox,
    RadioButton
);
macro_rules! value_widgets {
    ($($kind:ty),* $(,)?) => { $(impl ValueWidget for $kind {})* };
}
value_widgets!(Checkbox, Slider, ProgressBar, ComboBox, RadioButton);

/// An owned command that can be assembled before mutating a form.
#[derive(Debug, Clone)]
pub enum Action {
    SetText { target: &'static str, text: String },
    SetValue { target: &'static str, value: u8 },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionError {
    pub target: &'static str,
}
impl Action {
    pub fn set_text<T: TextWidget>(target: WidgetKey<T>, text: impl Into<String>) -> Self {
        Self::SetText {
            target: target.name(),
            text: text.into(),
        }
    }
    pub fn set_value<T: ValueWidget>(target: WidgetKey<T>, value: u8) -> Self {
        Self::SetValue {
            target: target.name(),
            value,
        }
    }
    /// Applies a command to the same fields used by the renderer.
    pub fn apply(self, fields: &mut impl Fields) -> Result<(), ActionError> {
        match self {
            Self::SetText { target, text } => {
                if fields.set(target, text) {
                    Ok(())
                } else {
                    Err(ActionError { target })
                }
            }
            Self::SetValue { target, value } => {
                if fields.value(target).is_none() {
                    return Err(ActionError { target });
                }
                fields.set_value(target, value);
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClickEvent {
    pub sender: DeclKey,
    pub frame: u64,
    pub input: u64,
    pub time: f64,
    pub device: Device,
    pub modifiers: Modifiers,
    pub position: Option<[f32; 2]>,
    pub button: Option<PointerButton>,
}
#[derive(Debug, Clone, Copy)]
pub enum Device {
    Keyboard,
    Pointer,
    Touch,
    Unknown,
}
#[derive(Debug, Clone, Copy)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Extra1,
    Extra2,
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub command: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeValue {
    Text(String),
    Checked(bool),
    Value(u8),
}

#[derive(Debug, Clone)]
pub struct ChangeEvent {
    pub sender: DeclKey,
    pub previous: ChangeValue,
    pub value: ChangeValue,
}

#[derive(Debug, Clone)]
pub struct SubmitEvent {
    pub sender: DeclKey,
    pub text: String,
    pub frame: u64,
    pub input: u64,
}

#[derive(Debug, Clone)]
pub enum FormEvent {
    Click(ClickEvent),
    Change(ChangeEvent),
    Submit(SubmitEvent),
}

/// One queue per live form. The slot owner drops it when the form closes.
#[derive(Default)]
pub struct Pending {
    values: BTreeMap<DeclKey, u8>,
    edits: BTreeMap<DeclKey, String>,
    seen: HashSet<(u64, u64, DeclKey)>,
    clicks: Vec<ClickEvent>,
    submits: BTreeSet<(u64, u64, DeclKey)>,
}
impl Pending {
    pub fn change(&mut self, key: DeclKey, v: u8) {
        self.values.insert(key, v);
    }
    pub fn edit(&mut self, key: DeclKey, text: String) {
        self.edits.insert(key, text);
    }
    pub fn click(&mut self, frame: u64, input: u64, key: DeclKey) {
        self.activate(ClickEvent {
            sender: key,
            frame,
            input,
            time: 0.,
            device: Device::Unknown,
            modifiers: Default::default(),
            position: None,
            button: None,
        });
    }
    pub fn activate(&mut self, event: ClickEvent) {
        if self
            .seen
            .insert((event.frame, event.input, event.sender.clone()))
        {
            self.clicks.push(event);
        }
    }
    pub fn submit(&mut self, frame: u64, input: u64, sender: DeclKey) {
        self.submits.insert((frame, input, sender));
    }
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
            && self.edits.is_empty()
            && self.clicks.is_empty()
            && self.submits.is_empty()
    }
    /// Last text per key wins. Only dispatch after all drawing borrows have ended.
    pub fn commit(
        self,
        plan: &FormPlan,
        fields: &mut dyn Fields,
        anonymous: &mut Anonymous,
    ) -> Vec<String> {
        self.dispatch_events(plan, fields, anonymous)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }
    pub fn dispatch(
        self,
        plan: &FormPlan,
        fields: &mut dyn Fields,
        anonymous: &mut Anonymous,
    ) -> Vec<(String, ClickEvent)> {
        self.dispatch_events(plan, fields, anonymous)
            .into_iter()
            .filter_map(|(name, event)| {
                if let FormEvent::Click(event) = event {
                    Some((name, event))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Apply all edits, then emit changes in document order, submits in input
    /// order, and clicks in their original order. Unchanged values do not fire.
    pub fn dispatch_events(
        self,
        plan: &FormPlan,
        fields: &mut dyn Fields,
        anonymous: &mut Anonymous,
    ) -> Vec<(String, FormEvent)> {
        let mut events = Vec::new();
        let mut nodes = BTreeMap::new();
        for (index, n) in plan.children.iter().enumerate() {
            if !n.enabled || !n.visible {
                continue;
            }
            let Some(key) = plan.key(index) else { continue };
            let current_value = |fields: &dyn Fields, anonymous: &Anonymous| {
                n.name
                    .as_deref()
                    .and_then(|name| fields.value(name))
                    .or_else(|| anonymous.value(&key))
                    .unwrap_or(n.value)
            };
            let before_after = if matches!(
                n.kind,
                Kind::Checkbox | Kind::Slider | Kind::ComboBox | Kind::RadioButton
            ) && let Some(v) = self.values.get(&key)
            {
                let previous = current_value(fields, anonymous);
                let mut value = (*v).min(if n.kind == Kind::Checkbox { 1 } else { 100 });
                if matches!(n.kind, Kind::ComboBox | Kind::RadioButton) {
                    let text = n
                        .name
                        .as_deref()
                        .and_then(|name| fields.get(name))
                        .unwrap_or(&n.text);
                    value = value.min(text.split('|').count().saturating_sub(1).min(100) as u8);
                }
                if let Some(name) = &n.name {
                    fields.set_value(name, value);
                } else {
                    anonymous.1.insert(key.clone(), value);
                }
                let actual = current_value(fields, anonymous);
                let as_value = |v| {
                    if n.kind == Kind::Checkbox {
                        ChangeValue::Checked(v != 0)
                    } else {
                        ChangeValue::Value(v)
                    }
                };
                Some((as_value(previous), as_value(actual)))
            } else if matches!(n.kind, Kind::TextBox | Kind::PasswordBox)
                && let Some(text) = self.edits.get(&key)
            {
                let previous = n
                    .name
                    .as_deref()
                    .and_then(|name| fields.get(name))
                    .or_else(|| anonymous.get(&key))
                    .unwrap_or(&n.text)
                    .to_owned();
                if let Some(name) = &n.name {
                    fields.set(name, text.clone());
                } else {
                    anonymous.0.insert(key.clone(), text.clone());
                }
                let actual = n
                    .name
                    .as_deref()
                    .and_then(|name| fields.get(name))
                    .or_else(|| anonymous.get(&key))
                    .unwrap_or(&n.text)
                    .to_owned();
                Some((ChangeValue::Text(previous), ChangeValue::Text(actual)))
            } else {
                None
            };
            if let Some(binding) = &n.on_change
                && let Some((previous, value)) = before_after
                && previous != value
            {
                let (previous, value) = if n.kind == Kind::PasswordBox {
                    (
                        ChangeValue::Text(String::new()),
                        ChangeValue::Text(String::new()),
                    )
                } else {
                    (previous, value)
                };
                events.push((
                    binding.handler.clone(),
                    FormEvent::Change(ChangeEvent {
                        sender: key.clone(),
                        previous,
                        value,
                    }),
                ));
            }
            nodes.insert(key, n);
        }
        for (frame, input, sender) in self.submits {
            if let Some(n) = nodes.get(&sender)
                && matches!(n.kind, Kind::TextBox | Kind::PasswordBox)
                && let Some(binding) = &n.on_submit
            {
                let text = n
                    .name
                    .as_deref()
                    .and_then(|name| fields.get(name))
                    .or_else(|| anonymous.get(&sender))
                    .unwrap_or(&n.text)
                    .to_owned();
                events.push((
                    binding.handler.clone(),
                    FormEvent::Submit(SubmitEvent {
                        sender,
                        text: if n.kind == Kind::PasswordBox {
                            String::new()
                        } else {
                            text
                        },
                        frame,
                        input,
                    }),
                ));
            }
        }
        events.extend(self.clicks.into_iter().filter_map(|event| {
            let node = nodes
                .get(&event.sender)
                .filter(|n| n.kind == Kind::Button)?;
            Some((node.handler.clone()?, FormEvent::Click(event)))
        }));
        events
    }
}

#[derive(Default)]
pub struct Anonymous(BTreeMap<DeclKey, String>, BTreeMap<DeclKey, u8>);
impl Anonymous {
    pub fn value(&self, k: &DeclKey) -> Option<u8> {
        self.1.get(k).copied()
    }
    pub fn get(&self, key: &DeclKey) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }
}

/// A navigation request is applied by the application host after an event handler returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationRequest {
    Go(String),
    Replace(String),
    Back,
}

/// Form-local navigation requests. The last request in a handler wins.
#[derive(Debug, Default)]
pub struct Navigation(Option<NavigationRequest>);
impl Navigation {
    pub fn go(&mut self, form: impl Into<String>) {
        self.0 = Some(NavigationRequest::Go(form.into()));
    }
    pub fn replace(&mut self, form: impl Into<String>) {
        self.0 = Some(NavigationRequest::Replace(form.into()));
    }
    pub fn back(&mut self) {
        self.0 = Some(NavigationRequest::Back);
    }
    pub fn take(&mut self) -> Option<NavigationRequest> {
        self.0.take()
    }
}

/// Navigation state owned by the application host.
pub struct Router {
    names: Vec<&'static str>,
    current: usize,
    history: Vec<usize>,
}
impl Router {
    pub fn new(names: Vec<&'static str>) -> Self {
        Self {
            names,
            current: 0,
            history: Vec::new(),
        }
    }
    pub fn current(&self) -> usize {
        self.current
    }
    /// Unknown names leave the current form and history unchanged.
    pub fn apply(&mut self, request: NavigationRequest) -> Result<(), String> {
        let (name, replace) = match request {
            NavigationRequest::Back => {
                if let Some(previous) = self.history.pop() {
                    self.current = previous;
                }
                return Ok(());
            }
            NavigationRequest::Go(name) => (name, false),
            NavigationRequest::Replace(name) => (name, true),
        };
        let next = self
            .names
            .iter()
            .position(|n| *n == name)
            .ok_or_else(|| name.clone())?;
        if next != self.current {
            if !replace {
                self.history.push(self.current);
            }
            self.current = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    #[test]
    fn navigation_preserves_history_on_unknown_targets() -> Result<(), String> {
        let mut router = Router::new(vec!["main", "settings", "help"]);
        router.apply(NavigationRequest::Go("settings".into()))?;
        assert_eq!(router.current(), 1);
        assert!(
            router
                .apply(NavigationRequest::Go("missing".into()))
                .is_err()
        );
        router.apply(NavigationRequest::Replace("help".into()))?;
        assert_eq!(router.current(), 2);
        router.apply(NavigationRequest::Back)?;
        assert_eq!(router.current(), 0);
        Ok(())
    }
}
