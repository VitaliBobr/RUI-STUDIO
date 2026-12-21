//! A single ordered projection for the designer. Indices refer to the current
//! plan only; mutable editor state and the runtime remain in the document.
use crate::{Container, EventKind, FormPlan, Layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    Window,
    Group(usize, Container),
    Widget(usize),
    Event(usize, EventKind),
}

#[derive(Debug)]
pub struct ObjectTree {
    pub object: Object,
    pub children: Vec<ObjectTree>,
}
impl ObjectTree {
    pub fn from_plan(plan: &FormPlan, explicit_column: bool) -> Self {
        let mut builder = Builder {
            plan,
            widget: 0,
            group: 0,
        };
        let mut children = builder.nodes(&plan.layout);
        if explicit_column {
            children = vec![Self {
                object: Object::Group(0, Container::Column),
                children,
            }];
        }
        Self {
            object: Object::Window,
            children,
        }
    }
    pub fn visit(&self, depth: usize, f: &mut impl FnMut(usize, Object)) {
        f(depth, self.object);
        for child in &self.children {
            child.visit(depth + 1, f);
        }
    }
}
struct Builder<'a> {
    plan: &'a FormPlan,
    widget: usize,
    group: usize,
}
impl Builder<'_> {
    fn nodes(&mut self, layout: &[Layout]) -> Vec<ObjectTree> {
        layout
            .iter()
            .map(|item| match item {
                Layout::Group { kind, items, .. } => {
                    self.group += 1;
                    ObjectTree {
                        object: Object::Group(self.group, *kind),
                        children: self.nodes(items),
                    }
                }
                Layout::Slot => {
                    let i = self.widget;
                    self.widget += 1;
                    let children = self
                        .plan
                        .children
                        .get(i)
                        .into_iter()
                        .flat_map(|node| node.events())
                        .map(|(kind, _, _)| ObjectTree {
                            object: Object::Event(i, kind),
                            children: Vec::new(),
                        })
                        .collect();
                    ObjectTree {
                        object: Object::Widget(i),
                        children,
                    }
                }
            })
            .collect()
    }
}

#[test]
fn no_synthetic_parent() -> Result<(), rui_compiler::Diagnostic> {
    let source = "Window main\n    Button save\n        OnClick store\n    Row\n        Label";
    let tree = ObjectTree::from_plan(&crate::parse(source)?, crate::explicit_column(source));
    let mut rows = vec![];
    tree.visit(0, &mut |depth, obj| rows.push((depth, obj)));
    assert_eq!(
        rows,
        [
            (0, Object::Window),
            (1, Object::Widget(0)),
            (2, Object::Event(0, EventKind::Click)),
            (1, Object::Group(1, Container::Row)),
            (2, Object::Widget(1))
        ]
    );
    Ok(())
}
