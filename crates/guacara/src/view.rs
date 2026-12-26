//! How an item is described to a caller that is not shown a value: its fields' names and kinds, never their values.

use guacara_api::ItemInfo;
use guacara_api::guatiao::ToValue;

/// A field's description: its name and kind, never its value.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub struct FieldOut {
    pub name: String,
    pub kind: Option<String>,
    pub public: bool,
    pub main: bool,
}

/// An action open on an item.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub struct ActionOut {
    pub name: String,
    pub title: Option<String>,
    pub needs_approval: bool,
}

/// An item as it stands.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub struct ItemOut {
    pub id: String,
    pub title: Option<String>,
    pub kind: String,
    pub fields: Vec<FieldOut>,
    pub hosts: Vec<String>,
    pub revision: Option<String>,
    pub status: Option<String>,
    pub status_ends_in: Option<u64>,
    pub actions: Vec<ActionOut>,
}

impl From<&ItemInfo> for ItemOut {
    fn from(item: &ItemInfo) -> Self {
        Self {
            id: item.id.clone(),
            title: item.title.clone(),
            kind: item.kind.clone(),
            fields: item
                .fields
                .iter()
                .map(|f| FieldOut {
                    name: f.name.clone(),
                    kind: Some(f.kind.clone()),
                    public: f.public,
                    main: f.main,
                })
                .collect(),
            hosts: item.hosts.clone(),
            revision: item.revision.clone(),
            status: item.status.clone(),
            status_ends_in: item.status_ends_in,
            actions: item
                .actions
                .iter()
                .map(|a| ActionOut {
                    name: a.name.clone(),
                    title: a.title.clone(),
                    needs_approval: a.needs_approval,
                })
                .collect(),
        }
    }
}
