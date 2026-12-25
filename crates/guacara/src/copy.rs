//! Copies of request and answer models that do not derive `Clone`. A copy of a secret is a `Secret`, wiped when
//! dropped; a copied value is built in wiped memory.

use guacara_api::guatiao::Alloc;
use guacara_api::{Acting, Field, Writing};

pub(crate) fn field(field: &Field) -> Field {
    let mut copy = Field::new(field.name.clone(), String::new());
    copy.value = field.value.clone();
    copy.kind.clone_from(&field.kind);
    copy.public = field.public;
    copy.encoding.clone_from(&field.encoding);
    copy.expires_in = field.expires_in;
    copy
}

pub(crate) fn writing(writing: &Writing) -> Writing {
    let mut copy = Writing::default();
    copy.item.clone_from(&writing.item);
    copy.title.clone_from(&writing.title);
    copy.kind.clone_from(&writing.kind);
    copy.hosts.clone_from(&writing.hosts);
    copy.options = writing
        .options
        .as_ref()
        .and_then(|v| v.clone_in(Alloc::wiping()).ok());
    copy.fields = writing.fields.iter().map(field).collect();
    copy.drop.clone_from(&writing.drop);
    copy.create_only = writing.create_only;
    copy.expect.clone_from(&writing.expect);
    copy.caller = writing.caller.clone();
    copy
}

pub(crate) fn acting(acting: &Acting) -> Acting {
    let mut copy = Acting::default();
    copy.item.clone_from(&acting.item);
    copy.action.clone_from(&acting.action);
    copy.input = acting
        .input
        .as_ref()
        .and_then(|v| v.clone_in(Alloc::wiping()).ok());
    copy.token.clone_from(&acting.token);
    copy.lease.clone_from(&acting.lease);
    copy.caller = acting.caller.clone();
    copy
}
